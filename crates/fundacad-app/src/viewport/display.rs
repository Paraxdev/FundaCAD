//! How the view draws, as set from the view controls column: shading, projection, overlays, X-ray, wireframe and
//! the sketch switches. Kept in the settings store under FundaCAD 1's names, X-ray and wireframe only for the run.

#[cfg(test)]
#[path = "display_tests.rs"]
mod tests;

use std::cell::Cell;
use std::collections::BTreeMap;

use gpui::Context;
use serde::{Deserialize, Serialize};

use super::camera::{Camera, PITCH_LIMIT};
use super::studio::{Studio, Workspace};
use super::Viewport;
use crate::selection::Filter;
use crate::settings;
use crate::sketch::palette::Palette;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ViewMode {
    Matcap,
    #[default]
    Realtime,
    Pathtraced,
}

impl ViewMode {
    pub const ALL: [ViewMode; 3] = [ViewMode::Matcap, ViewMode::Realtime, ViewMode::Pathtraced];

    pub fn label(self) -> String {
        let mode = match self {
            ViewMode::Matcap => "matcap",
            ViewMode::Realtime => "realtime",
            ViewMode::Pathtraced => "pathtraced",
        };
        crate::i18n::tr!("viewControls.mode", mode = mode)
    }

    pub fn icon(self) -> &'static str {
        match self {
            ViewMode::Matcap => "view-matcap",
            ViewMode::Realtime => "view-realtime",
            ViewMode::Pathtraced => "view-pathtraced",
        }
    }

    /// Why the mode cannot be chosen: Path traced while the probe is out or this machine cannot trace, Realtime where
    /// the renderer keeps its studio off.
    pub fn block(self) -> Option<String> {
        match self {
            ViewMode::Matcap => None,
            ViewMode::Realtime => gpui_wgpu::shared_context()
                .filter(|c| super::renderer::studio_off(&c.device))
                .map(|_| crate::i18n::t("viewMode.blocked.vulkan")),
            ViewMode::Pathtraced => super::trace::block(),
        }
    }

    /// Blocked, but choosing it starts the tracer again.
    pub fn can_retry(self) -> bool {
        self == ViewMode::Pathtraced && super::trace::avail::get().can_retry()
    }

    /// The mode as someone chose it, which starts a tracer that stopped again.
    pub fn chosen(self) -> ViewMode {
        if self == ViewMode::Pathtraced {
            super::trace::worker::retry();
        }
        self
    }

    /// The next mode that can be chosen, skipping blocked ones.
    pub fn cycle(self, back: bool) -> ViewMode {
        let mut m = self.step(back);
        while m.block().is_some() && m != self {
            m = m.step(back);
        }
        m
    }

    /// The next mode round the list, the one before it when `back`.
    pub fn step(self, back: bool) -> ViewMode {
        let at = Self::ALL.iter().position(|m| *m == self).unwrap_or(1);
        let n = Self::ALL.len();
        Self::ALL[if back { (at + n - 1) % n } else { (at + 1) % n }]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Matcap {
    #[default]
    Studio,
    Clay,
    Metal,
    Wax,
}

impl Matcap {
    pub const ALL: [Matcap; 4] = [Matcap::Studio, Matcap::Clay, Matcap::Metal, Matcap::Wax];

    pub fn id(self) -> &'static str {
        match self {
            Matcap::Studio => "studio",
            Matcap::Clay => "clay",
            Matcap::Metal => "metal",
            Matcap::Wax => "wax",
        }
    }

    pub fn label(self) -> String {
        crate::i18n::tr!("viewControls.matcapStyle", style = self.id())
    }

    /// The swatch's lit and shadowed colour, standing in for FundaCAD 1's rendered sphere.
    pub fn swatch(self) -> (u32, u32) {
        match self {
            Matcap::Studio => (0xe8ecf2, 0x5b6573),
            Matcap::Clay => (0xe9c9a8, 0x8a5a3c),
            Matcap::Metal => (0xf4f6f8, 0x3a3f46),
            Matcap::Wax => (0xf3e6c4, 0xa07c4a),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Projection {
    Persp,
    Ortho,
    #[default]
    Auto,
}

impl Projection {
    pub const ALL: [Projection; 3] = [Projection::Persp, Projection::Ortho, Projection::Auto];

    pub fn next(self) -> Projection {
        let at = Self::ALL.iter().position(|p| *p == self).unwrap_or(0);
        Self::ALL[(at + 1) % Self::ALL.len()]
    }

    pub fn id(self) -> &'static str {
        match self {
            Projection::Persp => "persp",
            Projection::Ortho => "ortho",
            Projection::Auto => "auto",
        }
    }

    pub fn label(self) -> String {
        crate::i18n::t(&format!("viewControls.projection.{}", self.id()))
    }

    pub fn hint(self) -> Option<String> {
        (self == Projection::Auto).then(|| crate::i18n::t("viewControls.projection.autoStraight"))
    }

    /// Whether `cam` draws orthographic under this mode.
    pub fn ortho_for(self, cam: &Camera) -> bool {
        match self {
            Projection::Persp => false,
            Projection::Ortho => true,
            Projection::Auto => !ORBITING.get() && straight_on(cam),
        }
    }
}

/// Looking along an axis within half a degree, as FundaCAD 1's AXIS_SNAP_COS: a standard view, or orbited onto the
/// top or bottom stop.
pub fn straight_on(cam: &Camera) -> bool {
    const E: f32 = 1e-3;
    if cam.pitch.abs() >= PITCH_LIMIT - E {
        return true;
    }
    let (sin_pitch, cos_pitch) = cam.pitch.sin_cos();
    let (sin_yaw, cos_yaw) = cam.yaw.sin_cos();
    let look = glam::Vec3::new(cos_pitch * cos_yaw, cos_pitch * sin_yaw, sin_pitch).abs();
    look.max_element() >= AXIS_SNAP_COS
}

const AXIS_SNAP_COS: f32 = 0.999_961_9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayKind {
    Edges,
    Highlight,
    Grid,
    Origin,
    Sketches,
    SketchLabels,
    Handles,
    Stress,
    References,
}

impl OverlayKind {
    pub const ALL: [OverlayKind; 9] = [
        OverlayKind::Edges,
        OverlayKind::Highlight,
        OverlayKind::Grid,
        OverlayKind::Origin,
        OverlayKind::Sketches,
        OverlayKind::SketchLabels,
        OverlayKind::Handles,
        OverlayKind::Stress,
        OverlayKind::References,
    ];

    /// FundaCAD 1's OVERLAY_KINDS name, the key it is saved under.
    pub fn id(self) -> &'static str {
        match self {
            OverlayKind::Edges => "edges",
            OverlayKind::Highlight => "highlight",
            OverlayKind::Grid => "grid",
            OverlayKind::Origin => "origin",
            OverlayKind::Sketches => "sketches",
            OverlayKind::SketchLabels => "sketchLabels",
            OverlayKind::Handles => "handles",
            OverlayKind::Stress => "stress",
            OverlayKind::References => "references",
        }
    }

    pub fn label(self) -> String {
        crate::i18n::tr!("viewControls.overlay", kind = self.id())
    }
}

/// FundaCAD 1's OverlayState: the master switch leaves `kinds` as they were, which Clean view turns back on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Overlays {
    pub on: bool,
    #[serde(default)]
    pub kinds: BTreeMap<String, bool>,
}

