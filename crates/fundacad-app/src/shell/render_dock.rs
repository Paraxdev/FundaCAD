//! FundaCAD 1's Render workspace: RenderDock.vue's Material, Environment and Camera tabs beside the view. Only what
//! the realtime view can draw is live, the rest is laid out as FundaCAD 1 has it, greyed.

mod catcher_rows;
pub(crate) mod curve_editor;
pub(in crate::shell) mod custom_env;
#[cfg(test)]
mod dock_corners_tests;
mod env_names;
pub(crate) mod material_parts;
pub(crate) mod material_picker;
mod materials;
mod node_frames;
mod node_names;
#[cfg(test)]
mod node_perf_tests;
mod node_previews;
mod node_selection;
#[cfg(test)]
mod panel_tests;
pub(crate) mod picture_node;
mod picture_rows;
pub(super) mod previews;
mod printed;
pub(crate) mod ramp_editor;
mod saved_views;
pub(crate) mod script_node;
pub(crate) mod shader_editor;
pub(crate) mod source_picker;
#[cfg(test)]
#[path = "render_dock_tests.rs"]
mod tests;
pub(super) mod tracer_panel;
pub(crate) mod value_field;

pub(super) use materials::mat_library::import_file as import_materials;

use crate::viewport::stage;
use crate::viewport::trace::limits::{self, Side};
use crate::viewport::trace::picture::{self as traced, Phase};
use crate::viewport::trace::prefs::{APERTURE_STOPS, FOCUS_BLUR_STEP};
use crate::viewport::trace::rooms::Room;
use std::cell::Cell;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::layout::{self, Edge, Part, Place};
use super::view_controls::widgets;
use super::Shell;
use crate::i18n::{t as t_, Label};
use crate::motion::{self, tinted, Paint, Transition};
use crate::prefs::render_mode::{self, RenderMode};
use crate::prefs::Background;
use crate::theme::ActiveTheme as _;
use crate::theme::{
    inner_radius, Rgb, Theme, DOCK_LABEL_W, FS_MICRO, FS_SMALL, R_LG, R_MD, R_PILL, S_0, S_1, S_2, S_3, S_4, S_5,
    W_BOLD, W_MEDIUM, W_SEMIBOLD,
};
use crate::ui::tokens::{BORDER, S_1_5};
use crate::ui::{compact, icon, solid_card, text, tooltip, Button, Control as _};
use crate::viewport::studio::{
    Ground, Workspace, BRIGHTNESS_STEP, DEFAULT_KEY_AZIMUTH, DEFAULT_KEY_ELEVATION, MAX_BRIGHTNESS, MIN_BRIGHTNESS,
};
use crate::viewport::{studio_lamps, Display, Viewport, FOV_MAX, FOV_MIN};
pub(super) use materials::{apply as apply_material, selected_bodies, worn_by};

/// _renderdock.scss `#renderdock` width.
pub const DOCK_W: f32 = 300.;
const DISABLED: f32 = 0.55;

/// The dock's corners: FLOAT_RADIUS around it, this on its tiles, and `CONTROL_R` on all that is pressed or typed in.
const TILE_R: f32 = R_LG;
const TILE_PAD: f32 = S_1;
const PICTURE_R: f32 = inner_radius(TILE_R, TILE_PAD + BORDER);
const CONTROL_R: f32 = R_MD;

const SECTION_GAP: f32 = S_5;
const ROW_GAP: f32 = S_2;
/// The height of a chip, and so of the first line of every row.
const LINE_H: f32 = 22.;
const TAB_H: f32 = 28.;
const KNOB: f32 = 12.;
/// A panorama is twice as wide as tall, and the rooms beside it are as high.
const LIGHT_PICTURE: f32 = 72.;
const FADE_H: f32 = S_5;
/// Where the bottom corner has cut in no further than `S_1`, so a scroll ending here draws nothing over the curve.
const FOOT_GAP: f32 = S_4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    Material,
    #[default]
    Environment,
    Camera,
}

impl Tab {
    pub const ALL: [Tab; 3] = [Tab::Material, Tab::Environment, Tab::Camera];

    pub fn id(self) -> &'static str {
        match self {
            Tab::Material => "material",
            Tab::Environment => "environment",
            Tab::Camera => "camera",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Tab::Material => "material",
            Tab::Environment => "sphere",
            Tab::Camera => "camera",
        }
    }

    pub fn command_label(self) -> Label {
        match self {
            Tab::Material => Label::With("render.tab.command", &[("tab", "material")]),
            Tab::Environment => Label::With("render.tab.command", &[("tab", "environment")]),
            Tab::Camera => Label::With("render.tab.command", &[("tab", "camera")]),
        }
    }

    pub fn command(self) -> &'static str {
        match self {
            Tab::Material => "render-tab-material",
            Tab::Environment => "render-tab-environment",
            Tab::Camera => "render-tab-camera",
        }
    }
}

/// The command that opens the Camera tab at the path tracer's values.
pub const TRACER: &str = "render-tracer";

/// The workspace and tab a dock command opens, None for an id that is not one.
pub fn command_target(id: &str) -> Option<(Workspace, Option<Tab>)> {
    match id {
        "workspace-model" => Some((Workspace::Model, None)),
        "workspace-render" => Some((Workspace::Render, None)),
        "materials" => Some((Workspace::Render, Some(Tab::Material))),
        TRACER => Some((Workspace::Render, Some(Tab::Camera))),
        _ => Tab::ALL.into_iter().find(|t| t.command() == id).map(|t| (Workspace::Render, Some(t))),
    }
}

/// Home covers the stage and a sketch is its own mode, so the dock steps aside for both, as RenderDock.vue does.
pub fn dock_open(workspace: Workspace, home: bool, sketching: bool) -> bool {
    workspace == Workspace::Render && !home && !sketching
}

/// The value a slider from `min` to `max` in `step`s reads at `frac` of its width.
pub fn slider_value(min: f32, max: f32, step: f32, frac: f32) -> f32 {
    let steps = ((max - min) * frac.clamp(0., 1.) / step).round();
    // Note: rounded to a thousandth so 0.4 + 12 * 0.05 is stored as 1, not 0.99999994.
    ((min + steps * step).clamp(min, max) * 1000.).round() / 1000.
}

pub fn slider_frac(min: f32, max: f32, v: f32) -> f32 {
    if max > min {
        ((v - min) / (max - min)).clamp(0., 1.)
    } else {
        0.
    }
}

/// Whether a press that reads `to` moves the knob off where `now` shows it. A value past the track's end shows at that
/// end, so a press there keeps it.
pub fn knob_moves(min: f32, max: f32, now: f32, to: f32) -> bool {
    (to - now.clamp(min, max)).abs() > 1e-4
}

pub fn brightness_text(b: f32) -> String {
    format!("{b:.2}x")
}

