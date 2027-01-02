mod ambient;
mod anchor;
mod ao;
mod area;
#[cfg(test)]
#[path = "area_escape_tests.rs"]
mod area_escape_tests;
mod area_lights;
mod axis_handles;
mod batch;
#[cfg(test)]
#[path = "batch_tests.rs"]
mod batch_tests;
mod blend;
mod blend_chain;
mod blend_faces;
mod blend_handle;
pub mod blend_tool;
mod bloom;
mod blur;
mod body_buffers;
mod build_log;
mod build_stop;
pub mod build_wait;
#[cfg(test)]
#[path = "build_wait_tests.rs"]
mod build_wait_tests;
mod camera;
pub mod cameras;
mod canvas_open;
mod carry_on;
pub mod catcher;
mod choice;
mod clip;
mod combs;
pub mod contact_stop;
mod context;
mod cover;
mod crease;
mod curve_pick;
mod cut_lines;
mod datum_refs;
mod datums;
mod demo;
pub mod device;
mod display;
#[cfg(test)]
#[path = "dispose_tests.rs"]
mod dispose_tests;
mod doc_list;
mod drag;
mod drag_chip;
mod drive_play;
pub(crate) mod dwell;
mod edge_band;
mod edge_drag;
mod edge_ends;
mod edge_follow;
pub mod edge_len;
mod edge_plan;
mod edge_rows;
mod edge_sharp;
mod edges;
mod enclosure;
pub mod env_library;
mod environment;
pub mod explode;
mod face_follow;
mod face_runs;
mod face_sets;
mod face_walk;
#[cfg(test)]
#[path = "floor_clip_tests.rs"]
mod floor_clip_tests;
pub mod fps;
#[cfg(test)]
#[path = "fps_tests.rs"]
mod fps_tests;
#[cfg(test)]
#[path = "frame_cost_tests.rs"]
mod frame_cost_tests;
pub mod freeform_edit;
mod gesture;
mod gizmo;
mod gizmo_joint;
mod gizmo_revolve;
#[cfg(test)]
#[path = "glass_look_tests.rs"]
mod glass_look_tests;
mod guest;
#[cfg(test)]
#[path = "leave_hover_tests.rs"]
mod leave_hover_tests;
#[cfg(test)]
#[path = "lit_takes_tests.rs"]
mod lit_takes_tests;
#[cfg(test)]
#[path = "lit_whole_tests.rs"]
mod lit_whole_tests;
mod mechanism_drive;
pub mod mechanism_pick;
mod move_preview;
pub use move_preview::{bodies as move_bodies, placement};
mod next_pull;
mod pin;
mod push_drag;
#[cfg(test)]
#[path = "studio_build_tests.rs"]
mod studio_build_tests;
#[cfg(test)]
pub use gizmo::feel::move_step;
#[cfg(test)]
pub use gizmo::parts::snap_scale_factor;
pub use gizmo::typed::Typed;
mod bounce;
pub mod box_press;
mod bvh;
#[cfg(test)]
#[path = "empty_click_tests.rs"]
mod empty_click_tests;
mod env_backdrop;
#[cfg(test)]
#[path = "face_tools_tests.rs"]
mod face_tools_tests;
#[cfg(test)]
#[path = "finger_tests.rs"]
pub(crate) mod finger_tests;
mod ground;
mod highlight;
mod hole_spots;
pub mod import_colors;
pub mod import_looks;
pub mod inertia;
pub mod inspecting;
mod issues;
mod jitter;
pub mod key_aim;
#[cfg(test)]
#[path = "lamp_seam_tests.rs"]
mod lamp_seam_tests;
mod lamp_shadows;
pub mod light_gizmo;
pub mod lights;
pub mod long_side;
pub mod look;
pub mod material;
pub mod material_drop;
pub mod material_groups;
pub mod material_kinds;
pub use fundacad_core::material_library;
#[cfg(test)]
#[path = "curve_tool_tests.rs"]
mod curve_tool_tests;
pub mod mesh;
pub mod mirror;
pub mod motion;
mod motion_quality;
pub mod navigate;
mod near;
mod origin_tiles;
mod over_trace;
pub mod paint;
pub mod panorama;
mod pass_time;
mod patch_marks;
#[cfg(test)]
#[path = "path_pattern_tests.rs"]
mod path_pattern_tests;
mod pick;
mod pick_color;
mod pick_scope;
pub mod picture_frame;
pub mod pictures;
#[cfg(test)]
#[path = "pipe_tool_tests.rs"]
mod pipe_tool_tests;
pub mod placement;
pub mod placing;
pub mod plugin_view;
pub mod point_at;
pub mod point_pick;
mod popup_spot;
pub mod power;
mod profile_walk;
mod profiles;
mod prop_gizmo;
pub mod props;
mod push_faces;
mod quick_measure;
mod radial_drag;
mod reach;
pub mod refimages;
mod reflect;
mod refract;
pub(crate) mod refusal;
mod relief;
mod renderer;
pub mod repick;
mod resolve;
#[cfg(test)]
#[path = "rib_tool_tests.rs"]
mod rib_tool_tests;
mod round_face;
mod round_mesh;
mod round_now;
mod round_pick;
pub mod scene;
#[cfg(test)]
#[path = "scene_aabb_tests.rs"]
mod scene_aabb_tests;
#[cfg(test)]
#[path = "scene_closed_tests.rs"]
mod scene_closed_tests;
#[cfg(test)]
#[path = "scene_index_tests.rs"]
mod scene_index_tests;
#[cfg(test)]
#[path = "scene_set_tests.rs"]
mod scene_set_tests;
mod screw;
pub mod section_tool;
mod select;
mod select_other;
mod session;
pub mod shader_clip;
pub mod shader_curve;
pub mod shader_frames;
pub mod shader_graph;
pub mod shader_guide;
pub mod shader_mean;
pub mod shader_outputs;
pub mod shader_program;
pub mod shader_ramp;
pub mod shader_reroute;
pub mod shader_source;
mod shadow;
#[cfg(test)]
#[path = "shadow_tests.rs"]
mod shadow_tests;
#[cfg(feature = "shot")]
pub mod shot_pick;
mod sketch_box;
mod sketch_pattern;
mod sketch_pattern_gizmo;
mod sketch_project;
mod sketch_start;
mod sketch_text;
pub use sketch_text::Fonts;
mod sketching;
pub(crate) mod stage;
mod stage_surround;
#[cfg(test)]
#[path = "status_tests.rs"]
mod status_tests;
mod steps;
mod stream;
#[cfg(test)]
#[path = "stream_tests.rs"]
mod stream_tests;
pub mod stress_overlay;
pub mod studio;
mod studio_env;
pub mod studio_lamps;
pub mod studio_look;
mod stutter;
mod sweep_outline;
mod taa;
mod telling;
mod thickness;
pub mod thumbnail;
#[cfg(test)]
#[path = "tinted_tests.rs"]
mod tinted_tests;
mod tool_focus;
mod touch;
pub mod trace;
mod turns;
mod undo;
mod view_override;
mod view_step;
mod views;
pub(crate) mod visible;
pub mod wear;
mod wear_map;
mod wire;

pub use highlight::SELECT as USUAL_SELECT;
pub use sketching::{install as install_sketch, LitBy, CURVE, LOOSE_OPEN};
pub use views::View;

use std::path::Path;
use std::sync::Arc;

use fundacad_client::{Doc, Event, Mesh as EngineMesh};
use fundacad_core::body_ids::same_but_map;
use glam::{Vec2, Vec3};
use gpui::prelude::FluentBuilder as _;
use gpui::*;

pub use blur::Frost;
pub use camera::{apply_stored_fov, fov_y, store_fov, stored_fov, Camera, FOV_MAX, FOV_MIN};
pub use canvas_open::CanvasOpen;
pub use carry_on::CarryOn;
pub use choice::PickChoice;
pub use combs::COMB_COLOR;
pub use context::{CanvasClick, CanvasTarget, SketchMenu};
pub use display::{Display, Matcap, OverlayKind, Projection, StripeDirection, Stripes, ViewMode};
pub use profiles::ProfileExtrude;
pub use push_drag::FreeChoice;
pub use radial_drag::RoundSize;
pub use round_face::COLLAPSE_FRACTION;

/// True once after the start fell back to Realtime because the last run died starting the tracer.
pub fn trace_boot_fallback() -> bool {
    trace::avail::take_boot_fallback()
}
pub use ambient::GizmoGrab;
#[allow(unused_imports, reason = "the shell and the tools read it")]
pub use blend::EdgeReadout;
pub use freeform_edit::{FreeformMade, FreeformView};
pub use gesture::CanvasGesture;
#[allow(unused_imports, reason = "fc2/shell reads it for History")]
pub use issues::FeatureIssue;
pub use mechanism_pick::MechanismMade;
use motion::ease;
use pick::Hit;
pub use point_pick::PointsPicked;
pub use popup_spot::{fit_x, PopupCommit, PopupPicked};
pub use refimages::Calibrating;
pub use renderer::Picture;
use renderer::{Overlay, Renderer};
use scene::Scene;

/// A UI thread step over this is logged, the stream's frame target.
const SLOW_MS: u128 = 50;
const KEPT_REBUILDS: usize = 5;
/// How long the status keeps a line that nothing later would clear.
const STATUS_HOLD: std::time::Duration = std::time::Duration::from_secs(6);
pub use session::ToolRun;
pub(crate) use undo::UndoStack;
pub use view_step::StepDir;

use crate::engine::{self, Opened, Session};
use crate::i18n::{self, tr};
use crate::plastic::{self, Grip};
use crate::prefs::render_mode::RenderMode;

/// Index GPUI samples the main 3D view from.
const MAIN_TEXTURE: u32 = gpui_wgpu::EXTERNAL_TEXTURE_BASE;

#[derive(Clone, Copy, PartialEq)]
enum Nav {
    Orbit,
    Pan,
    Zoom,
}

/// A face being pushed: its feature's value follows the cursor, the cap is stretched on the GPU between engine meshes.
struct Push {
    grip: Grip,
    body: String,
    axis: Vec3,
    anchor: Vec3,
    grabbed: f32,
    value: f64,
    /// Where the cap sits in the mesh on screen, as an offset along `axis`.
    mesh_plane: f32,
    mask: Vec<f32>,
    mask_body: usize,
    /// The mesh on screen does not show the cap where its value puts it, so nothing is stretched.
    lost: bool,
    /// Each value sent, with the document revision it made.
    sent: Vec<(u64, f64)>,
    /// The revision of the mesh on screen.
    shown: u64,
    released: bool,
    /// The document before the drag, the undo step it makes.
    before: Doc,
    /// Names the undo step it makes, for the chip and for a distance the engine takes back.
    key: String,
    /// The press-pull of the same face, which the chip can flip the drag to.
    alt: Option<Grip>,
    /// The feature the grip edits and the one that owns its faces in the mesh, a later fillet for a trimmed cap.
    faces: (String, String),
    snaps: plastic::snap::Snaps,
    snapped: Option<plastic::snap::Snapped>,
    /// The last value that built, and why the engine refused the one on screen.
    good: f64,
    why: Option<String>,
}

impl Push {
    /// Whose faces in the mesh ride with the grip, which may since have flipped to its press-pull.
    fn mesh_owner(&self) -> &str {
        match self.grip.feature == self.faces.0 {
            true => &self.faces.1,
            false => &self.grip.feature,
        }
    }

    fn target_plane(&self) -> f32 {
        self.plane_at(self.value)
    }

    fn plane_at(&self, value: f64) -> f32 {
        self.anchor.dot(self.axis) + self.grip.travel(value)
    }

    /// Released, and the mesh of the last value sent is on screen.
    fn settled(&self) -> bool {
        self.released && self.sent.last().is_none_or(|(r, _)| self.shown >= *r)
    }

    /// The value the mesh of `revision` was built with.
    fn value_at(&self, revision: u64) -> f64 {
        self.sent.iter().rev().find(|(r, _)| *r <= revision).map_or(self.grip.start, |(_, v)| *v)
    }
}

/// What belongs to the window and outlives the document it shows. The revisions and counts here only go up, so nothing
/// that compares them takes a new document for the one before.
pub(crate) struct ViewWindow {
    /// What of the document's props is drawn, nothing outside Render.
    props: props::Shown,
    camera: Camera,
    hooks: Vec<std::rc::Rc<dyn plugin_view::ViewHook>>,
    motion: motion::Motion,
    lowered: power::Lowered,
    pace: motion_quality::Pace,
    stutter: stutter::Stutter,
    /// The view's size and rendering mode at the last frame, a change of them is not the machine being slow.
    paced: Option<(Size<Pixels>, RenderMode)>,
    /// The rendering modes the view was called slow in, each said once.
    slow_told: Vec<RenderMode>,
    renderer: Option<Renderer>,
    pub(crate) bounds: Bounds<Pixels>,
    backend: Option<String>,
    /// Where the pointer last moved over the view with no button held, None once it left or pressed.
    pointer: Option<Point<Pixels>>,
    mask_revision: u64,
    /// Counts every change to the open document, and `opened` every document opened, so watchers skip a redraw.
    changes: u64,
    scene_revision: u64,
    opened: u64,
    /// Counts every tool started.
    runs: u64,
    background: [u8; 3],
    /// The color of everything picked when the theme or the person chose one, None for each part's usual one.
    select: Option<u32>,
    frosted: Vec<Frost>,
    pub fps: fps::FpsMeter,
    /// The camera and scene the last counted frame drew: GPUI paints the viewport on every window frame, a caret
    /// blink too, and only a frame showing something new counts, as FundaCAD 1 renders on demand.
    fps_drew: Option<(camera::Camera, u64)>,
    stream_token: u64,
    display: Display,
    trace: trace::Host,
    reliefs: relief::Reliefs,
    nears: near::Nears,
    /// The window's scale factor at the last paint, which sizes the traced picture.
    trace_scale: f32,
    /// The on screen keyboard was asked for, and a tap on a value just now asked for it.
    keyboard: bool,
    value_tap: bool,
}

