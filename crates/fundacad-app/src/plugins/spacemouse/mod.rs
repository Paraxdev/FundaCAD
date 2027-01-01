//! FundaCAD.SpaceMouse: navigates the view with a 3D mouse. The reader thread opens the device only while the plugin is
//! on, and a frame loop on the UI feeds its motion to the viewport's eased goal.

mod config;
#[cfg_attr(any(target_os = "android", target_os = "ios"), path = "reader_phone.rs")]
mod reader;

#[cfg(test)]
#[path = "config_tests.rs"]
mod config_tests;
#[cfg(test)]
#[path = "reader_tests.rs"]
mod reader_tests;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use gpui::*;

use super::Native;
use crate::commands::Group;
use crate::i18n::{t, tr};
use crate::overlay::{self, MenuItem, MenuRow, Toast};
use crate::theme::{Theme, FS_MICRO, FS_SMALL, R_PILL, S_1, S_2, W_SEMIBOLD};
use crate::ui::text;
use crate::viewport::{View, Viewport};
use config::{Action, Axis, Binding, Config, Mode, Press};

pub const ID: &str = "FundaCAD.SpaceMouse";
pub const SETTINGS_KEY: &str = "spacemouse";

pub const NATIVE: Native = Native {
    manifest: include_str!("../../../../../plugins/FundaCAD.SpaceMouse/manifest.json"),
    install,
    settings: Some(section),
    reset: Some(|cx| set_config(cx, |c| *c = Config::default())),
};

struct State {
    cfg: Config,
    shared: reader::Handle,
    running: bool,
    shown_motion: config::Motion,
}

impl Global for State {}

/// The settings section asks for the live bars while it is drawn.
static SHOWN: AtomicBool = AtomicBool::new(false);

fn config(cx: &App) -> Config {
    cx.try_global::<State>().map(|s| s.cfg.clone()).unwrap_or_default()
}

fn set_config(cx: &mut App, f: impl FnOnce(&mut Config)) {
    let mut cfg = config(cx);
    f(&mut cfg);
    crate::settings::set(cx, SETTINGS_KEY, &cfg.to_value());
    if cx.has_global::<State>() {
        cx.global_mut::<State>().cfg = cfg;
    }
    cx.refresh_windows();
}

pub fn mode(cx: &App) -> Mode {
    config(cx).mode
}

fn install(viewport: &Entity<Viewport>, _window: &mut Window, cx: &mut App) -> AnyView {
    let stored: Option<serde_json::Value> = crate::settings::get(cx, SETTINGS_KEY);
    let (wake, woken) = super::device_tick::wake_pair();
    let shared: reader::Handle = Arc::default();
    reader::lock(&shared).wake = Some(wake);
    cx.set_global(State {
        cfg: Config::parse(stored.as_ref()),
        shared,
        running: false,
        shown_motion: Default::default(),
    });
    super::command(cx, ID, "spacemouse-object-mode", "spacemouse.menu.view.objectMode", Group::View, |_, cx| {
        set_config(cx, |c| c.mode = Mode::Object)
    });
    super::command(cx, ID, "spacemouse-camera-mode", "spacemouse.menu.view.cameraMode", Group::View, |_, cx| {
        set_config(cx, |c| c.mode = Mode::Camera)
    });
    super::command(cx, ID, "spacemouse-settings", "spacemouse.menu.view.settings", Group::View, |w, cx| {
        crate::prefs::open_at(crate::prefs::Page::Plugins, w, cx)
    });
    let vp = viewport.downgrade();
    super::device_tick::run(cx, woken, move |last, cx| tick(&vp, last, cx));
    cx.new(|_| Empty).into()
}

struct Empty;

impl Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// Whether the device is moving the view, None once the view is gone.
fn tick(vp: &WeakEntity<Viewport>, last: &mut Instant, cx: &mut App) -> Option<bool> {
    let now = Instant::now();
    let dt = now.duration_since(*last).as_secs_f32() * 1000.0;
    *last = now;
    let on = super::enabled(cx, ID);
    if !cx.has_global::<State>() {
        return Some(false);
    }
    let state = cx.global_mut::<State>();
    if on != state.running {
        state.running = on;
        if on {
            reader::start(state.shared.clone());
        } else {
            reader::stop();
            let mut s = reader::lock(&state.shared);
            (s.motion, s.at, s.mask, s.pressed) = (Default::default(), None, 0, 0);
        }
    }
    if !on {
        return vp.upgrade().map(|_| false);
    }
    let (motion, at, pressed, blocked) = {
        let mut s = reader::lock(&state.shared);
        (s.motion, s.at, std::mem::take(&mut s.pressed), s.blocked.take())
    };
    let age = at.map_or(f32::INFINITY, |a| now.duration_since(a).as_secs_f32() * 1000.0);
    let nudge = config::frame(&motion, age, dt, &state.cfg);
    let pressed = config::press(0, pressed);
    let live = if age > config::STALE_MS { Default::default() } else { motion };
    let redraw = SHOWN.swap(false, Ordering::Relaxed) && live != state.shown_motion;
    state.shown_motion = live;
    if let Some(b) = blocked {
        overlay::toast(cx, Toast::error(blocked_text(&b)));
    }
    let Some(vp) = vp.upgrade() else { return None };
    vp.update(cx, |v, cx| {
        v.device_nudge(nudge, cx);
        match pressed {
            Some(Press::Fit) => v.fit_view(cx),
            Some(Press::Iso) => v.look_from(View::Iso, cx),
            None => {}
        }
    });
    if redraw {
        cx.refresh_windows();
    }
    Some(age <= config::STALE_MS || !nudge.is_zero())
}