pub fn brightness_hint(panorama: bool) -> String {
    if panorama {
        return t_("render.brightness.hint.panorama");
    }
    let floor = brightness_text(crate::viewport::look::MODEL_FLOOR);
    crate::i18n::t_with("render.brightness.hint", &[("floor", crate::i18n::Arg::Text(floor))])
}

pub fn scene_lights_only(brightness: f32) -> bool {
    brightness <= 0.
}

/// The Blur readout, FundaCAD 1's "off" at zero and two decimals above.
pub fn blur_text(b: f32) -> String {
    if b <= 0. {
        t_("render.camera.blurOff")
    } else {
        format!("{b:.2}")
    }
}

pub fn fov_text(deg: f32) -> String {
    format!("{}°", deg.round() as i32)
}

/// The Shadows chip's label, FundaCAD 1's On or Off.
pub fn shadows_key(on: bool) -> &'static str {
    if on {
        "render.shadows.on"
    } else {
        "render.shadows.off"
    }
}

/// The key light hint's angles, whole degrees as FundaCAD 1 shows them.
pub fn key_angles_text(azimuth: f32, elevation: f32) -> (String, String) {
    let deg = |v: f32| format!("{}°", v.round() as i32 + 0);
    (deg(azimuth), deg(elevation))
}

/// The Backdrop chips' labels, FundaCAD 1's "Mid grey" for the middle one.
pub fn backdrop_key(b: Background) -> &'static str {
    match b {
        Background::Theme => "prefs.background.theme",
        Background::Dark => "prefs.background.dark",
        Background::Grey => "render.background.grey",
        Background::Light => "prefs.background.light",
        Background::Environment => "prefs.background.environment",
    }
}

/// renderPrefs.ts ENVIRONMENTS_LIST: id, the lit and shadowed end of its swatch, and the swatch's angle.
const ENVIRONMENTS: [(&str, u32, u32, f32); 6] = [
    ("studio", 0xf4f6f8, 0x3d4249, 150.),
    ("softbox", 0xffffff, 0x14171b, 150.),
    ("warm", 0xffd9a0, 0x2b3550, 210.),
    ("dusk", 0x0a0c12, 0xd8e8ff, 180.),
    ("bright", 0xffffff, 0xb9c0c8, 150.),
    ("flat", 0x6a727b, 0x4a5058, 160.),
];

/// A path traced Save picture on the tracer thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Job {
    pub id: u64,
    pub done: u32,
    pub total: u32,
    pub denoising: bool,
}

struct DockState {
    tab: Tab,
    /// How many times the view's own size the saved picture is, FundaCAD 1's 1x to 4x.
    scale: u8,
    edges: bool,
    references: bool,
    /// The save dialog is open or the file is being written.
    saving: bool,
    /// Path traced is ticked, which takes effect only while the view is path traced.
    traced: bool,
    job: Option<Job>,
    /// The compact Material tab shows the material's fields in place of the library.
    fields: bool,
}

impl Default for DockState {
    fn default() -> Self {
        DockState {
            tab: Tab::default(),
            scale: 2,
            edges: false,
            references: false,
            saving: false,
            traced: true,
            job: None,
            fields: false,
        }
    }
}

impl Global for DockState {}

fn tab_now(cx: &App) -> Tab {
    cx.try_global::<DockState>().map(|s| s.tab).unwrap_or_default()
}

pub(super) fn ensure_search(viewport: &Entity<Viewport>, window: &mut Window, cx: &mut App) {
    if tab_now(cx) == Tab::Material {
        materials::ensure_search(viewport, window, cx);
    }
    let shown = tracer_shown(viewport, cx);
    tracer_panel::ensure(shown, window, cx);
}

fn camera_shown(viewport: &Entity<Viewport>, cx: &App) -> bool {
    let v = viewport.read(cx);
    tab_now(cx) == Tab::Camera && dock_open(v.display().workspace, crate::home::is_shown(cx), v.sketching())
}

/// The path tracer's values are on screen: something traces with them, or their command asked for them.
fn tracer_shown(viewport: &Entity<Viewport>, cx: &App) -> bool {
    camera_shown(viewport, cx) && (path_traced(viewport, cx) || tracer_panel::asked(cx) || tracing(cx))
}

fn tracing(cx: &App) -> bool {
    cx.try_global::<DockState>().is_some_and(|s| s.job.is_some())
}

/// Esc in a path tracer field, or Tab from the shell into them, true when used.
pub(super) fn tracer_key(
    ks: &Keystroke,
    shell: &FocusHandle,
    viewport: &Entity<Viewport>,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    if tracer_panel::escape(ks, shell, window, cx) {
        return true;
    }
    let enters = ks.key == "tab" && !ks.modifiers.modified() && shell.is_focused(window) && tracer_shown(viewport, cx);
    if enters {
        tracer_panel::enter(cx);
    }
    enters
}

fn library_shown(viewport: &Entity<Viewport>, cx: &App) -> bool {
    let v = viewport.read(cx);
    tab_now(cx) == Tab::Material && dock_open(v.display().workspace, crate::home::is_shown(cx), v.sketching())
}

/// The library kept the focus after it left the window, where no key reaches the shell's bindings.
pub(super) fn focus_lost(viewport: &Entity<Viewport>, window: &Window, cx: &App) -> bool {
    materials::mat_library::has_focus(window, cx) && !library_shown(viewport, cx)
        || tracer_panel::focus_lost(tracer_shown(viewport, cx), window, cx)
}

/// The delete command's first taker, true while the material library has the keys.
pub(crate) fn delete_picked(viewport: &Entity<Viewport>, window: &mut Window, cx: &mut App) -> bool {
    env_names::delete_focused(viewport, window, cx)
        || saved_views::delete_focused(viewport, window, cx)
        || (library_shown(viewport, cx) && materials::mat_library::delete_picked(viewport, window, cx))
}

fn dock_state(cx: &mut App) -> &mut DockState {
    cx.default_global::<DockState>()
}

/// The Picture section's size line, the picture's size in pixels.
pub fn shot_size_text((w, h): (u32, u32)) -> String {
    format!("{w} × {h}")
}

/// The Save picture button's label: Cancel render while a trace runs, as FundaCAD 1's buttonText.
pub fn button_key(saving: bool, tracing: bool) -> &'static str {
    if tracing {
        "render.picture.cancel"
    } else if saving {
        "render.picture.saving"
    } else {
        "render.picture.save"
    }
}

/// The progress row's text: the samples so far, then Denoising once they are all in.
pub fn progress_text(job: &Job) -> String {
    use crate::i18n::Arg;
    if job.denoising {
        return t_("render.progress.denoising");
    }
    crate::i18n::t_with(
        "render.progress.samples",
        &[("done", Arg::Num(f64::from(job.done))), ("total", Arg::Num(f64::from(job.total)))],
    )
}