impl ViewWindow {
    fn new(display: Display) -> Self {
        Self {
            props: Default::default(),
            camera: Camera::default(),
            hooks: Vec::new(),
            motion: Default::default(),
            lowered: Default::default(),
            pace: Default::default(),
            stutter: Default::default(),
            paced: None,
            slow_told: Vec::new(),
            renderer: None,
            bounds: Bounds::default(),
            backend: None,
            pointer: None,
            mask_revision: 0,
            changes: 0,
            scene_revision: 0,
            opened: 0,
            runs: 0,
            background: [23, 26, 31],
            select: None,
            frosted: Vec::new(),
            fps: fps::FpsMeter::default(),
            fps_drew: None,
            stream_token: 0,
            display,
            trace: trace::Host::new(MAIN_TEXTURE + 1),
            reliefs: Default::default(),
            nears: Default::default(),
            trace_scale: 1.0,
            keyboard: false,
            value_tap: false,
        }
    }
}

/// What makes an edit: the window or an assistant, the running tool on its own step, or a whole document coming in.
#[derive(Clone, Copy, PartialEq)]
enum By {
    Window,
    Tool,
    Replacing,
}

/// The undo key of a step that put another document in the place of the open one.
const REPLACED: &str = "replaced";

/// The view of the open document. Everything outside `win` is that document's own, and the next one starts it anew.
pub struct Viewport {
    pub(crate) win: ViewWindow,
    hover_fade: motion::Fade<(usize, u32, bool)>,
    select_fade: motion::Ramp,
    scene: Scene,
    radius: f32,
    fitted: bool,
    /// The sketch's flat view waits for the flight to the plane to land.
    flat_pending: bool,
    /// The way the view looked before the open sketch, and whether the view was navigated since.
    pre_sketch: Option<(f32, f32)>,
    /// The shape last dropped half drawn, and the document then.
    dropped: Option<(crate::sketch::half::Half, crate::tools::Doc)>,
    sketch_navigated: bool,
    /// A gesture moved the view since the last flight, so a named view first settles the target.
    unsettled: bool,
    nav: Option<navigate::NavDrag>,
    session: Option<Session>,
    cube_pick: Option<view_override::CubePick>,
    hover: Option<(Hit, Result<Grip, String>)>,
    /// A new mesh landed, the next paint picks again under a resting pointer.
    repick: bool,
    material_aim: Option<(usize, u32)>,
    /// The document and selection the panel last said "went on faces" for, once per selection.
    pub material_told: Option<(u64, u64)>,
    push: Option<Push>,
    next_pull: Option<next_pull::NextPull>,
    /// The parameter a face drag changes, by the parameter whose expression rests on more than one, as last asked.
    free_picks: std::collections::HashMap<String, String>,
    move_preview: Option<move_preview::MovePreview>,
    round_now: Option<round_now::RoundNow>,
    reach: Option<reach::Reach>,
    chip: Option<drag_chip::DragChip>,
    edge_len: edge_len::EdgeLen,
    ambient: ambient::Ambient,
    issues: Vec<FeatureIssue>,
    reported: issues::Reported,
    lost: Vec<repick::Lost>,
    undo: UndoStack,
    message: Option<String>,
    /// What the last undo, redo or panel edit said, kept past the rebuild it starts.
    said: Option<String>,
    /// The refused blend whose size that fits the engine still looks for.
    blend_fit: Option<blend::FitAsked>,
    /// `said` tells what the running tool waits for, so it holds until the tool changes or ends.
    hinted: bool,
    rebuild_ms: Option<f64>,
    /// What the log says of the newest full rebuilds, oldest first.
    rebuilds: std::collections::VecDeque<String>,
    build_seen: build_wait::BuildSeen,
    /// The revision Compute All builds again, which takes no new revision, until its result or its stop is in.
    computing: Option<u64>,
    /// The revision History's Cancel asked the engine to stop.
    stop_asked: Option<u64>,
    /// The selected scene light, and the drag that moves it.
    light: Option<String>,
    light_drag: Option<light_gizmo::LightDrag>,
    prop: prop_gizmo::PropPick,
    hole: hole_spots::HoleSpots,
    key_aim: Option<key_aim::KeyAim>,
    point_pick: Option<point_pick::PointPick>,
    /// Where a click would put the next point of a 3D Curve.
    curve_live: Option<(crate::tools::Spot, gizmo::parts::PointKind)>,
    mechanism: Option<mechanism_pick::MechanismPick>,
    freeform: Option<freeform_edit::FreeformEdit>,
    freeform_landing: Option<freeform_edit::Landing>,
    /// The latest mesh's bodies, hidden ones included.
    built: Vec<Arc<scene::Body>>,
    /// The bodies as they stood before the running tool's feature, which its picks name.
    before_model: Option<Vec<Arc<scene::Body>>>,
    unproved: Option<refusal::Unproved>,
    faces: face_follow::FaceFollow,
    valued: Option<refusal::Valued>,
    stream: Option<stream::Stream>,
    highlight: Option<(String, u32)>,
    sketch: Option<crate::sketch::Editor>,
    sketch_ui: sketching::Ui,
    sketch_project: sketch_project::ProjectUi,
    sketch_text: sketch_text::TextUi,
    /// Whether the armed sketch tool's chrome is the one up, so only that is taken down.
    sketch_chrome: bool,
    profiles: profiles::Profiles,
    datums: datums::Datums,
    ref_images_state: refimages::RefImages,
    /// The blob store the material pictures were last looked for in.
    pictures_from: Option<std::path::PathBuf>,
    env_state: environment::EnvState,
    stress: stress_overlay::StressView,
    picking: select::Picking,
    focus: tool_focus::Cache,
    dwell: dwell::Dwell,
    dwell_timer: Option<Task<()>>,
    tool: Option<ToolRun>,
    gizmo: gizmo::Gizmo,
    inspect: inspecting::Inspecting,
    quick: quick_measure::Quick,
    blend: Option<blend::Blend>,
    /// The cursor is over the edge drag's handle, which lights it.
    blend_hot: bool,
    blend_ask: Option<blend::Ask>,
    /// The Fillet / Chamfer tool's own size handle.
    blend_handle: blend_handle::Handle,
    revolve: gizmo_revolve::Handles,
    joint: gizmo_joint::Handles,
    drive: Option<mechanism_drive::Drive>,
    radial: radial_drag::Radial,
    carry: placing::Carry,
    import_colors: import_colors::ImportColors,
    /// Cloned by each task that brings a file or a shape into this document.
    arriving: std::rc::Rc<()>,
    carry_on: Option<carry_on::CarryOn>,
    right: context::RightPress,
    /// Where a finger went down that drags in the view now.
    touched: Option<Point<Pixels>>,
    _wake: Option<Task<()>>,
    _demo: Option<Task<()>>,
    _refused: Option<Task<()>>,
    _said: Option<Task<()>>,
}

impl Viewport {
    /// The colour behind the model, as sRGB bytes, usually the theme's viewport background.
    pub fn set_background(&mut self, rgb: [u8; 3], cx: &mut Context<Self>) {
        if self.win.background != rgb {
            self.win.background = rgb;
            cx.notify();
        }
    }

    /// Whether the environment shows behind the model instead of that colour.
    pub fn set_env_behind(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.win.display.trace.behind != on {
            self.win.display.trace.behind = on;
            cx.notify();
        }
    }

    /// The panels floating over the view, in window space, to blur what is behind them.
    /// Returns whether they changed.
    pub fn set_frosted(&mut self, frosted: Vec<Frost>, cx: &mut Context<Self>) -> bool {
        if self.win.frosted == frosted {
            return false;
        }
        self.win.frosted = frosted;
        cx.notify();
        true
    }

    pub fn new() -> Self {
        camera::apply_stored_fov();
        Self::showing(ViewWindow::new(Self::load_display()))
    }

    fn showing(win: ViewWindow) -> Self {
        Self {
            win,
            hover_fade: Default::default(),
            select_fade: Default::default(),
            scene: Scene::default(),
            radius: 1.0,
            fitted: false,
            flat_pending: false,
            pre_sketch: None,
            dropped: None,
            sketch_navigated: false,
            unsettled: false,
            nav: None,
            session: None,
            cube_pick: None,
            hover: None,
            repick: false,
            material_aim: None,
            material_told: None,
            push: None,
            free_picks: Default::default(),
            move_preview: None,
            round_now: None,
            reach: None,
            next_pull: None,
            chip: None,
            edge_len: Default::default(),
            ambient: Default::default(),
            issues: Vec::new(),
            reported: Default::default(),
            lost: Vec::new(),
            undo: UndoStack::default(),
            message: None,
            said: None,
            blend_fit: None,
            hinted: false,
            rebuild_ms: None,
            rebuilds: Default::default(),
            build_seen: Default::default(),
            computing: None,
            stop_asked: None,
            light: None,
            light_drag: None,
            prop: Default::default(),
            hole: Default::default(),
            key_aim: None,
            point_pick: None,
            curve_live: None,
            mechanism: None,
            freeform: None,
            freeform_landing: None,
            built: Vec::new(),
            before_model: None,
            unproved: None,
            faces: Default::default(),
            valued: None,
            stream: None,
            highlight: None,
            sketch: None,
            sketch_ui: Default::default(),
            sketch_project: Default::default(),
            sketch_text: Default::default(),
            sketch_chrome: false,
            profiles: Default::default(),
            datums: Default::default(),
            ref_images_state: Default::default(),
            pictures_from: None,
            env_state: Default::default(),
            stress: Default::default(),
            picking: Default::default(),
            focus: Default::default(),
            dwell: Default::default(),
            dwell_timer: None,
            tool: None,
            gizmo: Default::default(),
            inspect: Default::default(),
            quick: Default::default(),
            blend: None,
            blend_hot: false,
            blend_ask: None,
            blend_handle: Default::default(),
            revolve: Default::default(),
            joint: Default::default(),
            drive: None,
            radial: Default::default(),
            carry: Default::default(),
            import_colors: Default::default(),
            arriving: Default::default(),
            carry_on: None,
            right: Default::default(),
            touched: None,
            _wake: None,
            _demo: None,
            _refused: None,
            _said: None,
        }
    }

    /// Shows the file at `path`, or says why it cannot and keeps what was shown.
    pub fn open(&mut self, path: &Path, cx: &mut Context<Self>) -> Result<(), String> {
        self.load(|wake| engine::open(path, wake), cx)
    }

    /// Shows a document that is in no file, such as a new one.
    pub fn open_doc(&mut self, doc: Doc, cx: &mut Context<Self>) -> Result<(), String> {
        self.load(|wake| engine::start(doc, wake).map(Opened::Doc), cx)?;
        // As FundaCAD 1's New: no file to come back to, so the view starts at home.
        self.win.camera = Camera::default();
        Ok(())
    }

    /// Shows the document of a session that was started beside the open one.
    pub fn open_waiting(&mut self, waiting: engine::Waiting, cx: &mut Context<Self>) {
        self.show_opened(Opened::Doc(waiting.session), waiting.woken, cx);
        self.win.camera = Camera::default();
    }

    fn load(
        &mut self,
        open: impl FnOnce(Box<dyn Fn() + Send + Sync>) -> Result<Opened, String>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let (tx, rx) = async_channel::bounded::<()>(1);
        let opened = open(Box::new(move || {
            let _ = tx.try_send(());
        }));
        let opened = match opened {
            Ok(opened) => opened,
            Err(e) => {
                log::error!("{e}");
                self.refuse(e.clone(), cx);
                return Err(e);
            }
        };
        self.show_opened(opened, rx, cx);
        Ok(())
    }

    fn show_opened(&mut self, opened: Opened, rx: async_channel::Receiver<()>, cx: &mut Context<Self>) {
        self.win.changes += 1;
        self.win.opened += 1;
        self.forget_document(cx);
        self.inspect = inspecting::Inspecting::opened(match &opened {
            Opened::Doc(session) => Some(&session.doc),
            Opened::Stl(_) => None,
        });
        self.show(&[]);
        match opened {
            Opened::Stl(body) => {
                self.show(&[Arc::new(body)]);
            }
            Opened::Doc(session) => {
                self.session = Some(session);
                self.message = Some("building".into());
                self._wake = Some(cx.spawn(async move |this, cx| {
                    while rx.recv().await.is_ok() {
                        if this.update(cx, |v, cx| v.drain(cx)).is_err() {
                            break;
                        }
                    }
                }));
                if let Some(travel) = demo::travel() {
                    self._demo = Some(cx.spawn(async move |this, cx| demo::run(this, cx, travel).await));
                } else if let Some(mode) = demo::measure_mode() {
                    self._demo = Some(cx.spawn(async move |this, cx| demo::measure(this, cx, mode).await));
                }
            }
        }
        cx.notify();
    }