impl Default for Overlays {
    fn default() -> Self {
        Self { on: true, kinds: BTreeMap::new() }
    }
}

impl Overlays {
    /// The kind's own switch, whatever the master says.
    pub fn kind(&self, k: OverlayKind) -> bool {
        self.kinds.get(k.id()).copied().unwrap_or(true)
    }

    pub fn set(&mut self, k: OverlayKind, on: bool) {
        self.kinds.insert(k.id().to_string(), on);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StripeDirection {
    #[default]
    Horizontal,
    Vertical,
    Diagonal,
}

impl StripeDirection {
    pub const ALL: [StripeDirection; 3] =
        [StripeDirection::Horizontal, StripeDirection::Vertical, StripeDirection::Diagonal];

    pub fn id(self) -> &'static str {
        match self {
            StripeDirection::Horizontal => "horizontal",
            StripeDirection::Vertical => "vertical",
            StripeDirection::Diagonal => "diagonal",
        }
    }

    pub fn label(self) -> String {
        crate::i18n::t(match self {
            StripeDirection::Horizontal => "viewControls.zebra.horizontal",
            StripeDirection::Vertical => "viewControls.zebra.vertical",
            StripeDirection::Diagonal => "viewControls.zebra.diagonal",
        })
    }
}

/// How the zebra stripes run, FundaCAD 1's zebraStripes.ts.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stripes {
    pub direction: StripeDirection,
    pub width: u8,
}

impl Stripes {
    pub const MIN_WIDTH: u8 = 1;
    pub const MAX_WIDTH: u8 = 5;

    /// The shader's `light.y`, 0 being no stripes: tens the direction, ones the width.
    pub fn uniform(self) -> f32 {
        let width = self.width.clamp(Self::MIN_WIDTH, Self::MAX_WIDTH);
        f32::from(self.direction as u8 * 10 + width)
    }
}

impl Default for Stripes {
    fn default() -> Self {
        Self { direction: StripeDirection::default(), width: 3 }
    }
}