/// The job after the tracer reported `phase`, None once it finished or failed.
pub fn advance(job: Job, phase: &Phase) -> Option<Job> {
    match phase {
        Phase::Tracing { samples, total } => Some(Job { done: (*samples).min(*total), total: *total, ..job }),
        Phase::Denoising { total } => Some(Job { done: *total, total: *total, denoising: true, ..job }),
        Phase::Done(_) => None,
    }
}

fn saved(written: Option<Result<std::path::PathBuf, String>>, cx: &mut App) {
    dock_state(cx).saving = false;
    use crate::i18n::Arg;
    match written {
        Some(Ok(path)) => {
            let saved = crate::i18n::t_with("render.camera.saved", &[("path", Arg::Text(path.display().to_string()))]);
            crate::overlay::toast(cx, crate::overlay::Toast::info(saved));
        }
        Some(Err(why)) => {
            let failed = crate::i18n::t_with("render.picture.failed", &[("reason", Arg::Text(why))]);
            crate::overlay::toast(cx, crate::overlay::Toast::error(failed));
        }
        None => {}
    }
    cx.refresh_windows();
}

fn cancel_picture(cx: &mut App) {
    if let Some(job) = dock_state(cx).job.take() {
        traced::cancel(job.id);
        crate::overlay::toast(cx, crate::overlay::Toast::info(t_("render.progress.cancelled")));
        cx.refresh_windows();
    }
}

/// Esc from the Camera tab cancels a traced picture, as FundaCAD 1's. Called by the escape command, so a menu, a
/// flyout, a field being typed in or a running tool has had the key first. True when it cancelled one.
pub(super) fn escape_picture(viewport: &Entity<Viewport>, cx: &mut App) -> bool {
    let tracing = cx.try_global::<DockState>().is_some_and(|s| s.job.is_some() && s.tab == Tab::Camera);
    if !tracing || viewport.read(cx).display().workspace != Workspace::Render {
        return false;
    }
    cancel_picture(cx);
    true
}

/// The view is in Path traced, where the Path traced box is offered.
fn path_traced(viewport: &Entity<Viewport>, cx: &App) -> bool {
    viewport.read(cx).display().view_mode == crate::viewport::ViewMode::Pathtraced
}

fn trace_not_ready(cx: &mut App) {
    crate::overlay::toast(cx, crate::overlay::Toast::warning(t_("render.picture.traceNotReady")));
}

const PICTURE_POLL: std::time::Duration = std::time::Duration::from_millis(100);

fn start_traced(size: (u32, u32), share: f32, path: std::path::PathBuf, cx: &mut App) {
    let picture = limits::current(Side::Picture);
    let samples = picture.sample_cap;
    let id = traced::start(size, share, picture);
    dock_state(cx).job = Some(Job { id, done: 0, total: samples, denoising: false });
    cx.refresh_windows();
    cx.spawn(async move |cx| loop {
        cx.background_executor().timer(PICTURE_POLL).await;
        if !cx.update(|cx| poll_picture(id, &path, cx)) {
            break;
        }
    })
    .detach();
}

/// Takes the tracer's news of picture `id`, true while it still runs. A finished one is written to `path`.
fn poll_picture(id: u64, path: &std::path::Path, cx: &mut App) -> bool {
    let Some(job) = dock_state(cx).job.filter(|j| j.id == id) else { return false };
    let Some(phase) = traced::status(id) else {
        dock_state(cx).job = None;
        cx.refresh_windows();
        return false;
    };
    let next = advance(job, &phase);
    if next != Some(job) {
        dock_state(cx).job = next;
        cx.refresh_windows();
    }
    match phase {
        Phase::Done(Ok(shot)) => {
            dock_state(cx).saving = true;
            let size = (shot.width, shot.height);
            let read = move || Ok(std::sync::Arc::unwrap_or_clone(shot).pixels);
            let path = path.to_path_buf();
            super::view_controls::capture::write_png(path, read, size, cx, |written, cx| saved(Some(written), cx));
            false
        }
        Phase::Done(Err(why)) => {
            let failed = crate::i18n::t_with("render.camera.failed", &[("reason", crate::i18n::Arg::Text(why))]);
            crate::overlay::toast(cx, crate::overlay::Toast::error(failed));
            false
        }
        _ => true,
    }
}

fn save_picture(viewport: &Entity<Viewport>, window: &mut Window, cx: &mut App) {
    let (scale, edges, references, saving, wanted, job) = {
        let s = dock_state(cx);
        (s.scale, s.edges, s.references, s.saving, s.traced, s.job)
    };
    if job.is_some() {
        return cancel_picture(cx);
    }
    if saving {
        return;
    }
    if wanted && path_traced(viewport, cx) {
        if viewport.read(cx).picture_size(f32::from(scale), true).is_none() {
            return trace_not_ready(cx);
        }
        // The path is asked for first, so a dismissed dialog cannot throw away a long trace.
        dock_state(cx).saving = true;
        cx.refresh_windows();
        let v = viewport.clone();
        return super::view_controls::capture::pick_png_path(Some("render"), window, cx, move |picked, cx| {
            dock_state(cx).saving = false;
            cx.refresh_windows();
            let Some(path) = picked else { return };
            let scale = dock_state(cx).scale;
            let share = v.read(cx).picture_share();
            match v.read(cx).picture_size(f32::from(scale), true) {
                Some(size) => start_traced(size, share, path, cx),
                None => trace_not_ready(cx),
            }
        });
    }
    let v = viewport.clone();
    let again = move |still_open, window: &mut Window, cx: &mut App| {
        dock_state(cx).saving = false;
        match still_open {
            true => save_picture(&v, window, cx),
            false => cx.refresh_windows(),
        }
    };
    if super::view_controls::capture::wait_for_view(viewport, Viewport::realtime_ready, window, cx, again) {
        dock_state(cx).saving = true;
        return cx.refresh_windows();
    }
    let accent = cx.theme().accent.bytes().into_iter().fold(0, |c, b| c << 8 | u32::from(b));
    let picture = viewport.update(cx, |v, _| v.render_still(f32::from(scale), accent, edges, references));
    let Some(picture) = picture else {
        return crate::overlay::toast(cx, crate::overlay::Toast::warning(t_("render.picture.notDrawn")));
    };
    dock_state(cx).saving = true;
    cx.refresh_windows();
    super::view_controls::capture::save_png(picture, Some("render"), window, cx, saved);
}