    /// Stops listening to the engine's builds. Its thread waking a task fails gpui's test scheduler, so call it in
    /// the update that opened the document.
    #[cfg(test)]
    pub fn ignore_builds(&mut self) {
        self._wake = None;
    }

    /// Ends all that belongs to the document shown, which lets go of its engine, bodies and tasks.
    fn forget_document(&mut self, cx: &mut Context<Self>) {
        let w = &mut self.win;
        if let Some(heading) = w.motion.heading().cloned() {
            w.camera = heading;
        }
        if let Some((yaw, pitch)) = self.pre_sketch.filter(|_| self.sketch.is_some() && !self.sketch_navigated) {
            (w.camera.yaw, w.camera.pitch) = (yaw, pitch);
        }
        let smooth = w.motion.smooth;
        w.motion = Default::default();
        w.motion.smooth = smooth;
        w.trace.forget();
        // FundaCAD 1's documentSwap.ts: the workspace belongs to the sitting with a document, the next starts in Model.
        w.display.enter(studio::Workspace::Model);
        display::publish(w.display.projection);
        camera::apply_stored_fov();
        w.display.trace.pano = None;
        w.display.studio.placed = None;
        display::set_sketch_flat(false);
        display::set_orbiting(false);
        thickness::forget();
        let win = std::mem::replace(&mut self.win, ViewWindow::new(Display::default()));
        // Before the session goes: its engine thread wakes whatever still listens as it ends.
        self._wake = None;
        // The renderer and the tracer compare these to tell a change, so they never go back.
        let (scene, picks) = (self.scene.revision, self.picking.revision);
        *self = Self::showing(win);
        self.scene.revision = scene;
        self.picking.revision = picks + 1;
        self.build_seen.opened = self.win.opened;
        crate::commands::set_mode(cx, crate::commands::Mode::Model);
        crate::shell::forget_document(cx);
    }

    /// `f` on the view while it still shows the document `opened` counted, None once another is open.
    pub(super) fn while_open<R>(
        this: &gpui::WeakEntity<Self>,
        opened: u64,
        cx: &mut gpui::AsyncApp,
        f: impl FnOnce(&mut Self, &mut Context<Self>) -> R,
    ) -> Option<R> {
        this.update(cx, |v, cx| (v.win.opened == opened).then(|| f(v, cx))).ok().flatten()
    }

    /// The folder the open document's imported geometry is published to, which a save embeds from.
    pub fn blob_dir(&self) -> Option<&Path> {
        self.session.as_ref().map(|s| s.blob_dir.as_path())
    }

    /// What reading the open document's file found beside it, None for one started in the app.
    pub fn read_beside(&self) -> Option<&engine::Read> {
        self.session.as_ref().filter(|_| self.replacement().is_none()).map(|s| &s.read)
    }

    pub fn changes(&self) -> u64 {
        self.win.changes
    }

    pub fn opened(&self) -> u64 {
        self.win.opened
    }

    pub fn rebuilds(&self) -> impl Iterator<Item = &str> {
        self.rebuilds.iter().map(String::as_str)
    }

    /// Bodies and triangles in the view.
    pub fn scene_size(&self) -> (usize, usize) {
        (self.scene.bodies.len(), self.drawn_triangles())
    }

    /// The graphics API and the card it draws with.
    pub fn backend(&self) -> Option<&str> {
        self.win.backend.as_deref()
    }

    /// The open document as the app sees it, edits included before the engine has built them.
    pub fn doc(&self) -> Option<&Doc> {
        self.session.as_ref().map(|s| &s.doc)
    }

    /// Replacing the document would interrupt an edit.
    pub fn busy(&self) -> bool {
        self.tool.is_some()
            || self.sketching()
            || self.ref_images_state.dragging()
            || self.light_drag.is_some()
            || self.carry.active()
    }

    /// Held by a task for as long as it reads a file or makes a shape that it then adds to this document.
    pub fn arriving(&self) -> std::rc::Rc<()> {
        self.arriving.clone()
    }

    /// A file is still being read into this document, so no other may take its place as an edit.
    pub fn awaits_file(&self) -> bool {
        std::rc::Rc::strong_count(&self.arriving) > 1
    }

    pub fn forget_stage(&mut self) {
        self.build_seen.stage = None;
    }

    pub fn build_seen(&self) -> &build_wait::BuildSeen {
        &self.build_seen
    }

    /// The names the busy line gives the features by the engine's index, which skips the steps it does not build.
    pub fn step_names(&self) -> Vec<String> {
        let built = self.doc().map(fundacad_client::built);
        let features = built.as_ref().and_then(|d| d.get("features")).and_then(|f| f.as_array());
        let name = |f: &serde_json::Value| {
            let field = |k: &str| f.get(k).and_then(|v| v.as_str()).filter(|v| !v.is_empty());
            field("name").or_else(|| field("type")).unwrap_or_default().to_owned()
        };
        features.map(|list| list.iter().map(name).collect()).unwrap_or_default()
    }

    /// The engine link of the open document, with `path` its file, for requests that run beside the view.
    pub fn session_link(&self, path: Option<&std::path::Path>) -> Option<engine::Link> {
        self.session.as_ref().map(|s| s.link(path))
    }

    /// What the latest rebuild said of each feature it could not build whole, empty when all built.
    #[allow(dead_code, reason = "fc2/shell reads it for History")]
    pub fn feature_issues(&self) -> &[FeatureIssue] {
        &self.issues
    }

    /// Edits the open document, for panels beside the view. The revision it made, None when nothing changed.
    pub fn edit(
        &mut self,
        f: impl Fn(&mut Doc) -> Result<(), String> + Send + Sync + 'static,
        cx: &mut Context<Self>,
    ) -> Result<Option<u64>, String> {
        self.edit_step(None, None, f, cx)
    }

    /// Rewrites the document into another form of itself, which is no edit of the user: no undo step, no change and
    /// no rebuild of its own. False when a tool or a sketch is open, which may put the document back.
    pub fn rewrite_unseen(&mut self, f: impl Fn(&mut Doc) + Send + Sync + 'static) -> bool {
        if self.busy() || self.freeform.is_some() {
            return false;
        }
        let Some(session) = self.session.as_mut() else { return false };
        let put = move |d: &mut Doc| {
            f(d);
            Ok(())
        };
        match session.edit_as(put, true) {
            Ok(_) => true,
            Err(e) => {
                log::warn!("the document was not rewritten: {e}");
                false
            }
        }
    }

    /// An edit that no undo takes back, as a saved version. It counts as a change to save.
    pub fn edit_unstepped(
        &mut self,
        f: impl Fn(&mut Doc) -> Result<(), String> + Send + Sync + 'static,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let session = self.session.as_mut().ok_or_else(|| i18n::t("files.openDocumentFirst"))?;
        session.edit(f)?;
        self.win.changes += 1;
        cx.notify();
        Ok(())
    }

    /// `edit` as an undo step that folds into the last one of the same `key`, worded `label` when a diff would not.
    pub fn edit_step(
        &mut self,
        key: Option<String>,
        label: Option<String>,
        f: impl Fn(&mut Doc) -> Result<(), String> + Send + Sync + 'static,
        cx: &mut Context<Self>,
    ) -> Result<Option<u64>, String> {
        self.edit_by(By::Window, key, label, f, cx)
    }

    pub fn replacement(&self) -> Option<&str> {
        self.undo.replacement.as_deref()
    }

    /// A live open changes the document without starting another engine session.
    pub fn document_identity(&self) -> (u64, Option<String>) {
        (self.opened(), self.undo.replacement.clone())
    }

    /// Another document in the place of the open one, as one undo step.
    pub fn replace_doc(
        &mut self,
        proposal: &str,
        label: String,
        f: impl Fn(&mut Doc) -> Result<(), String> + Send + Sync + 'static,
        cx: &mut Context<Self>,
    ) -> Result<Option<u64>, String> {
        let edited = self.edit_by(By::Replacing, Some(REPLACED.into()), Some(label), f, cx)?;
        if edited.is_some() {
            self.undo.swap_replacement(false);
            self.undo.replacement = Some(proposal.into());
        }
        Ok(edited)
    }

    /// `edit` of what the running tool writes beside its own step, which goes with the tool when it is cancelled.
    pub(super) fn edit_in_tool(
        &mut self,
        f: impl Fn(&mut Doc) -> Result<(), String> + Send + Sync + 'static,
        cx: &mut Context<Self>,
    ) -> Result<Option<u64>, String> {
        self.edit_by(By::Tool, None, None, f, cx)
    }

    fn edit_by(
        &mut self,
        by: By,
        key: Option<String>,
        label: Option<String>,
        f: impl Fn(&mut Doc) -> Result<(), String> + Send + Sync + 'static,
        cx: &mut Context<Self>,
    ) -> Result<Option<u64>, String> {
        self.said = None;
        if self.push.as_ref().is_some_and(|p| !p.released) {
            return Err(i18n::t("viewport.pushing"));
        }
        self.blend_settle();
        if self.blend.is_some() {
            return Err(i18n::t("viewport.edgeDragged"));
        }
        let failed = self.failed_beside();
        let session = self.session.as_mut().ok_or_else(|| i18n::t("files.openDocumentFirst"))?;
        let before = session.doc.clone();
        let moved = self.tool.as_ref().and_then(|t| t.moved.clone());
        let aside = self.tool.as_ref().filter(|_| by != By::Tool).and_then(|t| t.beside(&before, &f));
        let now = aside.as_ref().map(|a| a.now.clone());
        let put = move |d: &mut Doc| {
            match &now {
                Some(now) => d.clone_from(now),
                None => f(d)?,
            }
            if let Some(m) = &moved {
                m.apply(d);
            }
            Ok(())
        };
        let edited = match by {
            By::Replacing => session.replace(put),
            _ => session.edit(put),
        }?;
        if edited.is_some() {
            self.win.changes += 1;
            // A running tool's own edits are one step, recorded when it finishes.
            match (self.tool.as_mut(), aside) {
                (None, _) => self.undo.record(before, key, label),
                (Some(t), Some(aside)) => {
                    self.undo.record(t.take_beside(aside), key, label);
                    self.edited_beside(failed);
                }
                (Some(_), None) => {}
            }
            self.settle_tool(cx);
            self.gizmo_settle_copy(cx);
            self.blend_handle_settle(cx);
            self.follow_edited_faces();
            self.freeform_edited();
        }
        self.hover = None;
        self.show_built();
        cx.notify();
        Ok(edited)
    }

    /// Ends the merge window, so the next edit under the same key is a step of its own.
    pub fn close_step(&mut self) {
        self.undo.close();
    }

    /// Drops the step still open when its key starts with `prefix` and puts the document back to before it, for Esc
    /// during a panel's drag. True when something went back.
    pub fn revert_step(&mut self, prefix: &str, cx: &mut Context<Self>) -> bool {
        let Some(key) = self.undo.open_key().filter(|k| k.starts_with(prefix)).map(str::to_string) else {
            return false;
        };
        let Some(before) = self.undo.take_open(&key) else { return false };
        let failed = self.failed_beside();
        let Some(session) = self.session.as_mut() else { return false };
        let back = match self.tool.as_mut() {
            Some(t) => {
                let mut now = session.doc.clone();
                t.drop_beside(&mut now, before);
                now
            }
            None => before,
        };
        if let Err(why) = session.edit(move |d| {
            crate::home::versions::put_back(d, &back);
            Ok(())
        }) {
            log::info!("the canceled drag did not go back: {why}");
        }
        self.edited_beside(failed);
        self.win.changes += 1;
        self.show_built();
        cx.notify();
        true
    }

    /// Puts a line in the status until the next change or a few seconds pass, for what a panel refused or warned of.
    pub fn say(&mut self, line: String, cx: &mut Context<Self>) {
        self.said = Some(line);
        self.fade_said(cx);
    }

    /// Puts what the running tool waits for in the status until the tool takes something or ends.
    fn hint(&mut self, line: String, cx: &mut Context<Self>) {
        self.said = Some(line);
        self.hinted = true;
        self._said = None;
        cx.notify();
    }

    fn drop_hint(&mut self) {
        if std::mem::take(&mut self.hinted) {
            self.said = None;
        }
    }