/// What the workspace that is not open draws with, FundaCAD 1 keeps the two apart.
#[derive(Clone, Debug, Default, PartialEq)]
struct Away {
    view_mode: ViewMode,
    kept_mode: Option<ViewMode>,
    overlays: Overlays,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Display {
    pub view_mode: ViewMode,
    /// The choice the settings keep while Realtime stands in for it.
    kept_mode: Option<ViewMode>,
    pub matcap: Matcap,
    pub matcap_tint: bool,
    pub overlays: Overlays,
    pub xray: bool,
    pub wireframe: bool,
    pub projection: Projection,
    /// The settings' projection while a saved view shows its own.
    own_projection: Option<Projection>,
    /// The Sketch Palette's switches, which the Snapping popover shows too.
    pub sketch: Palette,
    pub workspace: Workspace,
    away: Away,
    pub studio: Studio,
    pub trace: super::trace::TracePrefs,
    /// FundaCAD 1's surface analysis, not saved: zebra stripes, a colour per body and curvature combs on the edges.
    pub zebra: bool,
    /// Saved, unlike the switch.
    pub stripes: Stripes,
    pub body_colors: bool,
    pub combs: bool,
}

/// The one mode of both workspaces an earlier version kept.
const OLD_VIEW_MODE_KEY: &str = "viewMode";
const MATCAP_KEY: &str = "matcapStyle";
const TINT_KEY: &str = "matcapTint";
const PROJECTION_KEY: &str = "projection";
const SKETCH_KEY: &str = "sketchPalette";
const STRIPES_KEY: &str = "zebraStripes";

fn view_mode_key(w: Workspace) -> &'static str {
    match w {
        Workspace::Model => "viewModeModel",
        Workspace::Render => "viewModeRender",
    }
}

fn overlays_key(w: Workspace) -> &'static str {
    match w {
        Workspace::Model => "overlaysModel",
        Workspace::Render => "overlaysRender",
    }
}

impl Away {
    /// As saved for `w`. A workspace never saved apart takes the choice both shared.
    fn load(w: Workspace) -> Self {
        let mode = settings::read(view_mode_key(w)).or_else(|| settings::read(OLD_VIEW_MODE_KEY));
        let overlays = settings::read(overlays_key(w)).or_else(|| settings::read(overlays_key(Workspace::Model)));
        Self { view_mode: mode.unwrap_or_default(), kept_mode: None, overlays: overlays.unwrap_or_default() }
    }

    fn save(&self, w: Workspace) {
        settings::write(view_mode_key(w), &self.kept_mode.unwrap_or(self.view_mode));
        settings::write(overlays_key(w), &self.overlays);
    }
}

impl Display {
    pub fn load() -> Self {
        let Away { view_mode, kept_mode, overlays } = Away::load(Workspace::Model);
        Self {
            view_mode,
            kept_mode,
            matcap: settings::read(MATCAP_KEY).unwrap_or_default(),
            matcap_tint: settings::read(TINT_KEY).unwrap_or(true),
            overlays,
            xray: false,
            wireframe: false,
            projection: settings::read(PROJECTION_KEY).unwrap_or_default(),
            sketch: settings::read(SKETCH_KEY).unwrap_or_default(),
            workspace: Workspace::Model,
            away: Away::load(Workspace::Render),
            studio: Studio::load(),
            trace: super::trace::TracePrefs::load(),
            own_projection: None,
            zebra: false,
            stripes: settings::read(STRIPES_KEY).unwrap_or_default(),
            body_colors: false,
            combs: false,
        }
    }

    pub fn save(&self) {
        let open = Away { view_mode: self.view_mode, kept_mode: self.kept_mode, overlays: self.overlays.clone() };
        open.save(self.workspace);
        self.away.save(self.workspace.other());
        settings::write(MATCAP_KEY, &self.matcap);
        settings::write(TINT_KEY, &self.matcap_tint);
        settings::write(PROJECTION_KEY, &self.own_projection());
        settings::write(SKETCH_KEY, &self.sketch);
        settings::write(STRIPES_KEY, &self.stripes);
        self.studio.save();
        self.trace.save();
    }

    /// Opens workspace `w`, with the mode and the overlays it was left with.
    pub fn enter(&mut self, w: Workspace) {
        if w == self.workspace {
            return;
        }
        self.workspace = w;
        if let Some(own) = self.own_projection.take() {
            self.projection = own;
        }
        std::mem::swap(&mut self.view_mode, &mut self.away.view_mode);
        std::mem::swap(&mut self.kept_mode, &mut self.away.kept_mode);
        std::mem::swap(&mut self.overlays, &mut self.away.overlays);
    }