/// Save picture at `scale` without its dialog.
#[cfg(feature = "shot")]
pub fn picture_for_shot(viewport: &Entity<Viewport>, path: std::path::PathBuf, scale: f32, cx: &mut App) {
    if path_traced(viewport, cx) {
        let share = viewport.read(cx).picture_share();
        return match viewport.read(cx).picture_size(scale, true) {
            Some(size) => start_traced(size, share, path, cx),
            None => log::error!("shot: the tracer is not ready"),
        };
    }
    let accent = cx.theme().accent.bytes().into_iter().fold(0, |c, b| c << 8 | u32::from(b));
    let Some(picture) = viewport.update(cx, |v, _| v.render_still(scale, accent, false, false)) else {
        return log::error!("shot: nothing drawn yet");
    };
    let size = (picture.width, picture.height);
    let read = move || picture.read().ok_or_else(|| "the GPU did not return the picture".to_string());
    super::view_controls::capture::write_png(path, read, size, cx, |written, cx| saved(Some(written), cx));
}

fn edit(viewport: &Entity<Viewport>, cx: &mut App, f: impl FnOnce(&mut Display)) {
    viewport.update(cx, |v, cx| {
        let mut d = v.display().clone();
        f(&mut d);
        v.set_display(d, cx);
    });
}

/// Goes to a workspace, false when a sketch that could not be finished holds it back.
pub(super) fn enter(v: &Entity<Viewport>, workspace: Workspace, cx: &mut App) -> bool {
    // The sketch is finished first, render_dock() would put a sketching Render straight back to Model.
    if workspace == Workspace::Render && v.read(cx).sketching() {
        v.update(cx, |v, cx| v.end_editing(cx));
        if v.read(cx).sketching() {
            let why = t_("document.version.finishFirst");
            crate::overlay::toast(cx, crate::overlay::Toast::warning(why));
            return false;
        }
    }
    edit(v, cx, |d| d.enter(workspace));
    true
}

pub(super) fn install(viewport: &Entity<Viewport>, cx: &mut App) {
    let ids =
        ["workspace-model", "workspace-render", "materials", TRACER].into_iter().chain(Tab::ALL.map(Tab::command));
    for id in ids {
        let Some((workspace, tab)) = command_target(id) else { continue };
        let label = match (workspace, tab) {
            (Workspace::Model, _) => Label::Key("shell.main"),
            _ if id == "materials" => Label::Key("tool.materials"),
            _ if id == TRACER => Label::Key("render.tracer.heading"),
            (_, Some(t)) => t.command_label(),
            _ => Label::Key("render.dock.label"),
        };
        let v = viewport.clone();
        crate::commands::register(cx, id, label, crate::commands::Group::View, move |_, cx| {
            if let Some(tab) = tab {
                cx.default_global::<DockState>().tab = tab;
            }
            if !enter(&v, workspace, cx) {
                return;
            }
            tracer_panel::set_asked(id == TRACER, cx);
            if id == TRACER {
                tracer_panel::reveal(cx);
            }
            cx.refresh_windows();
        });
    }
}

fn head(t: &Theme, label: String) -> Div {
    text(t, 10.5).mb(px(S_2)).font_weight(W_BOLD).text_color(t.text_mute).child(label.to_uppercase())
}

/// A part of the dock that scrolls on its own.
fn pane(id: impl Into<SharedString>) -> Stateful<Div> {
    let id: SharedString = id.into();
    let name = id.to_string();
    div()
        .id(id)
        .debug_selector(move || name)
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .pt(px(S_3))
        .px(px(S_3))
        .pb(px(FADE_H))
        .flex()
        .flex_col()
        .gap(px(SECTION_GAP))
}

pub(in crate::shell) fn show_fields(on: bool, cx: &mut App) {
    cx.default_global::<DockState>().fields = on;
    cx.refresh_windows();
}

/// A `pane` whose content fades into `bg` over the last `h` at the lower edge.
fn faded(bg: Rgb, h: f32, panes: impl IntoIterator<Item = AnyElement>) -> Div {
    let fade = linear_gradient(180., linear_color_stop(bg.alpha(0.), 0.), linear_color_stop(bg, 1.));
    div()
        .relative()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .children(panes)
        .child(div().absolute().left(px(S_1)).right(px(S_1)).bottom_0().h(px(h)).bg(fade))
}

fn hint(t: &Theme, body: String) -> Div {
    let name = format!("rd-hint-{body}");
    text(t, 11.).debug_selector(move || name).text_color(t.text_dim).child(body)
}

fn section(t: &Theme, title: &str, rows: Vec<AnyElement>) -> AnyElement {
    div()
        .debug_selector(|| format!("rd-section-{title}"))
        .flex()
        .flex_col()
        .child(head(t, t_(title)))
        .child(div().flex().flex_col().gap(px(ROW_GAP)).children(rows))
        .into_any_element()
}

/// `#renderdock .prefs-row`: the label, the control, then an optional readout, all level with the control's first line.
fn row(t: &Theme, label: String, control: impl IntoElement, value: Option<String>) -> AnyElement {
    tipped_row(t, label, None, control, value)
}

/// [`row`] with `tip` on its label.
fn tipped_row(
    t: &Theme,
    label: String,
    tip: Option<String>,
    control: impl IntoElement,
    value: Option<String>,
) -> AnyElement {
    let line = |d: Div| d.min_h(px(compact::press(LINE_H))).flex().items_center();
    let name = format!("rd-label-{label}");
    div()
        .flex()
        .items_start()
        .gap(px(S_2))
        .child(
            line(text(t, FS_SMALL))
                .id(SharedString::from(name.clone()))
                .debug_selector(move || name)
                .w(px(DOCK_LABEL_W))
                .flex_none()
                .text_color(t.text_dim)
                .when_some(tip, |d, tip| d.tooltip(tooltip::text(tip)))
                .child(div().w_full().child(label)),
        )
        .child(line(div()).flex_1().min_w_0().child(control))
        .children(
            value.map(|v| {
                line(text(t, FS_MICRO)).justify_end().min_w(px(34.)).flex_none().text_color(t.text_mute).child(v)
            }),
        )
        .into_any_element()
}

/// `.rd-chip`.
pub(super) fn chip(
    t: &Theme,
    id: impl Into<ElementId>,
    label: String,
    on: bool,
    enabled: bool,
) -> Transition<Stateful<Div>> {
    glyph_chip(t, id, None, label, on, enabled)
}

/// A chip that acts, its icon beside the words.
fn action_chip(
    t: &Theme,
    id: impl Into<ElementId>,
    glyph: (&str, Rgb),
    label: String,
    enabled: bool,
) -> Transition<Stateful<Div>> {
    glyph_chip(t, id, Some(icon(glyph.0, 12., glyph.1).into_any_element()), label, false, enabled)
}