    /// Why an edit was not taken, in the status for a few seconds.
    fn refuse(&mut self, why: String, cx: &mut Context<Self>) {
        self.message = Some(why.clone());
        self._refused = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(STATUS_HOLD).await;
            let _ = this.update(cx, |v, cx| {
                v.message.take_if(|m| *m == why);
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Clears what `said` holds now after a few seconds, unless it changed since.
    fn fade_said(&mut self, cx: &mut Context<Self>) {
        self.hinted = false;
        let line = self.said.clone();
        self._said = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(STATUS_HOLD).await;
            let _ = this.update(cx, |v, cx| {
                if v.said == line {
                    v.said = None;
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    #[allow(dead_code, reason = "fc2/shell grays its undo button with it")]
    pub fn can_undo(&self) -> bool {
        // Stays on in a sketch so the command reaches the line saying there is nothing left.
        self.sketch.is_some() || self.undo.can_undo() || self.mechanism_picking() || self.dropped.is_some()
    }

    #[allow(dead_code, reason = "fc2/shell grays its redo button with it")]
    pub fn can_redo(&self) -> bool {
        self.sketch.is_some() || self.undo.can_redo()
    }

    /// "Undo Fillet 2" for the undo or redo button's tooltip.
    pub fn step_text(&self, undo: bool) -> String {
        let label = self.session.as_ref().and_then(|s| self.undo.label(undo, &s.doc));
        crate::timeline::labels::menu_text(undo, label.as_deref())
    }

    /// Steps the document back one change, a run of drags of one face counting as one.
    pub fn undo(&mut self, cx: &mut Context<Self>) {
        self.step(true, cx);
    }

    pub fn redo(&mut self, cx: &mut Context<Self>) {
        self.step(false, cx);
    }

    fn step(&mut self, undo: bool, cx: &mut Context<Self>) {
        let sketch_held = self.sketch.as_ref().is_some_and(crate::sketch::Editor::held);
        if sketch_held || self.push.as_ref().is_some_and(|p| !p.released) || self.blend_held() || self.next_pull_held()
        {
            return;
        }
        self.next_pull = None;
        self.blend_before_step(cx);
        if self.mechanism_picking() {
            if undo {
                self.mechanism_cancel(cx);
            }
            return;
        }
        if self.freeform_held(cx) {
            return;
        }
        // Undo during a tool cancels it, redo has nothing to bring back yet.
        if self.tool.is_some() {
            if undo {
                self.move_forget_entered();
                self.finish(false, cx);
            }
            return;
        }
        if undo && self.undo_drop(cx) {
            return;
        }
        let at_start = if undo { !self.undo.can_undo() } else { !self.undo.can_redo() };
        if self.sketch.is_some() && at_start {
            let key = if undo { "sketch.mode.nothingToUndo" } else { "sketch.mode.nothingToRedo" };
            self.say(i18n::t(key), cx);
            return;
        }
        if at_start || self.session.is_none() {
            return;
        }
        if let Some(turn) = self.undo.swap_turn(undo, self.win.display.trace.turn) {
            self.show_room_turn(turn, cx);
        }
        let Some(session) = self.session.as_mut() else { return };
        let label = self.undo.label(undo, &session.doc);
        let taken = if undo { self.undo.undo(session.doc.clone()) } else { self.undo.redo(session.doc.clone()) };
        let Some(doc) = taken else { return };
        let stepped = self.undo.stepped_key(undo).map(str::to_owned);
        self.said = label.map(|l| crate::timeline::labels::stepped(undo, &l));
        let put = move |d: &mut Doc| {
            d.clone_from(&doc);
            Ok(())
        };
        let edited = match stepped.as_deref() {
            Some(REPLACED) => session.replace(put).inspect(|_| self.undo.swap_replacement(undo)),
            _ => session.edit(put),
        };
        if let Err(e) = edited {
            self.message = Some(e);
        }
        self.unproved_stepped(undo, stepped.as_deref());
        self.fade_said(cx);
        self.win.changes += 1;
        self.follow_edited_faces();
        self.point_pick_stepped();
        self.push = None;
        self.next_pull = None;
        self.reach = None;
        self.hover = None;
        self.light = None;
        self.prop = Default::default();
        self.show_built();
        cx.notify();
    }

    /// One line for the status bar.
    /// The last rebuild's round trip, None before the first one.
    pub fn rebuild_ms(&self) -> Option<f64> {
        self.rebuild_ms
    }

    /// What the render readout's tooltip adds: the triangle count and the GPU.
    pub fn render_info(&self) -> String {
        let mut parts = vec![tr!("viewport.status.triangles", n = self.drawn_triangles())];
        parts.extend(self.win.backend.clone());
        parts.extend(self.realtime_preparing().then(|| i18n::t("viewport.status.preparingRealtime.why")));
        parts.join(
            "
",
        )
    }

    /// A text field in the view owns the keys.
    fn typing(&self) -> bool {
        self.sketch_typing() || self.blend_typing() || self.text_form_open()
    }

    /// FundaCAD 1's prompt banner: what the armed tool or the face under the pointer wants next, then the news.
    pub fn prompt(&self) -> Option<String> {
        let parts: Vec<_> = self.asks().into_iter().chain(self.news()).collect();
        (!parts.is_empty()).then(|| parts.join(" · "))
    }

    /// What was refused, done or missed just now.
    pub fn news(&self) -> Option<String> {
        let parts: Vec<_> = self.message.iter().chain(&self.said).cloned().collect();
        (!parts.is_empty()).then(|| parts.join(" · "))
    }

    /// The news is a tool's own line, with the keys it takes.
    pub fn news_is_hint(&self) -> bool {
        self.hinted && self.message.is_none()
    }

    /// `prompt` without the news.
    pub fn asks(&self) -> Option<String> {
        if let Some(section) = self.section_prompt() {
            return Some(section);
        }
        if self.draft_aiming() {
            return Some(i18n::t("tool.place.flatFace"));
        }
        let mut parts = Vec::new();
        match (&self.push, &self.hover) {
            (Some(p), _) => parts.push(push_drag::readout(p, self.doc())),
            (None, Some((_, Ok(g)))) if g.ask().is_some() => parts.push(push_drag::asking(g)),
            (None, Some((_, Ok(g)))) if g.adds() && self.tool.is_none() => {
                parts.push(i18n::t("viewport.status.pressPull"))
            }
            (None, Some((_, Ok(g)))) => {
                let u = crate::prefs::units::current();
                parts.push(tr!("viewport.status.push", grip = g.label(), size = u.length(g.start), unit = u.id()))
            }
            (None, Some((_, Err(why)))) if !why.is_empty() => parts.push(why.clone()),
            (None, Some((_, Err(_)))) => {}
            (None, None) => {}
        }
        parts.extend(self.len_status());
        parts.extend(self.area_status());
        parts.extend(self.blend_status());
        if let Some(s) = self.sketch_status() {
            parts.insert(0, s);
        }
        parts.extend(self.ref_status());
        parts.extend(self.cube_pick_status());
        parts.extend(self.key_aim_prompt());
        parts.extend(self.point_pick_prompt());
        parts.extend(self.mechanism_prompt());
        parts.extend(self.freeform_prompt());
        (!parts.is_empty()).then(|| parts.join(" · "))
    }

    /// FundaCAD 1's selection readout, hidden while a tool owns the selection.
    pub fn selection_readout(&self) -> Option<String> {
        self.picking
            .selection
            .describe()
            .filter(|_| self.tool.is_none())
            .map(|s| tr!("viewport.status.selected", what = s))
    }

    fn show(&mut self, bodies: &[Arc<scene::Body>]) {
        self.scene.divides = self.doc().map(face_runs::divides).unwrap_or_default();
        self.scene.set(bodies);
        self.scene.warm_trees();
        self.win.scene_revision += 1;
        self.fit_planes();
        self.win.motion.new_content();
        if let Some((_, radius)) = self.scene.bounds() {
            self.radius = radius.max(1e-3);
            if !self.fitted {
                // Note: writing the camera mid flight drops the flight, which left the view square on to the plane
                // when Finish & Extrude's first body landed while the sketch was turning back.
                match self.win.motion.heading().cloned() {
                    Some(heading) => {
                        let to = self.framed(heading);
                        self.win.motion.fly(&mut self.win.camera, to, false);
                    }
                    None => self.win.camera = self.framed(self.win.camera.clone()),
                }
                self.fitted = true;
            }
        }
        self.picking.rescan(&self.scene);
        self.area_rescan();
        self.blend_ghosts_rescan();
    }

    fn drain(&mut self, cx: &mut Context<Self>) {
        let began = std::time::Instant::now();
        self.drain_events(cx);
        if began.elapsed().as_millis() >= SLOW_MS {
            log::info!("slow drain {:.0} ms", began.elapsed().as_secs_f64() * 1000.0);
        }
    }

    fn drain_events(&mut self, cx: &mut Context<Self>) {
        let Some(session) = &self.session else { return };
        let events: Vec<Event> = session.events.try_iter().collect();
        let mut latest: Option<Arc<EngineMesh>> = None;
        let mut ids_moved = false;
        for event in events {
            match event {
                Event::Mesh(mesh) => {
                    ids_moved |= mesh.result.contains_key("bodyIds");
                    self.build_seen.built = self.build_seen.built.max(Some(mesh.revision));
                    self.build_settled(mesh.revision, mesh.computed_all);
                    self.lost = repick::lost(&mesh.result);
                    let quiet = self.depth_pending(mesh.revision);
                    if let Some(why) = quiet.as_ref().and_then(|id| issues::error_of(&mesh.result, id)) {
                        self.depth_hush(mesh.revision, why);
                    }
                    self.issues_built(&mesh.result, quiet, cx);
                    latest = Some(mesh);
                }
                Event::Failed { message, feature_id, revision } => {
                    self.build_seen.failed = Some((revision, message.clone()));
                    self.build_settled(revision, true);
                    self.stream_drop(Some(revision));
                    self.move_preview = self.move_preview.take().and_then(|p| p.failed(revision));
                    self.reach = self.reach.take().and_then(|mut r| r.failed(revision).then_some(r));
                    self.carry.landing = None;
                    self.freeform_built(revision);
                    self.blend_reply(revision, None, cx);
                    self.len_failed(revision, &refusal::plain(&message), cx);
                    if feature_id.is_none() || feature_id != self.depth_pending(revision) {
                        log::warn!("{message}");
                        if let Some(id) = &feature_id {
                            self.issue_failed(id, &message);
                        }
                        self.show_failure(&message);
                    } else {
                        self.depth_hush(revision, message.clone());
                    }
                    self.push_refused(revision, refusal::plain(&message), cx);
                }
                Event::WorkerRestarted { cause, .. } => {
                    self.stop_asked = None;
                    self.refuse(tr!("viewport.engineRestarted", cause = refusal::stop_cause(&cause)), cx)
                }
                Event::WorkerStartFailed(e) => {
                    (self.stop_asked, self.computing) = (None, None);
                    self.message = Some(tr!("viewport.engineFailed", error = e.to_string()))
                }
                Event::Progress { revision, phase, feature, meshed, mesh_total } => {
                    let report = build_wait::BuildReport { phase, feature, meshed, mesh_total };
                    self.build_seen.report = Some((revision, report));
                }
                Event::Stage { label, pct } => self.build_seen.stage = Some((label, pct)),
                Event::Fit { revision, refusal } => self.blend_fitted(revision, &refusal, cx),
                Event::Partial { revision, bodies, .. } => self.stream_partial(revision, bodies, cx),
                Event::Stopped { revision } => {
                    log::info!("rebuild r{revision} stopped");
                    self.build_seen.stopped = self.build_seen.stopped.max(revision);
                    self.build_stopped(revision, cx);
                    self.reach_stopped(revision);
                    self.len_stopped(revision);
                    self.pull_stopped(revision, cx);
                    self.stream_drop(Some(revision));
                }
            }
        }
        if let Some(session) = self.session.as_mut().filter(|_| ids_moved) {
            session.learn_ids();
        }
        if let Some(mesh) = latest.filter(|m| !self.stream_hold(m, cx)) {
            self.apply_mesh(mesh, cx);
        }
        self.settle_beside();
        self.prove_commit(cx);
        self.next_pull_go(cx);
        self.len_tick(cx);
        self.round_sync();
        cx.notify();
    }

    fn apply_mesh(&mut self, mesh: Arc<EngineMesh>, cx: &mut Context<Self>) {
        log::info!("mesh {mesh}");
        for i in &self.issues {
            log::warn!("{}: {}", i.feature_id, i.message);
        }
        self.rebuilds.push_back(mesh.to_string());
        self.rebuilds.drain(..self.rebuilds.len().saturating_sub(KEPT_REBUILDS));
        self.rebuild_ms = Some(mesh.timing.total.as_secs_f64() * 1000.0);
        let drafted = |m: &EngineMesh| m.result.contains_key("draft");
        // The full mesh of a draft comes unasked, so it keeps what was said, measured and checked since.
        let refined =
            self.datums.mesh.as_ref().is_some_and(|m| m.revision == mesh.revision && drafted(m) && !drafted(&mesh));
        let failed_since = self.build_seen.failed.as_ref().is_some_and(|(r, _)| *r > mesh.revision);
        if !refined && !failed_since {
            self.message = None;
        }
        self.hover = None;
        self.follow_edited_faces();
        let before = std::mem::replace(&mut self.built, mesh.bodies.clone());
        self.faces.builds += 1;
        let failed = mesh.bodies.is_empty() || self.issues.iter().any(|i| !i.warning && !i.note);
        let parted = self.parted(&mesh.result, failed);
        let lost = self.follow_faces(&before, parted, failed);
        // A rolled back timeline hides later faces on purpose, so it says nothing.
        if lost > 0 && !self.doc().is_some_and(|d| d.contains_key("rollback")) {
            crate::overlay::toast(cx, crate::overlay::Toast::warning(tr!("rebuild.faceMaterialsLost", n = lost)));
        }
        self.adopt_import_colors();
        self.carry.landing = None;
        self.freeform_built(mesh.revision);
        self.datums.mesh = Some(mesh.clone());
        if !refined {
            self.inspect.rebuilt();
        }
        let shown = std::time::Instant::now();
        self.show_built();
        if build_log::on() {
            build_log::hold(&mesh, &before, shown.elapsed(), self.scene.revision);
        }
        if shown.elapsed().as_millis() >= 100 {
            log::info!("scene built in {:.0} ms", shown.elapsed().as_secs_f64() * 1000.0);
        }
        self.push_built(mesh.revision);
        self.retarget(mesh.revision, cx);
        self.reach_shown(mesh.revision);
        self.move_preview = self.move_preview.take().and_then(|p| p.shown(mesh.revision));
        self.blend_reply(mesh.revision, Some(&mesh.result), cx);
        self.round_sync();
        self.apply_projection_updates(&mesh.result, cx);
        self.profiles_built(cx);
        self.joint_built(&mesh, cx);
        self.mechanism_built(cx);
        self.stops_look(cx);
        self.len_built(mesh.revision, cx);
        self.repick = true;
        cx.notify();
    }

    /// Picks again where the pointer rests once a new mesh shows, so the hover stays lit through a rebuild.
    fn hover_again(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if self.win.pointer.is_none() || !self.win.bounds.contains(&at) || self.win.motion.locked() {
            return;
        }
        let busy = self.nav.is_some() || self.push.is_some() || self.picking.pressed.is_some();
        if busy || self.picking.area.is_some() || self.blend_held() {
            return;
        }
        if self.freeform.is_some() {
            return;
        }
        if self.section_aiming() {
            return self.section_aim_hover(at, cx);
        }
        self.hover_all(at, self.picking.mirror_keep, cx);
    }

    /// The pointer left the view with nothing held, so what it lit goes out and a list row can light its own.
    fn drop_hover(&mut self, cx: &mut Context<Self>) {
        let held = self.picking.pressed.is_some() || self.picking.area.is_some() || self.blend_held();
        if held || self.nav.is_some() || self.push.as_ref().is_some_and(|p| !p.released) {
            return;
        }
        self.hover = None;
        self.picking.hover_edge = None;
        self.picking.drag_edge = None;
        self.picking.hover_plane = None;
        self.profiles.hover = None;
        self.stop_dwell();
        self.project_forget(cx);
        cx.notify();
    }

    fn hover_all(&mut self, at: Point<Pixels>, keep: bool, cx: &mut Context<Self>) {
        if self.stress_hover(at, cx) {
            return;
        }
        if !self.win.props.is_empty() {
            let (origin, dir) = self.ray_at(at);
            if self.prop_on_ray(origin, dir).is_some() {
                return self.drop_hover(cx);
            }
        }
        self.hover_at(at, cx);
        self.mirror_hover(at, keep, cx);
        self.note_dwell(self.hover.as_ref().map(|(h, _)| h.body), cx);
        self.hover_edge_at(at, cx);
        self.edge_drag_hover(cx);
        self.hover_area_at(at, cx);
        self.blend_hover_at(at, cx);
    }

    /// Finds the pushed cap in the mesh of `revision` and remasks it.
    fn retarget(&mut self, revision: u64, cx: &mut Context<Self>) {
        let Some(p) = &mut self.push else { return };
        p.shown = revision;
        if p.settled() {
            return self.push_settle(cx);
        }
        if p.grip.motion != plastic::Motion::Slide {
            return;
        }
        let expected = p.plane_at(p.value_at(revision));
        let tol = self.radius * 1e-4;
        let unbuilt = p.grip.adds() && p.value_at(revision) == 0.0;
        let found = self.scene.body_index(&p.body).and_then(|bi| {
            let body = &self.scene.bodies[bi];
            if unbuilt {
                // The press-pull is not in this mesh, so the face is found again under the point it was picked at.
                let hit = pick::pick(&self.scene, p.anchor + p.axis * tol * 10.0, -p.axis)
                    .filter(|h| h.body == bi && drag::flat(body, h.face, p.axis))?;
                let plane = drag::face_plane(body, hit.face, p.axis)?;
                return Some((bi, plane, drag::face_mask(body, hit.face, p.axis, plane, tol * 0.1)));
            }
            let (plane, mask) = drag::cap(body, p.mesh_owner(), p.axis, expected, p.grip.mirror, tol)?;
            Some((bi, plane, mask))
        });
        p.lost = found.is_none();
        if let Some((bi, plane, mask)) = found {
            p.mask_body = bi;
            p.mesh_plane = plane;
            p.mask = mask;
            p.stretch_cone(&self.scene.bodies[bi]);
        } else {
            log::info!("the cap of {} does not follow its value, the preview waits for the engine", p.grip.label());
        }
        self.win.mask_revision += 1;
    }

    fn overlay(&self, accent: u32) -> Overlay {
        let f = &self.hover_fade;
        let highlight = self.win.display.shows(OverlayKind::Highlight);
        let hover = [f.on.clone(), f.off.clone()]
            .map(|h| h.filter(|_| highlight).map(|((b, face, ok), a)| (b, face, ok, ease(a))));
        let (datums, datum_planes, datums_on_top) =
            if self.win.display.shows(OverlayKind::Origin) { self.datum_triangles() } else { Default::default() };
        let (grid, triad) = self.ground(accent);
        let stretch = match &self.push {
            Some(p) => (!p.lost).then(|| (p.mask_body, p.axis * (p.target_plane() - p.mesh_plane))),
            None => self.reach.as_ref().and_then(reach::Reach::stretch),
        };
        let (finishes, faces) = (self.body_finishes(), self.face_finishes());
        let props = self.win.props.clone();
        let mut reliefs = self.reliefs(&finishes, &faces);
        if let Some((b, _)) = stretch {
            reliefs.clear(b);
        }
        let mut look = look::Look::of(&self.win.display);
        // FundaCAD 1 lets nothing glow while a sketch is open, whose lines read worse over it.
        if let Some(s) = look.studio.as_mut().filter(|_| self.sketch.is_some()) {
            s.bloom = 0.0;
        }
        let on_prop = self.on_prop(&reliefs);
        if on_prop {
            // One placed by hand lies where it was put, also beside a shelf.
            if let Some(s) = look.studio.as_mut().filter(|s| s.placed.is_none()) {
                s.floor = false;
            }
        }
        // The document's lamps and what they and the camera leave out belong to the picture, not to modelling.
        let picture = self.win.display.workspace == studio::Workspace::Render;
        Overlay {
            props,
            reliefs,
            nears: self.nears(),
            hover,
            stretch,
            moved: self.moved_bodies(),
            apart: self.apart(),
            mask_revision: self.win.mask_revision,
            selection_revision: self.picking.revision.wrapping_mul(2) | u64::from(!highlight),
            selection_fade: ease(self.select_fade.t),
            clip: self.clip_plane(),
            ghost: self.inspect.section.map_or(0.0, |s| s.ghost_alpha()),
            caps_only: self.inspect.section.is_some_and(|s| s.caps_only),
            cut_outlines: self.inspect.section.is_some_and(|s| s.outlines),
            shade: self.shade_uniform(),
            draft_lows: self.draft_lows(),
            datums,
            datum_planes,
            datums_on_top,
            look,
            edges: self.win.display.shows(OverlayKind::Edges),
            edges_pickable: self.arm().is_some_and(|a| a.kind == crate::selection::PickKind::Edge),
            thin_edges: 0.0,
            aliased: false,
            // It would lie in the top of the prop and flicker.
            grid: grid.filter(|_| self.sketch.is_none() && !on_prop),
            sketch_grid: self.sketch_grid(),
            triad,
            sketches: Vec::new(),
            // As FC1, whose sketch view dims the model, so its depth no longer hides the other shown sketches.
            sketches_on_top: self.sketch.is_some(),
            ref_images: self.ref_quads(self.win.select.unwrap_or(accent)),
            stress: self.stress_draw(),
            accent,
            select: self.win.select,
            materials: finishes.iter().map(|f| material::gpu(f.as_ref())).collect(),
            face_materials: faces
                .iter()
                .map(|faces| faces.iter().map(|(face, f)| (*face, material::gpu(Some(f)))).collect())
                .collect(),
            body_numbers: self.drawn_ids().map(fundacad_tracer::body_number).collect(),
            graphs: finishes.iter().map(|f| f.as_ref().map(|f| f.graph.clone()).unwrap_or_default()).collect(),
            face_graphs: faces.iter().map(|faces| faces.iter().map(|(_, f)| f.graph.clone()).collect()).collect(),
            flags: self.drawn_ids().filter(|_| picture).map(|id| lights::flags_of(self.doc(), id)).collect(),
            lights: lights::lights(self.doc()).into_iter().filter(|l| picture && l.visible).collect(),
        }
    }

    /// Whether the view draws what a material's Displacement moves.
    fn shows_relief(&self) -> bool {
        let d = &self.win.display;
        d.view_mode == ViewMode::Pathtraced || look::Look::of(d).rich()
    }

    fn reliefs(&self, finishes: &[Option<material::Finish>], faces: &[Vec<(u32, material::Finish)>]) -> relief::Shown {
        if !self.shows_relief() {
            return Default::default();
        }
        self.win.reliefs.shown(&self.scene, finishes, faces)
    }

    fn nears(&self) -> near::Shown {
        if self.shows_relief() {
            self.win.nears.shown(&self.scene)
        } else {
            Default::default()
        }
    }

    /// True while a body is still being moved or what is near one worked out.
    fn relief_update(&mut self) -> bool {
        let on = self.shows_relief();
        let (finishes, faces) = if on { (self.body_finishes(), self.face_finishes()) } else { Default::default() };
        let looking = self.win.nears.step(&self.scene, on, &finishes, &faces);
        let nears = self.nears();
        self.win.reliefs.step(&self.scene, on, &finishes, &faces, &nears) | looking
    }

    /// Lowers the frame's look for the rendering mode; captures go through `overlay` alone and keep full quality.
    fn power_overlay(&self, overlay: &mut Overlay) -> power::Power {
        let power = power::of(crate::prefs::render_mode::current());
        let moving = self.win.motion.moving() || self.nav.is_some();
        let w = if moving { 1.0 } else { self.win.lowered.weight() };
        overlay.look = power.look_lowered(overlay.look, w);
        // A tool asking for edges keeps them wide enough to aim at.
        overlay.thin_edges = if overlay.edges_pickable { 0.0 } else { power.thin_weight(w) };
        overlay.aliased = !power.msaa;
        power
    }

    fn hover_key(&self) -> Option<(usize, u32, bool)> {
        let lit = match (self.material_aim, &self.push, &self.hover) {
            (Some((body, face)), ..) => Some((body, face, false)),
            (None, Some(_), _) => None,
            (None, None, Some((hit, grip))) => self.lit_under(hit, grip.is_ok()),
            (None, None, None) => self.highlighted(),
        };
        lit.map(|(body, face, pushable)| (body, self.scene.lead(body, face), pushable))
    }

    /// What the cursor lights over `hit`. Under the default filter that is what a plain click would take: the whole
    /// body, or the face once it drills, and nothing but the edge when the click would take an edge.
    fn lit_under(&self, hit: &Hit, pushable: bool) -> Option<(usize, u32, bool)> {
        if let Some(lit) = self.mirror_lit_under(hit, pushable) {
            return lit;
        }
        if self.mirror_hover_plane().is_some() {
            return None;
        }
        let face = (hit.body, hit.face, pushable);
        let whole_body = (hit.body, renderer::WHOLE, false);
        // The face, unless the click would take the edge in reach instead.
        let bare = self.picking.hover_edge.is_none().then_some(face);
        if self.section_aiming() || self.draft_aiming() || self.sketch_ui.picking {
            return Some(face);
        }
        if self.exploded().is_some() {
            return Some(whole_body);
        }
        if self.inspect_takes_click() {
            return bare;
        }
        if let Some(arm) = self.arm() {
            let cuts = arm == crate::tools::cutters::CUTTERS && self.picking.filter == crate::selection::Filter::Bodies;
            return match arm.kind {
                _ if cuts => Some(whole_body),
                crate::selection::PickKind::Body => Some(whole_body),
                crate::selection::PickKind::Edge if arm.field == "axisRef" => bare,
                crate::selection::PickKind::Edge => None,
                _ => Some(face),
            };
        }
        match self.picking.filter {
            crate::selection::Filter::Bodies => return Some(whole_body),
            crate::selection::Filter::Faces => return bare,
            crate::selection::Filter::Auto => {}
        }
        bare?;
        let id = &self.scene.bodies[hit.body].source.id;
        let whole = crate::selection::takes_body(&self.picking.selection, id, false) && !self.dwelt_on(id);
        Some(if whole { whole_body } else { face })
    }

    /// Whether the model stands on a prop, which takes the place of the shadow floor.
    fn on_prop(&self, reliefs: &relief::Shown) -> bool {
        !self.win.props.is_empty() && self.win.props.carry(reliefs.aabb(&self.scene, &self.apart()))
    }

    /// Advances the camera and the fades by one frame, true while any of them has more to show.
    fn tick(&mut self, reduce: bool) -> bool {
        let now = std::time::Instant::now();
        self.props_watch();
        self.isolate_watch(reduce);
        self.explode_watch(reduce);
        // The look casts through the viewport while the motion moves the camera, so both are lent out for the step.
        let (mut motion, mut cam) = (std::mem::take(&mut self.win.motion), self.win.camera.clone());
        let depth_under = |c: &Camera, at: Vec2| self.nav_ctx_at(c, |x| x.depth_under(at));
        let look = motion::snap::Look {
            size: self.view_size(),
            depth_under: &depth_under,
            budget: motion::snap::RAY_BUDGET,
            now: &std::time::Instant::now,
        };
        let mut moving = motion.step_looking(&mut cam, now, reduce, Some(&look));
        (self.win.motion, self.win.camera) = (motion, cam);
        if self.nav.is_none() && self.win.motion.rest_due() {
            let (depth, ball) = (self.centre_depth(), self.shown_ball());
            self.unsettled = false;
            moving |= self.win.motion.settle(&mut self.win.camera, depth, ball);
        }
        display::set_orbiting(self.orbiting());
        if self.flat_pending && !self.win.motion.moving() {
            self.flat_pending = false;
            display::set_sketch_flat(self.sketch.is_some());
        }
        self.hover_fade.set(self.hover_key(), reduce);
        let selecting = self.select_fade.step(self.picking.revision, reduce, now);
        let raising = self.relief_update();
        let tracing = self.trace_update();
        let lowers = power::of(crate::prefs::render_mode::current()).lowers_moving();
        let still_moving = self.win.motion.moving() || self.nav.is_some();
        let returning = self.win.lowered.step(still_moving, lowers && !reduce, now);
        self.hover_fade.step(now) | moving | selecting | self.stress.playing() | raising | tracing | returning
    }

    fn trace_update(&mut self) -> bool {
        let b = self.win.bounds;
        let scale = self.win.trace_scale;
        let (materials, faces) = (self.body_finishes(), self.face_finishes());
        let reliefs = self.reliefs(&materials, &faces);
        let view = trace::View {
            pathtraced: self.win.display.view_mode == ViewMode::Pathtraced,
            scene: &self.scene,
            props: &self.win.props,
            camera: &self.win.camera,
            prefs: self.win.display.trace,
            brightness: look::Look::of(&self.win.display).gain(),
            key: self.win.display.studio.key(),
            background: self.win.background,
            floor: self.win.display.studio.ground == studio::Ground::Shadow
                && (self.win.display.studio.placed.is_some() || !self.on_prop(&reliefs)),
            placed: self.win.display.studio.placed,
            printed: look::Look::of(&self.win.display).printed,
            sectioned: self.clip_plane().is_some(),
            xray: self.win.display.xray,
            wireframe: self.win.display.wireframe,
            sketch_open: self.sketch.is_some(),
            dragging: self.nav.is_some()
                || self.push.is_some()
                || self.gizmo_dragging()
                || self.revolve_held()
                || self.joint_held()
                || self.drive_playing()
                || self.radial_held()
                || self.prop_dragging(),
            size: size(
                DevicePixels((b.size.width.as_f32() * scale).round() as i32),
                DevicePixels((b.size.height.as_f32() * scale).round() as i32),
            ),
            scale,
            reliefs,
            nears: self.nears(),
            apart: self.apart(),
            materials,
            faces,
            flags: self.drawn_ids().map(|id| lights::flags_of(self.doc(), id)).collect(),
            lamps: lights::lamps(self.doc()),
            limits: trace::limits::current(trace::limits::Side::View),
        };
        let more = self.win.trace.update(&view);
        if self.win.trace.take_dropped() && self.win.display.view_mode == ViewMode::Pathtraced {
            self.win.display.drop_trace(trace::avail::get().is_final());
        }
        more
    }

    /// Makes or remakes the renderer whenever GPUI has a new device.
    fn renderer(&mut self) -> Option<&mut Renderer> {
        let generation = gpui_wgpu::shared_context_generation();
        if self.win.renderer.as_ref().is_none_or(|r| r.context_generation() != generation) {
            let context = gpui_wgpu::shared_context()?;
            let info = context.adapter.get_info();
            let backend = format!("{:?} on {}", info.backend, info.name);
            log::info!("viewport on {backend}");
            self.win.backend = Some(backend);
            let mut renderer = Renderer::new(&context, generation, MAIN_TEXTURE);
            // Note: a tracer device made while pipelines compile can stall in the driver, so the build waits for it.
            renderer.build_aside(|| trace::avail::get() == trace::avail::Avail::Probing);
            self.win.renderer = Some(renderer);
        }
        self.win.renderer.as_mut()
    }

    /// Whether the picture is made anew for something else than the camera, so its frames tell nothing of the machine.
    fn frames_busy(&self) -> bool {
        self.building()
            || self.stream.is_some()
            || self.win.renderer.as_ref().is_none_or(|r| r.env_pending() || r.uploading())
    }

    /// The share of the full size this frame draws at, and has the time the frame takes measured where the camera
    /// moved.
    fn pace_frame(&mut self, window: &Window, cx: &mut Context<Self>) -> f32 {
        let now = std::time::Instant::now();
        let mode = crate::prefs::render_mode::current();
        // Matcap waits for geometry, not pixels, and a traced picture on top hides this one.
        let bound =
            mode == RenderMode::Potato || (self.win.display.view_mode != ViewMode::Matcap && !self.win.trace.shown());
        let (share, moved) = self.win.pace.frame(&self.win.camera, bound, mode, now);
        let now_drawn = Some((self.win.bounds.size, mode));
        let changed = std::mem::replace(&mut self.win.paced, now_drawn) != now_drawn;
        let apart = changed || !window.is_window_active() || self.frames_busy();
        self.win.stutter.drawn(apart, now);
        if moved && !apart {
            let (view, began) = (cx.weak_entity(), self.win.pace.began.unwrap_or(now));
            window.on_next_frame(move |_, cx| {
                let now = std::time::Instant::now();
                let ms = now.saturating_duration_since(began).as_secs_f32() * 1000.0;
                view.update(cx, |v, cx| v.frame_took(ms, bound, mode, now, cx)).ok();
            });
        }
        share
    }

    fn frame_took(&mut self, ms: f32, bound: bool, mode: RenderMode, now: std::time::Instant, cx: &mut Context<Self>) {
        if self.frames_busy() {
            return;
        }
        self.win.pace.took(ms, bound, now);
        if self.win.stutter.sample(ms, now) && !self.win.slow_told.contains(&mode) {
            self.win.stutter.reset();
            self.win.slow_told.push(mode);
            crate::prefs::lighter::offer(mode, cx);
        }
    }

    /// Returns true when a new renderer was made, so views showing the backend can update.
    fn paint(
        &mut self,
        bounds: Bounds<Pixels>,
        [accent, error, pick_line, ink]: [u32; 4],
        share: f32,
        window: &mut Window,
    ) -> bool {
        if std::mem::replace(&mut self.win.bounds, bounds) != bounds && self.tool.is_some() {
            // The settings card was placed for the old size.
            window.on_next_frame(|window, _| window.refresh());
        }
        clip::set_view_height(bounds.size.height.as_f32());
        let had_backend = self.win.backend.clone();
        let mut overlay = self.overlay(accent);
        let power = self.power_overlay(&mut overlay);
        let scale = power.ratio(window.scale_factor());
        let drawn = scale * share;
        let size = size(
            DevicePixels((bounds.size.width.as_f32() * drawn).round() as i32),
            DevicePixels((bounds.size.height.as_f32() * drawn).round() as i32),
        );
        overlay.sketches = self.profile_triangles(self.win.select.unwrap_or(accent));
        overlay.sketches.extend(self.outline_triangles(accent, error));
        overlay.sketches.extend(self.mirror_face_mark(pick_line));
        if self.renderer().is_none() {
            return false;
        }
        let mask = match &self.push {
            Some(p) => (!p.lost).then_some(p.mask.as_slice()),
            None => self.reach.as_ref().filter(|r| !r.lost).map(|r| r.mask.as_slice()),
        };
        let tint = if self.win.display.shows(OverlayKind::Highlight) { self.tint() } else { Vec::new() };
        let held = self.win.trace.frame_camera();
        let camera = held.as_ref().unwrap_or(&self.win.camera);
        let renderer = self.win.renderer.as_mut().expect("made above");
        renderer.set_background(self.win.background);
        let panels = match power.frost {
            true => self.win.frosted.iter().map(|f| blur::Panel::new(f, bounds.origin, drawn)).collect(),
            false => Vec::new(),
        };
        renderer.set_frost(panels, drawn);
        renderer.set_traced(self.win.trace.shown());
        let index = renderer.render(&self.scene, camera, &overlay, mask, &tint, size);
        let over_trace = renderer.over_trace_index();
        window.paint_external_texture(bounds, Corners::all(px(10.)), index, size);
        self.win.trace_scale = scale;
        if let (Some(opacity), Some(index)) = (self.win.trace.paint(bounds, window), over_trace) {
            window.with_element_opacity(Some(opacity), |window| {
                window.paint_external_texture(bounds, Corners::all(px(10.)), index, size)
            });
        }
        let drew = Some((self.win.camera.clone(), self.scene.revision));
        if self.win.fps_drew != drew {
            self.win.fps_drew = drew;
            self.win.fps.frame(std::time::Instant::now());
        }
        self.paint_sketch(accent, ink, window);
        self.paint_sketch_gizmo(window);
        self.paint_picture_frame(window);
        self.paint_lights(accent, window);
        self.paint_prop_gizmo(window);
        self.paint_key_aim(window);
        had_backend != self.win.backend
    }

    fn ray_at(&self, position: Point<Pixels>) -> (Vec3, Vec3) {
        let b = self.win.bounds;
        let (w, h) = (b.size.width.as_f32().max(1.0), b.size.height.as_f32().max(1.0));
        let local = position - b.origin;
        let ndc = Vec2::new(local.x.as_f32() / w * 2.0 - 1.0, 1.0 - local.y.as_f32() / h * 2.0);
        self.win.camera.ray(ndc, w / h)
    }

    fn hover_at(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let (origin, dir) = self.ray_at(position);
        let hit = self.pick_ray(origin, dir);
        let same = match (&self.hover, &hit) {
            (Some((a, _)), Some(b)) => a.body == b.body && a.face == b.face,
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        self.hover = hit.map(|hit| (hit, self.grip_at(&hit)));
        cx.notify();
    }

    /// An empty Err while face drags are off in Preferences or the parts are shown apart, so nothing is said.
    fn grip_at(&self, hit: &Hit) -> Result<Grip, String> {
        if !crate::prefs::direct_edit::face_drag() || self.exploded().is_some() {
            return Err(String::new());
        }
        let Some(s) = &self.session else { return Err(i18n::t("viewport.pushNeedsDocument")) };
        let body = &self.scene.bodies[hit.body];
        let shape = drag::shape(body, hit.face, hit.normal, hit.point);
        let faces = body.faces();
        let mut grip = plastic::pull(&s.doc, body.owner(hit.face), faces, hit.normal, hit.point, shape)?;
        let chosen = grip.ask().and_then(|(target, _)| self.free_picks.get(target)).cloned();
        if let Some(name) = chosen {
            grip.choose(&name);
        }
        Ok(grip)
    }

    fn press(&mut self, position: Point<Pixels>, single: bool, cx: &mut Context<Self>) {
        // A running tool's edits are one step, a push would make another the tool's Cancel cannot take back.
        if self.tool.is_some() || self.stress_takes_click() {
            return;
        }
        // A released drag is still waiting for its mesh, a grip read off the old mesh would push a stale face.
        if self.push.is_some() {
            return;
        }
        if self.blend_press(position, single, cx) || self.blend.is_some() {
            return;
        }
        self.hover = None;
        self.hover_at(position, cx);
        let Some((hit, Ok(grip))) = self.hover.clone() else {
            self.undo.close();
            return;
        };
        if self.ask_free(&grip, position, cx) {
            return;
        }
        let (hit, grip) = self.round_pull(hit, grip);
        let grabbed = self.push_travel(hit.point, hit.normal, position).unwrap_or(0.0);
        self.begin(hit, grip, grabbed);
        cx.notify();
    }

    fn begin(&mut self, hit: Hit, mut grip: Grip, grabbed: f32) -> bool {
        let body = &self.scene.bodies[hit.body];
        if let Some(pp) = grip.press_pull.as_mut().filter(|pp| pp.new && grip.motion == plastic::Motion::Radial) {
            // The inspector offers the switch only when the field is there.
            if drag::runs_smooth(body, hit.face, hit.normal, hit.point) {
                pp.feature["followTangent"] = serde_json::json!(true);
            }
        }
        let axis = hit.normal;
        let tol = self.radius * 1e-4;
        let owner = body.owner(hit.face).filter(|_| !grip.adds()).unwrap_or(&grip.feature).to_string();
        let found = match (grip.adds(), grip.motion) {
            (true, plastic::Motion::Slide) => drag::face_plane(body, hit.face, axis)
                .map(|plane| (plane, drag::face_mask(body, hit.face, axis, plane, tol * 0.1))),
            (false, plastic::Motion::Slide) => drag::cap(body, &owner, axis, hit.point.dot(axis), grip.mirror, tol),
            // A round face or a turning end does not move rigidly along one axis, the engine's meshes show it.
            _ => None,
        };
        let (plane, mask) = found.unwrap_or_else(|| (hit.point.dot(axis), Vec::new()));
        let lost = mask.is_empty();
        let snaps = self.push_snaps(&grip, hit.point, axis);
        let Some(before) = self.session.as_ref().map(|s| s.doc.clone()) else { return false };
        // Adding 0.0 turns -0.0 into 0.0, so a face hit from the other side keys the same.
        let r = |v: f32| (v * 100.0).round() / 100.0 + 0.0;
        let key = format!("{} {} {} {}", grip.label(), r(axis.x), r(axis.y), r(axis.z));
        let alt = (!grip.adds() && grip.press_pull.is_none() && drag::flat(body, hit.face, axis))
            .then(|| plastic::press_pull(&before, &body.source.id, axis, hit.point).ok())
            .flatten();
        let grip_feature = grip.feature.clone();
        let mut push = Push {
            value: grip.start,
            good: grip.start,
            why: None,
            body: body.source.id.clone(),
            mask,
            mask_body: hit.body,
            mesh_plane: plane,
            lost,
            sent: Vec::new(),
            shown: 0,
            grip,
            axis,
            anchor: hit.point,
            grabbed,
            released: false,
            before,
            key,
            alt,
            faces: (grip_feature, owner),
            snaps,
            snapped: None,
        };
        push.stretch_cone(body);
        self.push = Some(push);
        // Each pull is an undo step of its own, the same face pulled twice too.
        self.undo.close();
        self.end_pick_run();
        self.win.mask_revision += 1;
        true
    }

    /// Moves the held face under the cursor, snapped unless `fine`, which steps a tenth as far and snaps to nothing.
    fn push_to(&mut self, position: Point<Pixels>, fine: bool, cx: &mut Context<Self>) {
        if self.len_holds_push() {
            return;
        }
        let Some((anchor, axis)) = self.push.as_ref().map(|p| (p.anchor, p.axis)) else { return };
        let Some(t) = self.push_travel(anchor, axis, position) else { return };
        let Some(p) = &mut self.push else { return };
        let fine_snaps;
        let snaps = match fine {
            true => {
                fine_snaps = p.snaps.fine();
                &fine_snaps
            }
            false => &p.snaps,
        };
        let (value, snapped) = plastic::snap::value(&p.grip, p.anchor.dot(p.axis), t - p.grabbed, snaps);
        let snapped = (snapped != plastic::snap::Snapped::Round).then_some(snapped);
        if p.snapped != snapped {
            p.snapped = snapped;
            cx.notify();
        }
        self.set_value(value, cx);
    }

    fn set_value(&mut self, value: f64, cx: &mut Context<Self>) {
        let Some(p) = &mut self.push else { return };
        if value == p.value {
            return;
        }
        p.value = value;
        let grip = p.grip.clone();
        if let Some(session) = &mut self.session {
            match session.edit(move |d| grip.apply(d, value)) {
                Ok(Some(revision)) => {
                    p.sent.push((revision, value));
                    self.win.changes += 1;
                }
                Ok(None) => {}
                Err(e) => self.refuse(e, cx),
            }
        }
        self.round_sync();
        cx.notify();
    }

    /// Rebuilds every feature from scratch with the engine's caches dropped, false with no document open.
    pub fn compute_all(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(s) = &self.session else { return false };
        s.client.compute_all();
        self.computing = Some(s.sent);
        self.build_seen.report = None;
        cx.notify();
        true
    }

    /// Builds the document again as it is, for a change outside it that the engine's cache keys tell apart.
    pub(crate) fn build_again(&self) {
        if let Some(s) = &self.session {
            s.client.rebuild();
        }
    }

    /// A release ends any drag, so its last edit should not wait behind a stale rebuild.
    fn hurry_build(&self) {
        if let Some(s) = &self.session {
            s.client.hurry();
        }
    }

    fn release(&mut self, cx: &mut Context<Self>) {
        self.area_end(cx);
        self.next_pull_release();
        self.picking.edge_press = None;
        let double = std::mem::take(&mut self.picking.double);
        if let Some((at, mods)) = self.picking.pressed.take() {
            if self.blend_open() {
                self.blend_away(cx);
            } else if self.blend_on_knob(at) {
                self.blend_press(at, mods.shift, cx);
            } else {
                self.click(at, mods, cx);
                self.edge_drag_hover(cx);
                // The first click of the pair already selected what is under it, as FC1's dblclick follows two clicks.
                if double && self.picking.choice.is_none() && self.prop.id.is_none() {
                    self.canvas_open(at, cx);
                } else if !mods.ctrl && !mods.shift {
                    self.picking.first_click = Some(at);
                }
            }
        }
        self.let_go(cx);
        cx.notify();
    }

    /// A release beside the view ends a pull as one over it does, and clicks nothing.
    fn release_out(&mut self, cx: &mut Context<Self>) {
        self.cancel_part_drag(cx);
        self.next_pull_release();
        self.picking.edge_press = None;
        self.picking.pressed = None;
        self.picking.double = false;
        self.let_go(cx);
    }

    fn let_go(&mut self, cx: &mut Context<Self>) {
        self.blend_release(cx);
        if let Some(p) = self.push.as_mut().filter(|p| !p.released) {
            p.released = true;
            let run = drag_chip::DragChip {
                key: p.key.clone(),
                before: p.before.clone(),
                first: p.grip.clone(),
                alt: p.alt.clone(),
                value: p.value,
                flipped: false,
                at: p.anchor + p.axis * p.grip.travel(p.value),
            };
            let settled = p.settled();
            let dragged = self.session.as_ref().is_some_and(|s| !same_but_map(&s.doc, &p.before));
            if dragged {
                self.undo.record(p.before.clone(), Some(p.key.clone()), None);
            }
            self.len_let_go(&run);
            if dragged {
                self.chip = Some(run);
            }
            if settled {
                self.push_settle(cx);
            }
            cx.notify();
        }
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        self.win.pointer = event.pressed_button.is_none().then_some(event.position);
        if event.pressed_button.is_some() {
            self.stop_dwell();
        }
        if self.nav_move(event, cx) {
            return;
        }
        let left = event.pressed_button == Some(MouseButton::Left);
        if self.next_pull_move(event.position, left, &event.modifiers) {
            return;
        }
        if let Some((at, mods)) = self.picking.pressed.filter(|_| left) {
            let drag = Self::dragged(at, event.position);
            if drag && self.next_pull_start(at, mods, event.position, event.modifiers.shift) {
                return;
            }
            if !self.edge_drag_move(at, event.position, mods, event.modifiers.shift, cx) && drag {
                self.picking.pressed = None;
                let orbits = self.touched == Some(at) && !self.sketch_locked();
                let on_blend = self.blend_on_knob(at);
                if orbits && self.area_allowed() && !on_blend && !crate::prefs::direct_edit::face_drag() {
                    self.touch_orbit(at, event, cx);
                    return;
                }
                self.press(at, mods.shift, cx);
                if orbits && self.area_allowed() {
                    self.touch_orbit(at, event, cx);
                } else if self.area_allowed() {
                    self.area_begin(at, mods);
                    self.area_to(event.position, cx);
                } else {
                    self.push_to(event.position, event.modifiers.shift, cx);
                    self.blend_to(event.position, event.modifiers.shift, cx);
                    if orbits && self.push.is_none() && !self.blend_held() {
                        self.touch_orbit(at, event, cx);
                    }
                }
            }
        } else if self.picking.area.is_some() {
            if event.pressed_button == Some(MouseButton::Left) {
                self.area_to(event.position, cx);
            } else {
                self.area_end(cx);
            }
        } else if self.blend_held() {
            if event.pressed_button == Some(MouseButton::Left) {
                self.blend_to(event.position, event.modifiers.shift, cx);
            } else {
                self.release(cx);
            }
        } else if self.push.as_ref().is_some_and(|p| !p.released) {
            if event.pressed_button == Some(MouseButton::Left) {
                self.push_to(event.position, event.modifiers.shift, cx);
            } else {
                self.release(cx);
            }
        } else if event.pressed_button.is_none() {
            self.picking.pressed = None;
            let keep = select::mods(&event.modifiers);
            self.hover_all(event.position, keep.shift || keep.ctrl, cx);
        }
    }

    fn zoom(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        if !self.nav_input_open() {
            return;
        }
        let nav = crate::prefs::navigation::current();
        // Two fingers on the screen pan and three orbit, whatever the wheel and the touchpad are set to.
        let fingers = event.source == ScrollSource::Touch;
        let precise = matches!(event.delta, ScrollDelta::Pixels(_));
        let touchpad = fingers || nav.read_scroll(precise, event.modifiers.control, cx);
        let line = if touchpad { px(20.) } else { px(motion::WHEEL_LINE_PX) };
        let delta = event.delta.pixel_delta(line);
        if touchpad {
            let d = Vec2::new(delta.x.as_f32(), delta.y.as_f32());
            let height = self.win.bounds.size.height.as_f32();
            if if fingers { !event.modifiers.shift } else { nav.pans(event.modifiers.shift) } {
                let (at, size) = (self.local(event.position), self.view_size());
                let fresh = (!self.win.motion.scroll_held(&self.win.camera)).then(|| self.pan_grab(event.position));
                self.win.motion.scroll_pan(&self.win.camera, at, d, size, fresh);
            } else if !self.sketch_locked() {
                let pivot = self.orbit_pivot(event.position);
                self.win.motion.orbit_about(&self.win.camera, pivot, d, height);
            }
            cx.notify();
            return;
        }
        self.zoom_by(motion::zoom_log(delta.y.as_f32()), event.position, cx);
    }

    fn zoom_by(&mut self, log: f32, position: Point<Pixels>, cx: &mut Context<Self>) {
        if !self.nav_input_open() {
            return;
        }
        let cursor = self.local(position);
        let size = self.view_size();
        let same = |cam: &Camera, a: Vec3| cam.pixel(a, size).is_some_and(|p| (p - cursor).abs().max_element() < 0.5);
        // FundaCAD 1's takeInput: an orbit easing on after its release stops where it is shown.
        if self.nav.is_none() {
            self.win.motion.halt_orbit(&self.win.camera);
        }
        let fresh = self.win.motion.wants_anchor(&self.win.camera, |a| same(&self.win.camera, a));
        let anchor = fresh.then(|| self.nav_ctx(|c| c.zoom_anchor(cursor)));
        self.win.motion.wheel_at(&mut self.win.camera, anchor, log, same);
        cx.notify();
    }
}

impl Render for Viewport {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        self.win.pace.began = Some(std::time::Instant::now());
        self.sync_sketch_chrome(cx);
        self.settle_lit();
        self.quick_watch(cx);
        self.sync_touch_keyboard(window);
        if self.section_watch() {
            let id = cx.entity_id();
            cx.defer(move |cx| cx.notify(id));
        }
        self.project_unlight(cx);
        let focus = self.sketch_focus(cx);
        let layer = self.sketch_layer(window, cx);
        let pattern_popup = self.pattern_popup(window, cx);
        let hook_popups = self.hook_popups(window, cx);
        self.text_warm(cx);
        let text_popup = self.text_popup(window, cx);
        let project_chips = self.project_chips(window, cx);
        div()
            .id("viewport")
            .size_full()
            .track_focus(&focus)
            .when(self.typing(), |d| d.key_context("Input"))
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, w, cx| {
                if !this.push_key(e, cx)
                    && !this.area_key(e, cx)
                    && !this.blend_key(e, cx)
                    && !this.pattern_key(&e.keystroke, w, cx)
                    && !this.hook_key(&e.keystroke, w, cx)
                    && !this.text_key(&e.keystroke, w, cx)
                    && !this.key_aim_key(e, cx)
                {
                    this.sketch_key(e, cx)
                }
            }))
            .on_modifiers_changed(
                cx.listener(|this, e: &ModifiersChangedEvent, _, cx| this.sketch_modifiers(&e.modifiers, cx)),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, w, cx| {
                    let first = this.picking.first_click.take();
                    if gpui::last_pointer() == gpui::PointerKind::Eraser {
                        this.erase_at(e.position, cx);
                        return;
                    }
                    if gpui::last_pointer() == gpui::PointerKind::Touch
                        && gpui::recent_pen()
                        && crate::settings::read::<bool>("penNavigation").unwrap_or(true)
                    {
                        this.nav_press(Nav::Orbit, e.position, MouseButton::Left);
                        return;
                    }
                    if this.cube_pick_press(e.position, cx) {
                        return;
                    }
                    let down = plugin_view::Pointer::Down { shift: e.modifiers.shift, alt: e.modifiers.alt };
                    if this.hook_pointer(down, e.position, cx) {
                        return;
                    }
                    if e.modifiers.alt && this.nav_down(MouseButton::Left, e) {
                        return;
                    }
                    if this.key_aim_press(e.position, cx)
                        || this.point_pick_press(e.position)
                        || this.arm_press(e.position, cx)
                        || this.mechanism_press(e.position)
                        || this.freeform_press(e.position, &e.modifiers, cx)
                        || this.section_press(e.position, cx)
                    {
                        return;
                    }
                    let mods = select::mods(&e.modifiers);
                    let double =
                        canvas_open::pair_opens(first, e.position, e.click_count, mods) && this.canvas_open_free();
                    if !this.arrow_press(e.position, cx)
                        && !this.rim_press(e.position, cx)
                        && !this.light_press(e.position, cx)
                        && !this.prop_press(e.position, cx)
                        && !this.ref_calibrate_press(e.position, cx)
                        && !this.sketch_press(e.position, e.click_count, w, cx)
                        && !this.revolve_press(e.position, cx)
                        && !this.joint_press(e.position, cx)
                        && !this.radial_press(e.position, cx)
                        && !this.gizmo_press(e.position, &e.modifiers, cx)
                        && (double || !this.area_knob_press(e, cx))
                        && !this.ref_drag_press(e.position, e.modifiers.shift)
                    {
                        this.hole_press(e.position);
                        this.picking.pressed = Some((e.position, mods));
                        this.picking.double = double;
                        if this.light.take().is_some() {
                            cx.notify();
                        }
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, e: &MouseUpEvent, w, cx| {
                    if gpui::last_pointer() == gpui::PointerKind::Eraser {
                        return;
                    }
                    this.area_grab_end();
                    this.hurry_build();
                    if this.hook_pointer(plugin_view::Pointer::Up, e.position, cx) {
                        return;
                    }
                    if this.nav.as_ref().is_some_and(|d| d.button == MouseButton::Left) {
                        this.nav_release(MouseButton::Left);
                        display::set_orbiting(this.orbiting());
                        cx.notify();
                        return;
                    }
                    if this.key_aim_release(e.position, cx)
                        || this.point_pick_release(e.position, cx)
                        || this.arm_release(e.position, w, cx)
                        || this.mechanism_release(e.position, cx)
                        || this.freeform_release(cx)
                        || this.section_release(cx)
                        || this.arrow_release(cx)
                        || this.rim_release(cx)
                        || this.light_release()
                        || this.prop_release(cx)
                        || this.ref_release()
                        || this.carry_release(w, cx)
                        || this.revolve_release(cx)
                        || this.joint_release(cx)
                        || this.radial_release(cx)
                        || this.hole_release(cx)
                    {
                        return;
                    }
                    this.sketch_release(w, cx);
                    this.gizmo_release(cx);
                    this.release(cx);
                    this.blend_ask(w, cx);
                    if this.blend_open() {
                        let focus = this.sketch_focus(cx);
                        w.focus(&focus, cx);
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, e: &MouseDownEvent, _, _| {
                    if gpui::last_pointer() == gpui::PointerKind::Pen {
                        this.right.barrel_down(e.position);
                    } else {
                        this.nav_down(MouseButton::Right, e);
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(|this, e: &MouseDownEvent, _, _| {
                    this.nav_down(MouseButton::Middle, e);
                }),
            )
            .on_mouse_up(
                MouseButton::Right,
                cx.listener(|this, e: &MouseUpEvent, _, cx| {
                    if this.right.barrel_origin().is_some() && this.picking.area.is_some() {
                        this.area_end(cx);
                    }
                    this.nav_release(MouseButton::Right);
                    display::set_orbiting(this.orbiting());
                    cx.notify();
                    if !this.gesture_up(MouseButton::Right, e.position, cx) {
                        this.right_up(e.position, cx);
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(|this, e: &MouseUpEvent, _, cx| {
                    this.nav_release(MouseButton::Middle);
                    display::set_orbiting(this.orbiting());
                    cx.notify();
                    if !this.gesture_up(MouseButton::Middle, e.position, cx) {
                        this.right.up(e.position, MouseButton::Middle);
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, e: &MouseUpEvent, w, cx| {
                    this.area_grab_end();
                    this.hurry_build();
                    if this.nav.as_ref().is_some_and(|d| d.button == MouseButton::Left) {
                        this.nav_release(MouseButton::Left);
                        display::set_orbiting(this.orbiting());
                        cx.notify();
                    }
                    this.hook_pointer(plugin_view::Pointer::Up, e.position, cx);
                    this.key_aim_release(e.position, cx);
                    this.point_pick_up_out();
                    this.mechanism_up_out();
                    this.freeform_release(cx);
                    this.section_release(cx);
                    this.arrow_release(cx);
                    this.rim_release(cx);
                    this.light_release();
                    this.prop_release(cx);
                    this.revolve_release(cx);
                    this.joint_release(cx);
                    this.radial_release(cx);
                    this.hole_release(cx);
                    this.gizmo_release(cx);
                    this.ref_release();
                    this.sketch_release(w, cx);
                    this.area_end(cx);
                    this.release_out(cx);
                    this.blend_ask(w, cx);
                }),
            )
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, w, cx| {
                if let Some(from) = this.right.barrel_origin() {
                    if e.pressed_button == Some(MouseButton::Right) {
                        this.right.moved(e.position);
                        if this.picking.area.is_none() && Self::dragged(from, e.position) && this.area_allowed() {
                            this.area_begin(from, select::mods(&e.modifiers));
                        }
                        if this.picking.area.is_some() {
                            this.area_to(e.position, cx);
                        }
                        return;
                    }
                    this.right = Default::default();
                    this.area_end(cx);
                }
                if this.area_grab_resume(e, cx)
                    || this.hook_pointer(plugin_view::Pointer::Move { shift: e.modifiers.shift }, e.position, cx)
                    || this.key_aim_move(e, cx)
                    || this.point_pick_move(e, cx)
                    || this.arm_move(e, cx)
                    || this.mechanism_move(e, cx)
                    || this.freeform_move(e, cx)
                    || this.section_move(e, cx)
                    || this.arrow_move(e, cx)
                    || this.rim_move(e, cx)
                    || this.light_move(e, cx)
                    || this.prop_move(e, cx)
                    || this.ref_drag_move(e, cx)
                    || this.gesture_move(e, cx)
                    || this.revolve_move(e.position, e.modifiers.shift, cx)
                    || this.joint_move(e.position, e.modifiers.shift, cx)
                    || this.radial_move(e.position, e.modifiers.shift, cx)
                    || this.hole_move(e, cx)
                {
                    return;
                }
                this.curve_hover(e, cx);
                if this.nav.is_some()
                    || !(this.sketch_move(e, w, cx) || this.gizmo_move(e, cx) || this.carry_move(e, cx))
                {
                    let boxing = this.picking.area.is_some();
                    this.mouse_move(e, cx);
                    if !boxing && this.picking.area.is_some() {
                        let focus = this.sketch_focus(cx);
                        w.focus(&focus, cx);
                    }
                }
            }))
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !*over {
                    this.win.pointer = None;
                    this.drop_hover(cx);
                    this.stress_left(cx);
                    this.blend_left(cx);
                    this.point_pick_left(cx);
                    this.curve_show(None, cx);
                    this.arm_show(None, cx);
                    this.mechanism_left(cx);
                    this.freeform_left(cx);
                    this.section_left(cx);
                }
            }))
            .when(self.stress_rim_cursor(), |d| d.cursor(CursorStyle::ResizeLeftRight))
            .when_some(self.stress_arrow_cursor(), |d, c| d.cursor(c))
            .when_some(self.revolve_cursor(), |d, c| d.cursor(c))
            .when_some(self.joint_cursor(), |d, c| d.cursor(c))
            .when_some(self.radial_cursor(), |d, c| d.cursor(c))
            .when_some(self.hole_cursor(), |d, c| d.cursor(c))
            .when_some(self.edge_drag_cursor(), |d, c| d.cursor(c))
            .when_some(self.gizmo_cursor(), |d, c| d.cursor(c))
            .when_some(self.section_cursor(), |d, c| d.cursor(c))
            .when(
                self.point_picking()
                    || self.curve_picking()
                    || self.bridge_picking()
                    || self.mechanism_picking()
                    || self.placing(),
                |d| d.cursor(CursorStyle::Crosshair),
            )
            .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| this.zoom(e, cx)))
            .on_pinch(
                cx.listener(|this, e: &PinchEvent, _, cx| this.zoom_by(motion::pinch_log(e.delta), e.position, cx)),
            )
            .on_drop(cx.listener(|this, c: &placing::Carried, w, cx| this.land(c, w, cx)))
            .on_drag_move(cx.listener(|this, e: &DragMoveEvent<placing::Carried>, _, cx| {
                let carried = e.drag(cx).clone();
                this.drag_over(e.event.position, &carried, cx)
            }))
            .on_drop(cx.listener(|this, c: &material_drop::MaterialCarried, _, cx| this.material_drop(c, cx)))
            .on_drag_move(cx.listener(|this, e: &DragMoveEvent<material_drop::MaterialCarried>, _, cx| {
                this.material_over(e.event.position, &e.event.modifiers, cx)
            }))
            .child(
                canvas(
                    |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                    move |bounds, hitbox, window, cx| {
                        let t = crate::theme::ActiveTheme::theme(cx);
                        let (picked, hover) = (Hsla::from(t.accent), Hsla::from(t.accent_hot));
                        let bg = Hsla::from(t.bg);
                        let t_error = t.error;
                        let warn = Hsla::from(t.warn);
                        let [accent, error, pick_line, ink] =
                            [t.accent, t.error, t.pick_line, t.text].map(crate::theme::Rgb::number);
                        let select = t.select.map(crate::theme::Rgb::number);
                        let sculpted = select.map_or(picked, |c| gpui::rgb(c).into());
                        let dragging = cx.has_active_drag();
                        let reduce = cx.reduce_motion();
                        entity.update(cx, |this, cx| {
                            let began = std::time::Instant::now();
                            this.win.select = select;
                            if std::mem::take(&mut this.repick)
                                && !dragging
                                && window.is_window_active()
                                && hitbox.is_hovered(window)
                            {
                                this.hover_again(window.mouse_position(), cx);
                            }
                            this.ref_load(cx);
                            this.env_load(cx);
                            this.win.display.studio.placed = this.catcher().map(catcher::Catcher::place);
                            this.picture_load(cx);
                            if !dragging {
                                this.material_aim_clear(cx);
                            } else {
                                this.material_reaim(window.mouse_position(), &window.modifiers(), cx);
                            }
                            if this.win.renderer.is_none() {
                                crate::prefs::lighter::at_start(cx);
                            }
                            let ticking = this.tick(reduce);
                            let share = this.pace_frame(window, cx);
                            // Asked after the pace, as the last frame of a move can be the one that lowers the size.
                            if ticking || this.win.pace.reduced() {
                                let id = cx.entity_id();
                                window.on_next_frame(move |_, cx| cx.notify(id));
                            }
                            if this.paint(bounds, [accent, error, pick_line, ink], share, window) {
                                cx.notify();
                            }
                            if this
                                .win
                                .renderer
                                .as_ref()
                                .is_some_and(|r| r.env_pending() || r.uploading() || r.converging())
                            {
                                let id = cx.entity_id();
                                window.on_next_frame(move |_, cx| cx.notify(id));
                            }
                            if this.win.display.shows(OverlayKind::Edges) {
                                this.paint_edges(bounds, window);
                            }
                            this.paint_outline_through(window);
                            this.paint_gizmo([picked, hover, Hsla::from(t_error), bg], window);
                            this.paint_revolve(bounds, [picked, hover, Hsla::from(t_error), bg], window);
                            this.paint_joint(bounds, [picked, hover, Hsla::from(t_error), bg], window);
                            this.paint_radial(bounds, [picked, hover, Hsla::from(t_error), bg], window);
                            this.paint_holes([picked, hover, bg], window);
                            this.paint_inspect(bounds, hover, window);
                            this.paint_stress(bounds, window);
                            this.paint_blend(bounds, [picked, hover, Hsla::from(t_error), bg], window);
                            this.paint_guest(dragging, window, cx);
                            this.paint_carry(bounds, dragging, hover, window);
                            this.paint_area(bounds, picked, window);
                            this.paint_point_pick([picked, hover, bg], window);
                            this.paint_curve([picked, hover, bg], window);
                            this.paint_patch_misses(warn, window);
                            this.paint_freeform([sculpted, hover, bg], window);
                            this.paint_section([picked, hover, bg], window);
                            this.paint_len([picked, hover, bg], window);
                            this.paint_hooks(window);
                            this.win.motion.painted(began.elapsed());
                            if began.elapsed().as_millis() >= SLOW_MS {
                                log::info!("slow paint {:.0} ms", began.elapsed().as_secs_f64() * 1000.0);
                            }
                        });
                        touch::claim(entity.clone(), hitbox.clone(), window);
                        // The floating distance field can cover the face during a push.
                        // Keep following a held arrow as the pointer crosses the field.
                        if entity.read(cx).face_arrow_held() {
                            let view = entity.clone();
                            window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                                if phase == gpui::DispatchPhase::Capture
                                    && e.pressed_button == Some(MouseButton::Left)
                                    && view.read(cx).face_arrow_held()
                                {
                                    view.update(cx, |v, cx| {
                                        if v.radial_held() {
                                            v.radial_move(e.position, e.modifiers.shift, cx);
                                        } else {
                                            v.gizmo_move(e, cx);
                                        }
                                    });
                                    cx.stop_propagation();
                                }
                            });
                        }
                        if entity.read(cx).stress_drag_held() {
                            stress_overlay::capture_drag(entity.clone(), hitbox, window);
                        }
                    },
                )
                .size_full(),
            )
            .children(layer)
            .children(pattern_popup)
            .children(text_popup)
            .children(project_chips)
            .children(self.chip_layer(window, cx))
            .children(self.gizmo_layer(cx))
            .children(self.sketch_gizmo_layer(cx))
            .children(self.freeform_gizmo_layer(cx))
            .children(self.prop_gizmo_layer(cx))
            .children(self.stress_layer(crate::theme::ActiveTheme::theme(&**cx)))
            .children(self.patch_layer())
            .children(self.stress_rim_layer(crate::theme::ActiveTheme::theme(&**cx)))
            .children(self.stress_arrow_layer(crate::theme::ActiveTheme::theme(&**cx)))
            .children(self.hook_layers(cx))
            .children(hook_popups)
    }
}