fn hint_text(h: reader::Hint) -> String {
    match h {
        reader::Hint::Absent => tr!("spacemouse.hint.absent", cmd = "sudo systemctl enable --now spacenavd"),
        reader::Hint::Refused => tr!("spacemouse.hint.refused", cmd = "sudo systemctl restart spacenavd"),
        reader::Hint::Flatpak => {
            let id = std::env::var("FLATPAK_ID").unwrap_or_else(|_| crate::APP_ID.into());
            tr!("spacemouse.hint.flatpak", cmd = format!("flatpak override --user --device=all {id}"))
        }
    }
}

fn blocked_text(b: &reader::DeviceBlocked) -> String {
    let fix = b.hint.map(hint_text).unwrap_or_else(|| t("spacemouse.blocked.fix"));
    tr!("spacemouse.blocked.text", name = b.name.clone(), fix = fix)
}

/// The View menu's rows while the plugin is on, FundaCAD 1's contributed menu.
pub fn view_rows(cx: &App) -> Vec<MenuRow> {
    if !super::enabled(cx, ID) || !crate::commands::registered(cx, "spacemouse-object-mode") {
        return Vec::new();
    }
    let now = mode(cx);
    let mut object = MenuItem::command(cx, "spacemouse-object-mode");
    object.checked = Some(now == Mode::Object);
    let mut camera = MenuItem::command(cx, "spacemouse-camera-mode");
    camera.checked = Some(now == Mode::Camera);
    vec![
        MenuRow::Separator,
        MenuRow::Item(object),
        MenuRow::Item(camera),
        MenuRow::Separator,
        MenuRow::Item(MenuItem::command(cx, "spacemouse-settings").label(t("spacemouse.menu.view.settings"))),
    ]
}

fn axis_label(a: Axis) -> String {
    t(&format!("spacemouse.axis.{}", a.id()))
}

fn action_label(a: Action) -> String {
    t(&format!("spacemouse.action.{}", a.id()))
}

fn group(t_: &Theme, title: String, body: impl IntoIterator<Item = AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(S_1))
        .child(text(t_, FS_SMALL).font_weight(W_SEMIBOLD).child(title))
        .children(body)
        .into_any_element()
}

fn percent(
    t_: &Theme,
    id: &'static str,
    label: String,
    now: f32,
    max: f32,
    step: f32,
    unit: &'static str,
    set: fn(&mut Config, f32),
) -> AnyElement {
    use crate::shell::render_dock::{slider_frac, slider_value};
    let on_set: std::rc::Rc<dyn Fn(f32, &mut App)> =
        std::rc::Rc::new(move |f, cx| set_config(cx, |c| set(c, slider_value(0.0, max, step, f))));
    div()
        .flex()
        .items_center()
        .gap(px(S_2))
        .child(text(t_, FS_SMALL).w(px(130.)).child(label))
        .child(div().flex_1().child(crate::prefs::key_slider(t_, id, slider_frac(0.0, max, now), step / max, on_set)))
        .child(text(t_, FS_MICRO).w(px(44.)).text_color(t_.text_dim).child(format!("{now:.0}{unit}")))
        .into_any_element()
}