fn glyph_chip(
    t: &Theme,
    id: impl Into<ElementId>,
    mark: Option<AnyElement>,
    label: String,
    on: bool,
    enabled: bool,
) -> Transition<Stateful<Div>> {
    let id = id.into();
    let name = id.to_string();
    let el = text(t, FS_MICRO)
        .id(id.clone())
        .debug_selector(move || name)
        .min_h(px(compact::press(LINE_H)))
        .flex()
        .items_center()
        .px(px(S_2))
        .py(px(S_0))
        .border_1()
        .rounded(px(CONTROL_R))
        .squircle()
        .gap(px(S_1))
        .children(mark)
        .child(label);
    let el = if enabled { el.when(!on, |d| d.cursor_pointer()) } else { el.opacity(DISABLED) };
    let rest = Paint::new(t.panel_2, t.text_dim, t.line);
    let lit = Paint::new(t.accent_tint_2, t.accent_hot, t.accent);
    let lifted = if enabled { Paint::new(t.raised, t.text, t.line) } else { rest };
    tinted(id, el, on, rest, lifted, lit)
}

fn chips<E: IntoElement>(items: impl IntoIterator<Item = E>) -> Div {
    div().flex().flex_wrap().gap(px(S_1)).children(items)
}

thread_local! {
    /// The slider a press started on, which keeps following the pointer past its ends until the button is let go.
    static DRAG: Cell<Option<&'static str>> = const { Cell::new(None) };
    /// The width the open dock takes from the stage, its margin included.
    static RESERVED: Cell<f32> = const { Cell::new(0.) };
}

/// Closes what the dock has open on a document: a value being typed, the shader editor, the materials picked.
pub(super) fn forget_document(cx: &mut App) {
    value_field::cancel(cx);
    shader_editor::forget_document(cx);
    saved_views::forget(cx);
    materials::forget_document(cx);
}

/// The width the open dock takes off the window, 0 while it is put away or over the view.
pub fn reserved() -> f32 {
    RESERVED.get()
}

fn frac_at(b: Bounds<Pixels>, x: Pixels) -> Option<f32> {
    (b.size.width > px(0.)).then(|| ((x - b.origin.x) / b.size.width).clamp(0., 1.))
}

/// `frac_at` for a knob at `frac`. One at the track's end may stand for a value past it, so all of it reads as that end.
fn knob_frac_at(b: Bounds<Pixels>, x: Pixels, frac: f32) -> Option<f32> {
    let on_knob = (x - b.origin.x - b.size.width * frac).abs() <= px(KNOB / 2.);
    frac_at(b, x).map(|f| if on_knob && (frac <= 0. || frac >= 1.) { frac } else { f })
}

/// `.sm-slider`: a track filled to the value, set by a press on it and a drag that started there.
pub(crate) fn slider(t: &Theme, id: &'static str, frac: f32, set: Option<Rc<dyn Fn(f32, &mut App)>>) -> Stateful<Div> {
    let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
    let accent = if set.is_some() { t.accent } else { t.text_mute };
    let follow = set.clone();
    let track = canvas(
        {
            let bounds = bounds.clone();
            move |b, _, _| bounds.set(b)
        },
        move |b, _, window, _| {
            let Some(set) = follow else { return };
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                if phase != DispatchPhase::Bubble || DRAG.get() != Some(id) {
                    return;
                }
                if e.pressed_button != Some(MouseButton::Left) {
                    DRAG.set(None);
                    return;
                }
                if let Some(f) = knob_frac_at(b, e.position.x, frac) {
                    set(f, cx);
                }
            });
            window.on_mouse_event(move |_: &MouseUpEvent, _, _, _| {
                if DRAG.get() == Some(id) {
                    DRAG.set(None);
                }
            });
        },
    )
    .absolute()
    .size_full();
    let el = div()
        .id(id)
        .debug_selector(move || id.into())
        .relative()
        .h(px(16.))
        .w_full()
        .flex()
        .items_center()
        .child(
            div()
                .h(px(4.))
                .w_full()
                .rounded(px(R_PILL))
                .bg(t.line)
                .child(div().h_full().w(relative(frac)).rounded(px(R_PILL)).bg(accent)),
        )
        .child(
            div()
                .absolute()
                .top(px(2.))
                .left(relative(frac))
                .ml(px(-KNOB / 2.))
                .size(px(KNOB))
                .rounded(px(R_PILL))
                .bg(accent)
                .border_2()
                .border_color(t.panel_2),
        )
        .child(track);
    match set {
        None => el.opacity(DISABLED),
        Some(set) => el.cursor_pointer().on_mouse_down(MouseButton::Left, move |e, _, cx| {
            if let Some(f) = knob_frac_at(bounds.get(), e.position.x, frac) {
                DRAG.set(Some(id));
                set(f, cx);
            }
        }),
    }
}

/// The frame of every tile in the dock, a picture over its words.
fn tile_frame(t: &Theme, id: SharedString, on: bool) -> Stateful<Div> {
    let name = id.to_string();
    div()
        .id(id)
        .debug_selector(move || name)
        .flex()
        .flex_col()
        .gap(px(S_0))
        .p(px(TILE_PAD))
        .border(px(BORDER))
        .rounded(px(TILE_R))
        .squircle()
        .border_color(if on { t.accent } else { Rgb::TRANSPARENT })
        .bg(if on { t.accent_tint_2 } else { t.panel_2 })
        .cursor_pointer()
}

/// `.rd-tile` for what lights the model: `fill` or a picture of it, its name and a note, as many lines as they need.
fn light_tile(
    t: &Theme,
    id: SharedString,
    fill: gpui::Background,
    picture: Option<std::sync::Arc<RenderImage>>,
    (label, note): (String, String),
    selected: bool,
) -> Transition<Stateful<Div>> {
    let well =
        div().flex_none().w_full().h(px(LIGHT_PICTURE)).rounded(px(PICTURE_R)).squircle().bg(fill).children(
            picture.map(|p| img(p).size_full().rounded(px(PICTURE_R)).squircle().object_fit(ObjectFit::Cover)),
        );
    let words = |fs: f32, part: &str| {
        let name = format!("{id}-{part}");
        text(t, fs).debug_selector(move || name).px(px(S_1)).w_full()
    };
    let el = tile_frame(t, id.clone(), selected)
        .child(well)
        .child(words(FS_SMALL, "name").child(label))
        .child(words(10., "note").text_color(t.text_mute).child(note));
    motion::hover_wash(id, el, tile_wash(t, selected))
}