    /// Draws with the projection of a saved view until Render is left or another is picked.
    pub(super) fn lend(&mut self, projection: Projection) {
        self.own_projection.get_or_insert(self.projection);
        self.projection = projection;
    }

    /// The projection the settings hold.
    pub(super) fn own_projection(&self) -> Projection {
        self.own_projection.unwrap_or(self.projection)
    }

    /// The mode as someone chose it, which the settings then hold.
    pub fn pick(&mut self, m: ViewMode) {
        self.view_mode = m;
        self.kept_mode = None;
    }

    /// Path traced gives way to Realtime, `for_good` also in the settings.
    pub(super) fn drop_trace(&mut self, for_good: bool) {
        self.kept_mode = (!for_good).then_some(self.view_mode);
        self.view_mode = ViewMode::Realtime;
        if for_good {
            self.save();
        }
    }

    /// Whether an overlay draws: its own switch under the master one.
    pub fn shows(&self, k: OverlayKind) -> bool {
        self.overlays.on && self.overlays.kind(k)
    }

    /// Whether the open sketch's dimensions draw: the palette's switch and the overlay's.
    pub fn sketch_dimensions(&self) -> bool {
        self.sketch.dimensions && self.shows(OverlayKind::SketchLabels)
    }

    /// The constraint badges, which FundaCAD 1 hid with the dimensions.
    pub fn sketch_marks(&self) -> bool {
        self.sketch.constraints && self.shows(OverlayKind::SketchLabels)
    }
}

// Note: motion.rs builds a Camera field by field and must not change here, so the mode the camera's projection
// reads lives beside it instead of on it, per thread so tests running side by side keep their own.
thread_local! {
    static PROJECTION: Cell<Projection> = const { Cell::new(Projection::Persp) };
    static SKETCH_FLAT: Cell<bool> = const { Cell::new(false) };
    static ORBITING: Cell<bool> = const { Cell::new(false) };
}

/// Automatic projection holds while an orbit is turning, so the view does not flip as it crosses an axis.
pub(super) fn set_orbiting(on: bool) {
    ORBITING.set(on);
}

/// The mode the camera draws with: the one picked, orthographic while a sketch is open, as FundaCAD 1's setSketchFlat.
pub(super) fn projection() -> Projection {
    if SKETCH_FLAT.get() {
        Projection::Ortho
    } else {
        PROJECTION.get()
    }
}

pub(super) fn publish(p: Projection) {
    PROJECTION.set(p);
}

pub(super) fn set_sketch_flat(on: bool) {
    SKETCH_FLAT.set(on);
}

impl Viewport {
    pub(super) fn load_display() -> Display {
        let mut d = Display::load();
        if [d.view_mode, d.away.view_mode].contains(&ViewMode::Pathtraced) && super::trace::avail::died_starting() {
            for mode in [&mut d.view_mode, &mut d.away.view_mode] {
                if *mode == ViewMode::Pathtraced {
                    *mode = ViewMode::Realtime;
                }
            }
            super::trace::avail::note_boot_fallback();
        }
        publish(d.projection);
        d
    }

    pub fn display(&self) -> &Display {
        &self.win.display
    }

    pub fn set_display(&mut self, mut d: Display, cx: &mut Context<Self>) {
        let now = &self.win.display;
        if d == *now {
            return;
        }
        if d.workspace != now.workspace {
            super::camera::apply_stored_fov();
        } else if d.projection != now.projection {
            d.own_projection = None;
        }
        d.save();
        publish(d.projection);
        self.win.display = d;
        self.apply_sketch_switches();
        cx.notify();
    }

    /// Takes the display settings as they are stored now, in the workspace that is open.
    pub fn reload_display(&mut self, cx: &mut Context<Self>) {
        let mut d = Display::load();
        d.enter(self.win.display.workspace);
        self.set_display(d, cx);
    }

    /// Why the chosen Path traced view stands still, FundaCAD 1's paused states in its order.
    pub fn trace_paused(&self) -> Option<String> {
        let d = self.display();
        if d.view_mode != ViewMode::Pathtraced || ViewMode::Pathtraced.block().is_some() {
            return None;
        }
        let why = if self.clip_plane().is_some() {
            "section"
        } else if d.xray {
            "xray"
        } else if d.wireframe {
            "wireframe"
        } else if self.sketch.is_some() {
            "sketch"
        } else {
            return None;
        };
        Some(crate::i18n::tr!("viewControls.mode.paused", why = why))
    }

    pub fn filter(&self) -> Filter {
        self.picking.filter
    }

    /// One square of the ground grid at the orbit target in millimetres, as FundaCAD 1's readout shows it.
    pub fn grid_step_mm(&self) -> f64 {
        super::ground::cell(self.win.camera.per_pixel(self.win.bounds.size.height.as_f32())) as f64
    }
}