/// Under the plugin's row in Preferences, Plugins: the mode, the sensitivities, the live axes and the mapping.
fn section(t_: &Theme, cx: &App) -> AnyElement {
    SHOWN.store(true, Ordering::Relaxed);
    let cfg = config(cx);
    let modes = [(Mode::Object, "spacemouse.mode.object"), (Mode::Camera, "spacemouse.mode.camera")].map(|(m, key)| {
        crate::prefs::chip(t_, ("sm-mode", m as usize), t(key), cfg.mode == m)
            .on_click(move |_, _, cx| set_config(cx, |c| c.mode = m))
            .into_any_element()
    });
    let mode = group(
        t_,
        t("spacemouse.setting.mode"),
        [
            crate::prefs::row(modes),
            text(t_, FS_MICRO).text_color(t_.text_mute).child(t("spacemouse.setting.modeHint")).into_any_element(),
        ],
    );
    let sens = group(
        t_,
        t("spacemouse.group.sensitivity"),
        [
            percent(
                t_,
                "sm-pan",
                t("spacemouse.setting.panPercent"),
                cfg.pan_percent,
                config::PERCENT_MAX,
                5.,
                "%",
                |c, v| c.pan_percent = v,
            ),
            percent(
                t_,
                "sm-zoom",
                t("spacemouse.setting.zoomPercent"),
                cfg.zoom_percent,
                config::PERCENT_MAX,
                5.,
                "%",
                |c, v| c.zoom_percent = v,
            ),
            percent(
                t_,
                "sm-orbit",
                t("spacemouse.setting.orbitPercent"),
                cfg.orbit_percent,
                config::PERCENT_MAX,
                5.,
                "%",
                |c, v| c.orbit_percent = v,
            ),
            percent(
                t_,
                "sm-deadzone",
                t("spacemouse.setting.deadzone"),
                cfg.deadzone,
                config::DEADZONE_MAX,
                1.,
                "",
                |c, v| c.deadzone = v,
            ),
            text(t_, FS_MICRO).text_color(t_.text_mute).child(t("spacemouse.setting.deadzoneHint")).into_any_element(),
            percent(
                t_,
                "sm-cross",
                t("spacemouse.setting.crossAxis"),
                cfg.cross_axis_percent,
                config::CROSS_AXIS_MAX * 100.,
                1.,
                "%",
                |c, v| c.cross_axis_percent = v,
            ),
            text(t_, FS_MICRO).text_color(t_.text_mute).child(t("spacemouse.setting.crossAxisHint")).into_any_element(),
        ],
    );
    let live = cx.try_global::<State>().map(|s| s.shown_motion).unwrap_or_default();
    let quiet = config::suppressed(&live, &cfg);
    let bars = Axis::ALL.into_iter().map(|a| {
        let v = (a.of(&live) / 350.0).clamp(-1.0, 1.0);
        let fill = if quiet.contains(&a) { t_.text_mute } else { t_.accent };
        let track = div().relative().flex_1().h(px(8.)).rounded(px(R_PILL)).bg(t_.raised_2).child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(relative(0.5 + v.min(0.0) * 0.5))
                .w(relative(v.abs() * 0.5))
                .rounded(px(R_PILL))
                .bg(fill),
        );
        div()
            .flex()
            .items_center()
            .gap(px(S_2))
            .child(text(t_, FS_MICRO).w(px(150.)).child(axis_label(a)))
            .child(track)
            .into_any_element()
    });
    let mut axes: Vec<AnyElement> =
        vec![text(t_, FS_MICRO).text_color(t_.text_mute).child(t("spacemouse.panel.axesHint")).into_any_element()];
    axes.extend(bars);
    axes.extend(quiet.iter().map(|a| {
        text(t_, FS_MICRO)
            .text_color(t_.text_mute)
            .child(tr!("spacemouse.panel.suppressed", axis = axis_label(*a)))
            .into_any_element()
    }));
    if let Some(h) = reader::blocked_hint(reader::in_flatpak(), None) {
        axes.push(
            text(t_, FS_MICRO)
                .text_color(t_.warn)
                .child(tr!("spacemouse.panel.flatpak", hint = hint_text(h)))
                .into_any_element(),
        );
    }
    let mapping = Action::ALL.into_iter().filter(|a| *a != Action::Roll).map(|a| {
        let b = cfg.binding(a);
        let chips = Axis::ALL.into_iter().map(move |src| {
            crate::prefs::chip(
                t_,
                SharedString::from(format!("sm-bind-{}-{}", a.id(), src.id())),
                src.id().to_uppercase(),
                b.src == src,
            )
            .on_click(move |_, _, cx| set_config(cx, |c| c.set_binding(a, Binding { src, invert: b.invert })))
            .into_any_element()
        });
        let flip = crate::prefs::checkbox(
            t_,
            SharedString::from(format!("sm-flip-{}", a.id())),
            t("spacemouse.panel.flip"),
            b.invert,
        )
        .on_click(move |_, _, cx| set_config(cx, |c| c.set_binding(a, Binding { src: b.src, invert: !b.invert })))
        .into_any_element();
        div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(S_2))
            .child(text(t_, FS_SMALL).w(px(100.)).child(action_label(a)))
            .child(crate::prefs::row(chips))
            .child(flip)
            .into_any_element()
    });
    div()
        .flex()
        .flex_col()
        .gap(px(S_2 * 2.))
        .child(mode)
        .child(sens)
        .child(group(t_, t("spacemouse.panel.axesTitle"), axes))
        .child(group(t_, t("spacemouse.panel.mappingTitle"), mapping))
        .into_any_element()
}