fn room_tile(
    t: &Theme,
    (id, lit, dark, angle): (&'static str, u32, u32, f32),
    picture: Option<std::sync::Arc<RenderImage>>,
    selected: bool,
) -> Transition<Stateful<Div>> {
    let fill = linear_gradient(angle, linear_color_stop(rgb(lit), 0.), linear_color_stop(rgb(dark), 1.));
    let words = (t_(&format!("prefs.env.{id}")), t_(&format!("prefs.env.{id}.note")));
    light_tile(t, format!("rd-env-{id}").into(), fill, picture, words, selected)
}

/// `.rd-tile:hover`, which a selected tile does not take. A light theme's lifted fill is as white as the dock, so the
/// outline has to show the tile.
fn tile_wash(t: &Theme, selected: bool) -> motion::Wash {
    if selected {
        motion::Wash::default()
    } else {
        motion::Wash::bg(t.raised).edge(t.line_strong)
    }
}

impl Shell {
    pub(super) fn workspace(&self, cx: &App) -> Workspace {
        self.viewport.read(cx).display().workspace
    }

    /// The dock beside the stage, None while it is put away.
    pub(super) fn render_dock(&self, t: &Theme, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let sketching = self.viewport.read(cx).sketching();
        let workspace = self.workspace(cx);
        RESERVED.set(0.);
        if !camera_shown(&self.viewport, cx) {
            tracer_panel::to_top(cx);
        }
        if sketching && workspace == Workspace::Render {
            edit(&self.viewport, cx, |d| d.enter(Workspace::Model));
            return None;
        }
        if !dock_open(workspace, crate::home::is_shown(cx), sketching) {
            if self.viewport.read(cx).key_aiming() {
                self.viewport.update(cx, |v, cx| v.finish_key_aim(cx));
            }
            return None;
        }
        let compact = crate::ui::compact::on();
        if compact && self.sheet() != Some(super::sheets::Sheet::Render) {
            return None;
        }
        let (width, at) = (layout::width(Part::Render), layout::place(Part::Render));
        let beside = (width + S_3) * layout::zoom(layout::Area::Panels);
        RESERVED.set(if at.is_some_and(|at| at != Place::Float) { beside } else { 0. });
        let now = tab_now(cx);
        let tabs = Tab::ALL.map(|tab| {
            let on = tab == now;
            let tab_id = SharedString::from(format!("rd-tab-{}", tab.id()));
            let (name, words) = (tab_id.to_string(), format!("{tab_id}-label"));
            let el = text(t, 11.5)
                .id(tab_id.clone())
                .debug_selector(move || name)
                .flex_auto()
                .h(px(t.hit(TAB_H)))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(S_1))
                .px(px(S_1_5))
                .rounded(px(CONTROL_R))
                .squircle()
                .whitespace_nowrap()
                .when(!on, |d| d.cursor_pointer())
                .on_click(move |_, _, cx| {
                    cx.default_global::<DockState>().tab = tab;
                    tracer_panel::set_asked(false, cx);
                    cx.refresh_windows();
                });
            let none = Rgb::TRANSPARENT;
            let (rest, lift, lit) = (
                Paint::new(none, t.text_mute, none),
                Paint::new(t.raised, t.text_dim, none),
                Paint::new(t.accent_tint_2, t.accent_hot, none),
            );
            let (glyph, label) = (tab.icon(), t_(&format!("render.tab.{}", tab.id())));
            motion::hover(tab_id, el, move |d, m| {
                let p = rest.toward(lift, m.hover * (1. - m.on)).toward(lit, m.on);
                let words = words.clone();
                let label = div().debug_selector(move || words).child(label.clone());
                d.bg(p.bg).text_color(p.fg).child(icon(glyph, 14., p.fg)).child(label)
            })
            .on(on)
        });
        if now != Tab::Environment {
            previews::want(previews::Slot::Environments, vec![], cx);
        }
        let body = match now {
            Tab::Material => self.material_tab(t, cx),
            Tab::Environment => {
                env_names::prepare(cx);
                vec![pane("rd-scroll").children(self.environment_tab(t, cx)).into_any_element()]
            }
            Tab::Camera => {
                saved_views::prepare(&self.viewport, cx);
                let body = pane("rd-scroll").children(self.camera_tab(t, cx));
                vec![tracer_panel::scrolled(body, cx).into_any_element()]
            }
        };
        let body = match now {
            Tab::Material => body,
            // The id keeps one tab's scroll from the next.
            _ => vec![faded(t.float_bg_solid, FADE_H, body).id(now.id()).mb(px(FOOT_GAP)).into_any_element()],
        };
        let card = solid_card(t)
            .id("renderdock")
            .debug_selector(|| "renderdock".into())
            .w(px(crate::ui::compact::card_w(width)))
            .flex_1()
            .min_h_0()
            .bg(t.float_bg_solid)
            .border_color(t.line)
            .text_color(t.text)
            .child(layout::handle(
                Part::Render,
                div()
                    .flex()
                    .flex_none()
                    .gap(px(S_0))
                    .px(px(S_3))
                    .py(px(S_1_5))
                    .border_b_1()
                    .border_color(t.line)
                    .children(tabs),
            ))
            .children(body)
            .key_context(super::regions::context(super::regions::Region::Render))
            .child(super::regions::mark(super::regions::Region::Render, window, cx));
        let beside = div().relative().flex().flex_col().flex_none().m(px(S_3));
        let (edge, beside) = match at {
            Some(Place::Left) => (Edge::Right, beside.mr_0()),
            Some(Place::Right) => (Edge::Left, beside.ml_0()),
            _ => return Some(card.into_any_element()),
        };
        let edge = layout::edge(Part::Render, edge, width, layout::most(Part::Render), cx);
        Some(beside.child(card).child(edge).into_any_element())
    }

    fn environment_tab(&self, t: &Theme, cx: &App) -> Vec<AnyElement> {
        let studio = self.viewport.read(cx).display().studio;
        let trace = self.viewport.read(cx).display().trace;
        let own = self.viewport.read(cx).doc_env().is_some();
        let scope = (self.viewport.entity_id().as_u64(), self.viewport.read(cx).opened());
        let mut wanted = vec![];
        let tiles: Vec<_> = ENVIRONMENTS
            .into_iter()
            .zip(Room::ALL)
            .map(|(e, r)| {
                let v = self.viewport.clone();
                let picture = custom_env::place_picture(scope, stage::Place::Room(r), &mut wanted, cx);
                room_tile(t, e, picture, r == trace.room && !own).on_click(move |_, _, cx| {
                    edit(&v, cx, |d| d.trace.room = r);
                    v.update(cx, |v, cx| {
                        let shown = v.backdrop();
                        if v.set_env(None, None, None, cx).is_ok() {
                            v.choose_backdrop(shown, cx);
                        }
                    });
                })
            })
            .collect();
        let own_rows = self.custom_env_rows(t, scope, &mut wanted, cx);
        previews::want(previews::Slot::Environments, wanted, cx);
        let v = self.viewport.clone();
        let set_bloom: Rc<dyn Fn(f32, &mut App)> = Rc::new(move |f, cx| {
            let b = (f * 20.).round() / 20.;
            if v.read(cx).display().trace.bloom != b {
                edit(&v, cx, |d| d.trace.bloom = b);
            }
        });
        let v = self.viewport.clone();
        let set_brightness: Rc<dyn Fn(f32, &mut App)> = Rc::new(move |f, cx| {
            let b = slider_value(MIN_BRIGHTNESS, MAX_BRIGHTNESS, BRIGHTNESS_STEP, f);
            if v.read(cx).display().studio.brightness != b {
                edit(&v, cx, |d| d.studio.brightness = b);
            }
        });
        let env_shown = path_traced(&self.viewport, cx) || render_mode::current() != RenderMode::Potato;
        let now = if env_shown { self.viewport.read(cx).backdrop() } else { crate::prefs::backdrop_colour() };
        let backdrops = Background::ALL.map(|b| {
            let v = self.viewport.clone();
            let enabled = env_shown || b != Background::Environment;
            chip(t, ("rd-bg", b as usize), t_(backdrop_key(b)), b == now, enabled)
                .map(|c| c.debug_selector(move || format!("rd-bg-{}", b.id())))
                .when(enabled, |c| c.on_click(move |_, _, cx| v.update(cx, |v, cx| v.choose_backdrop(b, cx))))
        });
        let floors = Ground::ALL.map(|g| {
            let v = self.viewport.clone();
            chip(
                t,
                SharedString::from(format!("rd-floor-{}", g.id())),
                t_(&format!("render.ground.{}", g.id())),
                g == studio.ground,
                true,
            )
            .on_click(move |_, _, cx| edit(&v, cx, |d| d.studio.ground = g))
        });
        let v = self.viewport.clone();
        let shadows = chip(t, "rd-shadows", t_(shadows_key(studio.shadows)), studio.shadows, true)
            .debug_selector(|| "rd-shadows".into())
            .on_click(move |_, _, cx| edit(&v, cx, |d| d.studio.shadows = !d.studio.shadows));
        let v = self.viewport.clone();
        let reset =
            action_chip(t, "rd-key-reset", ("undo", t.text_dim), t_("render.keyLight.reset"), !studio.key_is_default())
                .when(!studio.key_is_default(), |c| {
                    c.on_click(move |_, _, cx| {
                        edit(&v, cx, |d| {
                            (d.studio.key_azimuth, d.studio.key_elevation) =
                                (DEFAULT_KEY_AZIMUTH, DEFAULT_KEY_ELEVATION)
                        })
                    })
                });
        let aiming = self.viewport.read(cx).key_aiming();
        let v = self.viewport.clone();
        let aim = glyph_chip(
            t,
            "rd-key-aim",
            Some(icon("light", 12., t.text_dim).into_any_element()),
            t_("render.keyLight.aim"),
            aiming,
            true,
        )
        .debug_selector(|| "rd-key-aim".into())
        .on_click(move |_, _, cx| {
            v.update(cx, |v, cx| if v.key_aiming() { v.finish_key_aim(cx) } else { v.start_key_aim(cx) })
        });
        let (azimuth, elevation) = key_angles_text(studio.key_azimuth, studio.key_elevation);
        let angles = crate::i18n::t_with(
            "render.keyLight.angles",
            &[("azimuth", crate::i18n::Arg::Text(azimuth)), ("elevation", crate::i18n::Arg::Text(elevation))],
        );
        let (key_rows, shadows_hint) = if self.viewport.read(cx).lit_by_panorama() {
            (vec![hint(t, t_("render.keyLight.hdr")).into_any_element()], "render.shadows.hintHdr")
        } else {
            let rows = vec![chips([aim, reset]).into_any_element(), hint(t, angles).into_any_element()];
            (rows, "render.shadows.hint")
        };
        let mut out = vec![
            section(
                t,
                "render.studio.title",
                vec![div().grid().grid_cols(2).gap(px(S_2)).children(tiles).into_any_element()],
            ),
            section(t, "render.custom.title", own_rows),
            section(
                t,
                "render.environment.label",
                vec![
                    custom_env::env_turn_row(&self.viewport, t, cx),
                    row(
                        t,
                        t_("render.brightness"),
                        slider(
                            t,
                            "rd-brightness",
                            slider_frac(MIN_BRIGHTNESS, MAX_BRIGHTNESS, studio.brightness),
                            Some(set_brightness),
                        ),
                        Some(brightness_text(studio.brightness)),
                    ),
                    hint(t, t_("render.brightness.sceneLightsOnly"))
                        .when(!scene_lights_only(studio.brightness), |d| d.hidden())
                        .into_any_element(),
                    hint(t, brightness_hint(self.viewport.read(cx).lit_by_panorama())).into_any_element(),
                ],
            ),
            section(
                t,
                "render.ground.title",
                [
                    row(t, t_("render.backdrop"), chips(backdrops), None),
                    row(t, t_("render.floor"), chips(floors), None),
                ]
                .into_iter()
                .chain(
                    (studio.ground == Ground::Shadow)
                        .then(|| catcher_rows::rows(t, &self.viewport, cx))
                        .into_iter()
                        .flatten(),
                )
                .chain([hint(t, t_("render.ground.hint")).into_any_element()])
                .collect(),
            ),
            section(t, "render.keyLight.title", key_rows),
        ];
        let lights = crate::viewport::lights::lights(self.viewport.read(cx).doc());
        if studio_lamps::left_out(&lights) > 0 {
            let count = lights.iter().filter(|l| l.visible).count();
            let note = crate::i18n::t_with(
                "render.lights.most",
                &[
                    ("count", crate::i18n::Arg::Num(count as f64)),
                    ("most", crate::i18n::Arg::Num(studio_lamps::MAX as f64)),
                ],
            );
            out.push(section(t, "items.folder.lights", vec![hint(t, note).into_any_element()]));
        }
        out.extend([
            section(
                t,
                "prefs.bloom.title",
                vec![
                    row(
                        t,
                        t_("render.amount"),
                        slider(t, "rd-bloom", trace.bloom, Some(set_bloom)),
                        Some(format!("{}%", (trace.bloom * 100.).round())),
                    ),
                    hint(t, t_("render.bloom.hint")).into_any_element(),
                ],
            ),
            section(
                t,
                "render.shadows.title",
                vec![chips([shadows]).into_any_element(), hint(t, t_(shadows_hint)).into_any_element()],
            ),
            self.printed_section(t, cx),
        ]);
        out
    }

    fn camera_tab(&self, t: &Theme, cx: &App) -> Vec<AnyElement> {
        let fov = crate::viewport::fov_y().to_degrees();
        let set_fov: Rc<dyn Fn(f32, &mut App)> = Rc::new(move |f, cx| {
            let deg = slider_value(FOV_MIN, FOV_MAX, 1., f);
            if (crate::viewport::fov_y().to_degrees() - deg).abs() > 1e-3 {
                crate::viewport::store_fov(deg);
                cx.refresh_windows();
            }
        });
        let state = cx.try_global::<DockState>();
        let (edges, references, saving) = state.map_or((false, false, false), |s| (s.edges, s.references, s.saving));
        let (wanted, job) = state.map_or((true, None), |s| (s.traced, s.job));
        let can_trace = path_traced(&self.viewport, cx) || job.is_some();
        let traced = (wanted && can_trace) || job.is_some();
        let edge_toggle =
            widgets::toggle(t, "rd-edges", t_("render.camera.edges"), edges, true).mx(px(-S_2)).on_click(|_, _, cx| {
                let s = dock_state(cx);
                s.edges = !s.edges;
                cx.refresh_windows();
            });
        // FundaCAD 1 offers it only while the document has a reference image, off by default as they are for drawing over.
        let references = (!self.viewport.read(cx).ref_images().is_empty()).then(|| {
            widgets::toggle(t, "rd-references", t_("render.camera.references"), references, true).mx(px(-S_2)).on_click(
                |_, _, cx| {
                    let s = dock_state(cx);
                    s.references = !s.references;
                    cx.refresh_windows();
                },
            )
        });
        let idle = job.is_none();
        let traced_toggle = can_trace.then(|| {
            widgets::toggle(t, "rd-traced", t_("render.camera.pathTraced"), wanted, idle).mx(-px(S_2)).when(idle, |d| {
                d.on_click(|_, _, cx| {
                    let s = dock_state(cx);
                    s.traced = !s.traced;
                    cx.refresh_windows();
                })
            })
        });
        let progress = job.map(|j| {
            div()
                .id("rd-progress")
                .flex()
                .items_center()
                .gap(px(S_2))
                .child(div().h(px(S_1)).flex_1().rounded(px(R_PILL)).bg(t.line).child(
                    div().h_full().w(relative(traced::fraction(j.done, j.total))).rounded(px(R_PILL)).bg(t.accent),
                ))
                .child(text(t, 11.).flex_none().text_color(t.text_mute).child(progress_text(&j)))
        });
        let v = self.viewport.clone();
        let mut save = Button::new("rd-take-picture", t_(button_key(saving, !idle))).icon("camera").primary();
        save = if saving && idle {
            save.disabled(true)
        } else {
            save.on_click(move |_, window, cx| save_picture(&v, window, cx))
        };
        let mut picture = picture_rows::rows(t, &self.viewport, traced, idle, cx);
        picture.extend(traced_toggle.map(IntoElement::into_any_element));
        if !traced {
            picture.push(edge_toggle.into_any_element());
            picture.extend(references.map(IntoElement::into_any_element));
        }
        picture.push(div().flex().child(save).into_any_element());
        picture.extend(progress.map(IntoElement::into_any_element));
        if traced {
            picture.push(hint(t, t_("render.camera.tracedHint")).into_any_element());
        }
        picture.push(hint(t, t_("render.camera.leftOut")).into_any_element());
        let trace = self.viewport.read(cx).display().trace;
        let v = self.viewport.clone();
        let set_blur: Rc<dyn Fn(f32, &mut App)> = Rc::new(move |f, cx| {
            let b = slider_value(0., 1., FOCUS_BLUR_STEP, f);
            if v.read(cx).display().trace.focus_blur != b {
                edit(&v, cx, |d| d.trace.focus_blur = b);
            }
        });
        let blurred = trace.focus_blur > 0.;
        let stops = APERTURE_STOPS.map(|f| {
            let v = self.viewport.clone();
            chip(t, ("rd-aperture", (f * 10.) as usize), format!("f/{f}"), f == trace.aperture, blurred)
                .when(blurred, |c| c.on_click(move |_, _, cx| edit(&v, cx, |d| d.trace.aperture = f)))
        });
        let depth_of_field = vec![
            row(
                t,
                t_("render.camera.blur"),
                slider(t, "rd-blur", trace.focus_blur, Some(set_blur)),
                Some(blur_text(trace.focus_blur)),
            ),
            row(t, t_("render.camera.aperture"), chips(stops), None),
            hint(t, t_("render.camera.apertureReason")).when(blurred, |d| d.hidden()).into_any_element(),
            hint(t, t_("render.camera.focusHint")).into_any_element(),
            hint(t, t_("render.camera.blurTraced")).into_any_element(),
        ];
        let mut tab = vec![
            saved_views::section(t, &self.viewport, cx),
            section(
                t,
                "render.camera.lens",
                vec![
                    row(
                        t,
                        t_("render.camera.fov"),
                        slider(t, "rd-fov", slider_frac(FOV_MIN, FOV_MAX, fov), Some(set_fov)),
                        Some(fov_text(fov)),
                    ),
                    hint(t, t_("render.camera.lensHint")).into_any_element(),
                ],
            ),
            section(t, "render.camera.depthOfField", depth_of_field),
            section(t, "render.camera.picture", picture),
        ];
        if tracer_shown(&self.viewport, cx) {
            tab.push(tracer_panel::section(t, cx));
        }
        tab
    }

    /// The title bar's Model and Render pair, hidden while a sketch is open as WorkspaceToggle.vue is.
    pub(super) fn workspace_segments(&self, t: &Theme, cx: &App) -> Option<Div> {
        if self.viewport.read(cx).sketching() {
            return None;
        }
        let now = self.workspace(cx);
        let segment = |w: Workspace, glyph: &'static str, label: String| {
            let on = w == now;
            let command = if w == Workspace::Model { "workspace-model" } else { "workspace-render" };
            let seg_id = SharedString::from(format!("workspace-{}", w.id()));
            let el = text(t, FS_SMALL)
                .id(seg_id.clone())
                .h(px(if crate::ui::compact::on() { 36. } else { 20. }))
                .px(px(S_2))
                .flex()
                .items_center()
                .gap(px(S_1))
                .rounded(px(inner_radius(R_MD, 1. + BORDER)))
                .squircle()
                .font_weight(if on { W_SEMIBOLD } else { W_MEDIUM })
                .when(!on, |d| d.cursor_pointer())
                .on_click(move |_, window, cx| crate::commands::run(command, window, cx));
            let none = Rgb::TRANSPARENT;
            let (rest, lift, lit) = (
                Paint::new(none, t.text_dim, none),
                Paint::new(t.hover_wash, t.text, none),
                Paint::new(t.accent_wash, t.accent_hot, none),
            );
            motion::hover(seg_id, el, move |d, m| {
                let p = rest.toward(lift, m.hover * (1. - m.on)).toward(lit, m.on);
                d.bg(p.bg).text_color(p.fg).child(icon(glyph, 12., p.fg)).child(label.clone())
            })
            .on(on)
        };
        Some(
            div()
                .flex()
                .gap(px(S_0))
                .p(px(1.))
                .rounded(px(R_MD))
                .squircle()
                .bg(t.field_bg)
                .border_1()
                .border_color(t.field_edge)
                .child(segment(Workspace::Model, "box", t_("shell.main")))
                .child(segment(Workspace::Render, "material", t_("render.dock.label"))),
        )
    }
}
