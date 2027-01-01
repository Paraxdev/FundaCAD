//! The sketch editor in the view: picking a plane or a flat face, the camera turned to it, the cursor through the
//! tools, the shapes, dimensions and regions drawn over the model, and each finished shape one undo step.

use fundacad_core::body_ids::same_but_map;
use glam::{DVec2, Vec2, Vec3};
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use serde_json::{json, Value};

use super::session::StepOpen;
use super::sketch_start::{Route, Target};
use super::{drag, Viewport};
use crate::commands::{self, Group, Mode};
use crate::i18n::{self, tr, Label};
use crate::prefs::label_size;
use crate::shell::numpad;
use crate::shell::tool_chrome::{self, ToolChrome};
use crate::shell::value_popup;
use crate::sketch::annot::{self, Rect};
use crate::sketch::dim_fields::SIDES;
use crate::sketch::dim_flow::DimStep;
use crate::sketch::dims::Dim;
use crate::sketch::glyphs::{self, Glyph};
use crate::sketch::hold::Hold;
use crate::sketch::lists::DimRow;
use crate::sketch::palette::{Palette, Toggle};
use crate::sketch::place::{self, LabelDrag};
use crate::sketch::point_entry;
use crate::sketch::relations::{self, Row};
use crate::sketch::{self, Editor, Plane, Tool};

/// A shape that can still move, a held one takes the theme's text color.
pub const CURVE: u32 = 0x5b9bff;
const CONFLICT: u32 = 0xff5c5c;
const CONSTRUCTION: u32 = 0xffa64d;
const SNAP: u32 = 0xffaa33;
const AID: u32 = 0x8fa4bd;
const FILL: u32 = 0x3a7bd5;
const PREVIEW: u32 = 0xffffff;
const ACCENT: u32 = 0x4bf9bc;
/// FundaCAD 1's loose end dots, overlay.ts LOOSE_OPEN_COLOR and LOOSE_UNTIED_COLOR, POINT_DOT_PX + 2 across.
pub const LOOSE_OPEN: u32 = 0xe5484d;
const LOOSE_UNTIED: u32 = 0xf5a524;
const LOOSE_DOT: f32 = 11.;
const ORIGIN_DOT: f32 = 5.;
const PICKED_DOT: f32 = 8.;
/// How near in px a point has to be for the label over it to give way.
const LABEL_YIELDS: f64 = 5.;
/// FundaCAD 1's linked projected geometry, overlay.ts PROJECTED_COLOR and PROJECTED_STALE_COLOR.
const PROJECTED: u32 = 0xb07fe8;
const PROJECTED_STALE: u32 = 0xd9a24d;
/// FundaCAD 1's red for the shape a modify tool would act on.
const HOT: u32 = 0xff5555;
const PROJECT_HOVER: u32 = 0x33aaff;
/// sketchFaceMarker.ts's outline opacity.
const OUTLINE_ALPHA: f32 = 0.85;
/// `.sketch-glyph`'s badge, an icon, 20px tall, centred on its spot.
const GLYPH: (f32, f32) = (24., 20.);
const GLYPH_ICON: f32 = 17.;
/// How far a badge that marks a point stands off it, up and to the right, clear of the point's own grab.
const BESIDE: (f32, f32) = (20., -18.);
/// How far the parallel and perpendicular guide runs past the line's ends, in pixels.
const GUIDE_PAST: f64 = 60.;
/// FC1's infer tag sits this far left of and above the cursor, the size fields sit to its right.
const INFER_TAG: (f32, f32) = (14., 34.);
/// FC1's snap tag sits this far right of and above the cursor.
const SNAP_TAG: (f32, f32) = (12., 26.);
/// The undo step a new dimension keeps open until its value is typed.
const DIM_STEP: &str = "sketch-dim";

fn glyph_size() -> (f32, f32) {
    let k = label_size::scale();
    (GLYPH.0 * k, GLYPH.1 * k)
}

/// What the pointer is on while the shapes it names are lit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LitBy {
    /// The Sketch Palette's line that says what still moves.
    Loose,
    /// A row of its Relations list.
    Relation(usize),
    /// A row of its Dimensions list, by the row's slot.
    Dimension(String),
    /// The number field that has the focus in that list.
    Field,
    /// A row of its Shapes list, by the shape's id.
    Shape(String),
    /// A constraint's glyph in the view.
    Glyph,
}

#[derive(Default)]
pub(super) struct Ui {
    /// Waiting for a click on a plane or a flat face to sketch on.
    pub(super) picking: bool,
    pub(super) plane_hover: Option<(Plane, Value)>,
    /// The pointer is on a body face that implies no plane.
    pub(super) refused: bool,
    pub(super) datum_hover: Option<String>,
    pub(super) tile_ink: Option<u32>,
    /// The dimension being typed, its key and the text so far.
    pub(super) typing: Option<(String, String)>,
    /// The text is still the number the field opened with, the first key replaces it.
    typing_all: bool,
    /// The tool to arm once the plane pick has opened a sketch.
    pub(super) armed: Option<Tool>,
    focus: Option<FocusHandle>,
    pub(super) left_down: bool,
    /// A finger just took the size box's tick or cross.
    ticked: bool,
    /// The shapes a hovered palette row or glyph acts on.
    lit: Option<(LitBy, Vec<String>)>,
    /// The dimension whose row in the palette has the focus.
    lit_dim: Option<String>,
    /// The open end the view last went to, its shape and point.
    shown_end: Option<(String, i64)>,
    /// The constraint whose glyph is under the pointer.
    glyph_hover: Option<usize>,
    pub(super) boxing: Option<super::sketch_box::SketchBox>,
    /// The pending pattern's popup fields, by the pattern's id.
    pub(super) pattern_fields: Option<(String, Vec<(&'static str, Entity<gpui_kit::component::input::InputState>)>)>,
    pub(super) pattern_subs: Vec<Subscription>,
    /// The pattern chip whose menu is open, by its field.
    pub(super) pattern_menu: Option<&'static str>,
    pub(super) pattern_scrub: Option<super::sketch_pattern_gizmo::Scrub>,
    /// Each pattern chip's width as last laid out, so it sits clear of its handle.
    pub(super) pattern_chip_w: std::collections::HashMap<&'static str, f32>,
    /// The sketch gizmo's held handle, and the one under the pointer.
    pub(super) gizmo: Option<super::gizmo::sketch::Drag>,
    pub(super) gizmo_hover: Option<super::gizmo::Handle>,
    pub(super) drawing: Option<super::touch::Drawing>,
}

/// A dimension as drawn this frame, its label clear of the badges and of the labels before it.
struct Placed {
    dim: Dim,
    text: String,
    lines: Vec<(DVec2, DVec2)>,
    /// The label pill in the window.
    pill: Rect,
    /// From a label held inside the view back to where its dimension put it, in the window.
    leader: Option<(DVec2, DVec2)>,
}

fn window_px(p: Point<Pixels>) -> DVec2 {
    DVec2::new(f32::from(p.x) as f64, f32::from(p.y) as f64)
}

fn rgb_a(hex: u32, a: f32) -> Hsla {
    let mut c: Hsla = rgb(hex).into();
    c.a = a;
    c
}

impl Viewport {
    /// S: a selected flat face or a view square to a side opens a sketch there, otherwise the next click on an
    /// origin plane or a flat face does.
    pub fn begin_sketch(&mut self, cx: &mut Context<Self>) {
        if self.sketch.is_some() {
            return;
        }
        if self.session.is_none() {
            self.say(i18n::t("sketch.needDocument"), cx);
            return;
        }
        if self.tool_blocks_sketch(cx) {
            return;
        }
        self.end_plane_pick();
        self.end_pick_run();
        match self.sketch_route() {
            Route::Selected(spec) => {
                // FC1 drops the selection so no stale press/pull offer sits behind the sketch.
                self.clear_selection(cx);
                self.new_sketch(spec, cx);
            }
            Route::Snapped(spec) => self.new_sketch(spec, cx),
            Route::Pick => {
                self.sketch_ui.picking = true;
                cx.notify();
            }
        }
    }

    /// An ambient Move is kept and ended, any other running tool refuses the sketch with its notice.
    fn tool_blocks_sketch(&mut self, cx: &mut Context<Self>) -> bool {
        if self.tool.as_ref().is_some_and(|t| t.ambient) {
            self.finish(true, cx);
        }
        let blocked = self.tool.is_some() || self.freeform.is_some();
        if blocked {
            let why = if self.freeform.is_some() { "freeform.busy" } else { "ctx.busy" };
            self.say(i18n::t(why), cx);
        }
        blocked
    }

    /// Starts a new sketch on `plane`, a named plane or a plane def, and opens it.
    pub fn new_sketch(&mut self, plane: Value, cx: &mut Context<Self>) {
        if self.tool_blocks_sketch(cx) {
            return;
        }
        self.end_pick_run();
        let made = std::sync::Arc::new(std::sync::Mutex::new(None));
        let out = made.clone();
        let r = self.edit_step(
            None,
            Some(tr!("step.label.add", step = i18n::t("tool.sketch"))),
            move |d| {
                let id = sketch::add_sketch(d, plane.clone())?;
                *out.lock().expect("one writer") = Some(id);
                Ok(())
            },
            cx,
        );
        let armed = self.sketch_ui.armed.take();
        self.end_plane_pick();
        let id = made.lock().expect("one writer").clone();
        match (r, id) {
            (Ok(_), Some(id)) => {
                self.edit_sketch(&id, cx);
                if let Some(tool) = armed {
                    self.sketch_do(cx, |e| e.arm_command(tool, false));
                }
            }
            (Err(e), _) => self.say(e, cx),
            _ => {}
        }
    }

    /// Opens sketch `id` for editing, the camera square to its plane.
    pub fn edit_sketch(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(editor) = self.session.as_ref().and_then(|s| Editor::open(&s.doc, id)) else {
            self.say(format!("{id} is no sketch"), cx);
            return;
        };
        self.blend_before_step(cx);
        self.end_pick_run();
        if self.sketch.is_none() {
            let heading = self.win.motion.heading().unwrap_or(&self.win.camera);
            self.pre_sketch = Some((heading.yaw, heading.pitch));
            self.sketch_navigated = false;
        }
        if self.sketch.as_ref().is_none_or(|e| e.feature != editor.feature) {
            self.undo.hold();
        }
        self.look_at_plane(&editor.plane, super::power::snap(cx));
        self.sketch = Some(editor);
        self.sync_plane_edges();
        self.light = None;
        self.flat_pending = true;
        self.apply_sketch_switches();
        self.sketch_ui.picking = false;
        self.sketch_ui.armed = None;
        self.hover = None;
        commands::set_mode(cx, Mode::Sketch);
        cx.notify();
    }

    /// Opens a double clicked step when it is a sketch, as FC1 did, true when `id` is one.
    pub fn open_sketch_step(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let is_sketch = self
            .session
            .as_ref()
            .and_then(|s| sketch::feature(&s.doc, id))
            .is_some_and(|f| f.get("type").and_then(Value::as_str) == Some("sketch"));
        if is_sketch && self.sketch.as_ref().is_none_or(|e| e.feature != id) {
            self.finish_sketch(cx);
            self.edit_sketch(id, cx);
        }
        is_sketch
    }

    /// What a double click on step `id` opens in History or Items, false when it has no edit. The edit of another
    /// step that runs ends first, as Enter would end it.
    pub fn open_step(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match super::session::step_open(id, self.editing_step()) {
            StepOpen::AlreadyOpen => return true,
            StepOpen::EndThenOpen if !self.end_editing(cx) => return false,
            StepOpen::EndThenOpen | StepOpen::Open => {}
        }
        self.open_sketch_step(id, cx)
            || self.open_blend_step(id, window, cx)
            || self.open_joint_step(id, cx)
            || self.open_mechanism_step(id, cx)
            || self.open_freeform_step(id, cx)
            || self.open_hook_step(id, cx)
            || self.open_tool_step(id, cx)
    }

    /// The last sketch in the document, for Edit Sketch until History opens one by double click.
    pub fn edit_last_sketch(&mut self, cx: &mut Context<Self>) {
        let id = self.session.as_ref().and_then(|s| {
            s.doc
                .get("features")?
                .as_array()?
                .iter()
                .rev()
                .find(|f| f["type"] == "sketch")?
                .get("id")?
                .as_str()
                .map(String::from)
        });
        if self.tool_blocks_sketch(cx) {
            return;
        }
        match id {
            Some(id) => self.edit_sketch(&id, cx),
            None => self.say("the document has no sketch".into(), cx),
        }
    }

    pub fn finish_sketch(&mut self, cx: &mut Context<Self>) {
        // FC1's flushOnFinish: a pattern still pending is kept, unless the sketch itself is gone.
        let live = self
            .sketch
            .as_ref()
            .zip(self.session.as_ref())
            .is_some_and(|(e, s)| sketch::feature(&s.doc, &e.feature).is_some());
        if live {
            self.sketch_let_go(cx);
            if let Some((problem, value)) = self.pattern_problem(cx) {
                let said = tr!("sketch.pattern.keptValue", problem = problem, value = value);
                cx.defer(move |cx| crate::overlay::toast(cx, crate::overlay::Toast::info(said)));
            }
            if let Some(label) = self.sketch.as_mut().and_then(Editor::pattern_commit) {
                self.commit_sketch(label, cx);
            }
            if let Some(half) = self.sketch.as_ref().and_then(Editor::half) {
                self.offer_half(half, cx);
            }
        }
        let divides = self.divides_on_finish();
        let was_open = self.sketch.take().is_some();
        self.undo.release();
        if let Some(id) = divides {
            // The curve that crosses the face divides it, undoing that curve undoes both.
            self.undo.join_last("divide");
            if let Err(why) = self.edit_step(Some("divide".into()), None, move |d| sketch::divide::add(d, &id), cx) {
                self.say(why, cx);
            }
            self.undo.close();
        }
        self.adopt_import_colors();
        self.flat_pending = false;
        self.win.motion.unlock();
        super::display::set_sketch_flat(false);
        if let Some((yaw, pitch)) = self.pre_sketch.take().filter(|_| was_open && !self.sketch_navigated) {
            self.turn_to(yaw, pitch, cx);
        }
        self.sketch_ui = Ui { focus: self.sketch_ui.focus.take(), ..Default::default() };
        commands::set_mode(cx, Mode::Model);
        cx.notify();
    }

    /// A point or a label still held when the sketch closes stays where it was dragged.
    fn sketch_let_go(&mut self, cx: &mut Context<Self>) {
        let Some(e) = self.sketch.as_mut() else { return };
        if matches!(e.label_release(), Some(place::LabelEnd::Placed)) {
            self.commit_sketch(i18n::t("sketch.step.placeDim"), cx);
        } else if let Some(label) = e.drag_end() {
            self.commit_sketch(label, cx);
        }
    }

    /// The open sketch when it was changed and its curves now divide the face it lies on.
    fn divides_on_finish(&self) -> Option<String> {
        let (e, doc) = (self.sketch.as_ref()?, self.doc()?);
        let may = self.undo.can_undo() && sketch::divide::is_last(doc, &e.feature);
        (may && e.divides_face(doc)).then(|| e.feature.clone())
    }

    /// Finishing drops a shape still being drawn, which on a phone is easily the only one.
    fn offer_half(&mut self, half: sketch::half::Half, cx: &mut Context<Self>) {
        self.dropped = self.session.as_ref().map(|s| (half.clone(), s.doc.clone()));
        let (vp, opened) = (cx.entity().downgrade(), self.win.opened);
        let toast = crate::overlay::Toast::info(i18n::t("sketch.leftOut")).with_action(
            "undo",
            i18n::t("command.undo"),
            move |window, cx| {
                let _ = vp.update(cx, |v, cx| {
                    if v.win.opened != opened {
                        return;
                    }
                    let open = v.sketch.as_ref().is_some_and(|e| e.feature == half.feature);
                    if open || v.open_step(&half.feature, window, cx) {
                        v.take_up(half.clone(), cx);
                    }
                });
            },
        );
        cx.defer(move |cx| crate::overlay::toast(cx, toast));
    }

    fn take_up(&mut self, half: sketch::half::Half, cx: &mut Context<Self>) -> bool {
        let taken = self.sketch.as_mut().is_some_and(|e| e.half().is_none() && e.take_up(half));
        if taken {
            self.dropped = None;
            cx.notify();
        }
        taken
    }

    /// Undo's first step after a shape was dropped half drawn, unless something else was done since.
    pub(super) fn undo_drop(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((half, doc)) = self.dropped.take() else { return false };
        if self.session.as_ref().is_none_or(|s| !same_but_map(&s.doc, &doc)) {
            return false;
        }
        match &self.sketch {
            Some(e) if e.feature != half.feature || !e.clicks.is_empty() => return false,
            Some(_) => {}
            None => drop(self.open_sketch_step(&half.feature, cx)),
        }
        self.take_up(half, cx)
    }

    fn look_at_plane(&mut self, plane: &Plane, reduce: bool) {
        let n = plane.n.as_vec3();
        let mut to = self.win.camera.clone();
        to.pitch = n.z.clamp(-1.0, 1.0).asin();
        to.yaw = if n.z.abs() > 0.99 { -std::f32::consts::FRAC_PI_2 } else { n.y.atan2(n.x) };
        let centre = self.scene.bounds().map_or(Vec3::ZERO, |(c, _)| c);
        to.target = plane.to_3d(plane.to_2d(centre.as_dvec3())).as_vec3();
        if self.scene.bounds().is_none() {
            to.distance = 200.0;
        }
        self.win.motion.fly_hard(&mut self.win.camera, to, reduce);
    }

    pub(super) fn commit_sketch(&mut self, label: String, cx: &mut Context<Self>) {
        self.commit_sketch_as(None, label, cx);
    }

    fn commit_sketch_as(&mut self, key: Option<String>, label: String, cx: &mut Context<Self>) {
        self.sketch_notice(cx);
        let Some(e) = &self.sketch else { return };
        let (id, es, cs, ps) = (e.feature.clone(), e.entities.clone(), e.constraints.clone(), e.saved_patterns());
        let r = self.edit_step(
            key,
            Some(label),
            move |d| sketch::write(d, &id, &es, &cs).and_then(|_| sketch::write_patterns(d, &id, &ps)),
            cx,
        );
        if let Err(e) = r {
            self.say(e, cx);
        }
    }

    pub(super) fn to_screen(&self, w: Vec3) -> Option<Point<Pixels>> {
        self.projector()(w)
    }

    /// `to_screen` for many points of one frame, with the camera's matrix worked out once.
    pub(super) fn projector(&self) -> impl Fn(Vec3) -> Option<Point<Pixels>> {
        let b = self.win.bounds;
        let (wd, h) = (b.size.width.as_f32().max(1.0), b.size.height.as_f32().max(1.0));
        let matrix = self.win.camera.projection(wd / h) * self.win.camera.view();
        move |w| {
            let clip = matrix * w.extend(1.0);
            if clip.w <= 1e-6 {
                return None;
            }
            let ndc = Vec2::new(clip.x / clip.w, clip.y / clip.w);
            Some(point(b.origin.x + px((ndc.x + 1.0) * 0.5 * wd), b.origin.y + px((1.0 - ndc.y) * 0.5 * h)))
        }
    }

    pub(super) fn sketch_point(&self, position: Point<Pixels>) -> Option<DVec2> {
        let plane = self.sketch.as_ref()?.plane;
        let (o, d) = self.ray_at(position);
        let view = (self.win.camera.target - self.win.camera.eye()).as_dvec3();
        crate::sketch::graze::click_on(&plane, o, d, view)
    }

    pub(super) fn sketch_edge_on(&self) -> bool {
        let view = (self.win.camera.target - self.win.camera.eye()).as_dvec3();
        self.sketch.as_ref().is_some_and(|e| crate::sketch::graze::edge_on(&e.plane, view))
    }

    /// Screen pixels per sketch millimetre near the plane's centre of view.
    pub(super) fn px_per_mm(&self) -> f64 {
        let Some(e) = &self.sketch else { return 1.0 };
        let c = e.plane.to_2d(self.win.camera.target.as_dvec3());
        let a = self.to_screen(e.plane.to_3d(c).as_vec3());
        let b = self.to_screen(e.plane.to_3d(c + DVec2::X).as_vec3());
        match (a, b) {
            (Some(a), Some(b)) => (((b.x - a.x).as_f32()).hypot((b.y - a.y).as_f32()) as f64).max(1e-6),
            _ => 1.0,
        }
    }

    pub(super) fn face_plane_at(&self, position: Point<Pixels>) -> Option<(Plane, Value)> {
        let (o, d) = self.ray_at(position);
        let hit = self.pick_ray(o, d)?;
        let body = &self.scene.bodies[hit.body];
        if !drag::flat(body, hit.face, hit.normal) {
            return None;
        }
        let plane = Plane::on_face(hit.point, hit.normal);
        let mut spec = plane.spec();
        spec["at"] = json!([hit.point.x, hit.point.y, hit.point.z]);
        // FC1 resolves the face nearest the clicked point, an area centroid can lie off a ring or L shaped face.
        spec["face"] = json!({"kind": "face", "by": "nearest", "point": [hit.point.x, hit.point.y, hit.point.z], "body": body.source.id});
        Some((plane, spec))
    }

    /// Handles a left press while sketching or picking a plane, true when it took it.
    pub(super) fn sketch_press(
        &mut self,
        position: Point<Pixels>,
        click_count: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.sketch_ui.picking {
            if self.finger_turns(position) {
                return true;
            }
            if let Some(spec) = self.sketch_target(position).and_then(Target::spec) {
                self.new_sketch(spec, cx);
            }
            return true;
        }
        if self.sketch.is_none() {
            return false;
        }
        // The second tap of a double tap on the box, which went with the first.
        if std::mem::take(&mut self.sketch_ui.ticked) && click_count > 1 && self.touched != Some(position) {
            return true;
        }
        self.sketch_ui.left_down = true;
        self.sketch_reach(position, cx);
        if let Some(f) = &self.sketch_ui.focus {
            window.focus(f, cx);
        }
        if self.typed_press(position, window, cx) {
            return true;
        }
        let m = window.modifiers();
        if self.project_press(position, cx)
            || self.sketch_gizmo_press(position, m.control || m.platform, cx)
            || self.pattern_gizmo_press(position, cx)
        {
            return true;
        }
        let Some(p) = self.sketch_point(position) else {
            if self.finger_turns(position) {
                return true;
            }
            if let Some(e) = self.sketch.as_mut() {
                e.pointer_pressed();
            }
            if self.sketch_edge_on() {
                self.say(i18n::t("sketch.mode.edgeOn"), cx);
            }
            return true;
        };
        if self.text_press(position, p, cx) {
            return true;
        }
        let ppm = self.px_per_mm();
        if self.sketch.as_mut().is_some_and(|e| e.pattern_grab(p, sketch::pattern::CENTRE_GRAB_PX / ppm)) {
            cx.notify();
            return true;
        }
        if let Some(id) = self.pattern_badge_at(position) {
            if let Some(e) = self.sketch.as_mut().filter(|e| e.pattern.is_none()) {
                e.pattern_edit(&id);
                cx.notify();
                return true;
            }
        }
        if let Some(i) = self.glyph_at(position) {
            self.sketch_ui.glyph_hover = None;
            let soft = self.sketch.as_ref().and_then(|e| e.constraints.get(i)).is_some_and(sketch::solve::is_soft);
            if soft {
                self.keep_sketch_constraint(i, cx);
            } else {
                self.delete_sketch_constraint(i, cx);
            }
            return true;
        }
        if let Some(key) = self.dim_press(position) {
            let mm_per_px = 1. / ppm;
            // The open field's own label leaves the dimension fresh, its number still belongs to the same step.
            let own = self.sketch_ui.typing.as_ref().is_some_and(|(k, _)| *k == key);
            let e = self.sketch.as_mut().expect("checked above");
            if !own {
                e.end_dim();
            }
            if let Some(d) = e.dims(annot::STANDOFF_PX * mm_per_px).into_iter().find(|d| d.key == key) {
                let base = annot::shown_place(&d, mm_per_px);
                let stored = d.place_at.as_ref().and_then(|at| place::read(&e.entities, &e.constraints, at));
                e.label_drag = Some(LabelDrag {
                    key,
                    at: d.place_at,
                    start_px: window_px(position),
                    from: p,
                    base,
                    stored,
                    moved: false,
                });
            }
            return true;
        }
        let typed = self.sketch_ui.typing.take().is_some() && !self.sketch_ui.typing_all;
        // Any other edit since closes the step, and swapping the dimension out would take that edit back.
        let settled = typed || self.undo.open_key() != Some(DIM_STEP);
        let e = self.sketch.as_mut().expect("checked above");
        if settled && e.dim_fresh.is_some() {
            e.end_dim();
        }
        let tol = crate::sketch::snap::PIXEL_TOL / ppm;
        if e.tool == Tool::Select {
            if click_count >= 2 {
                if let Some(label) = e.insert_pole_at(p, tol) {
                    self.commit_sketch(label, cx);
                    cx.notify();
                    return true;
                }
            }
            e.pole = e.pole_at(p, tol);
            // A press on a shown control polygon keeps it shown, the first half of a double click that adds a pole.
            if e.drag_start(p, tol) || e.on_polygon(p, tol) {
                if let Some(id) = e.grabbed_spline() {
                    e.select_click(Some(id), m.shift);
                } else {
                    e.drag_taps(p, tol, m.shift);
                }
                cx.notify();
                return true;
            }
        }
        e.free = unsnapped(&m);
        if self.finger_draws(position, p, cx) {
            return true;
        }
        if self.sketch.as_ref().is_some_and(|e| !e.takes(p, tol)) && self.finger_turns(position) {
            return true;
        }
        if self.pattern_refused(cx) {
            return true;
        }
        self.sketch_box_arm(position, p, &m);
        let e = self.sketch.as_mut().expect("checked above");
        let label = e.click_with(p, ppm, m.shift);
        if !m.shift {
            e.body_start(p, tol);
        }
        if let Some(chain) = e.edge_ask.take() {
            self.offset_edges_request(chain, cx);
        }
        self.sketch_notice(cx);
        if let Some(label) = self.dim_asked(label, cx) {
            self.commit_sketch(label, cx);
        }
        cx.notify();
        true
    }

    /// Commits the dimension the editor just made and opens its field, the label when it is left to commit.
    fn dim_asked(&mut self, label: Option<String>, cx: &mut Context<Self>) -> Option<String> {
        let Some(ask) = self.sketch.as_mut().and_then(|e| e.dim_ask.take()) else { return label };
        let label = match ask.step {
            DimStep::Same => label,
            step => {
                if step == DimStep::New {
                    self.close_step();
                } else {
                    self.revert_step(DIM_STEP, cx);
                }
                if let Some(label) = label {
                    self.commit_sketch_as(Some(DIM_STEP.into()), label, cx);
                }
                None
            }
        };
        if self.win.display.sketch_dimensions() {
            self.open_dim(ask.key);
        }
        // Without a field nothing else would settle it, and the next click would replace it.
        if ask.step != DimStep::Same && self.sketch_ui.typing.is_none() {
            if let Some(e) = &mut self.sketch {
                e.end_dim();
            }
        }
        label
    }

    /// Sets the open field's number and closes it, false when the number was refused.
    fn set_typed(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((key, text)) = self.sketch_ui.typing.take() else { return false };
        let ok = self.apply_dim(key, text, cx);
        self.close_dim();
        ok
    }

    fn close_dim(&mut self) {
        self.sketch_ui.typing = None;
        if let Some(e) = &mut self.sketch {
            e.end_dim();
        }
    }

    fn apply_dim(&mut self, key: String, text: String, cx: &mut Context<Self>) -> bool {
        let set = self.set_sketch_dim(key, text, cx);
        match set {
            Ok(()) => true,
            Err(why) => {
                if !why.is_empty() {
                    self.say(why, cx);
                }
                false
            }
        }
    }

    /// Sets a dimension to a typed number or formula. The reason is empty when the dimension is gone.
    pub fn set_sketch_dim(&mut self, key: String, text: String, cx: &mut Context<Self>) -> Result<(), String> {
        let Some(e) = &self.sketch else { return Err(String::new()) };
        let fresh = e.dim_fresh.as_ref().is_some_and(|f| f.key == key);
        let unit = crate::prefs::units::current();
        let Some(dim) = e.dims(0.0).into_iter().find(|d| d.key == key) else {
            return Err(String::new());
        };
        let sketch = e.feature.clone();
        if text.trim() == self.dim_text(&sketch, &dim, unit) {
            return Ok(());
        }
        let bound = self.doc().and_then(|d| sketch::dim_expr::binding(d, &sketch, &key)).is_some();
        let plain =
            i18n::read_typed(text.trim(), i18n::decimal_mark()).is_ok_and(|s| crate::inspector::parse::literal(&s));
        if plain && !bound {
            let label = annot::typed_value(&text, dim.angle, unit)
                .and_then(|v| self.sketch.as_mut().expect("open above").set_dim(&key, v))?;
            self.commit_sketch_as(fresh.then(|| DIM_STEP.into()), label, cx);
            return Ok(());
        }
        let label = tr!("sketch.step.set", what = dim.label);
        let step = fresh.then(|| DIM_STEP.into());
        let edit = move |doc: &mut _| sketch::dim_expr::set(doc, &sketch, &key, &text, unit);
        self.edit_step(step, Some(label), edit, cx)?;
        self.sketch_sync(cx);
        Ok(())
    }

    /// The field that holds a number typed by hand and not set yet, by its `Dim::key`.
    fn typed_key(&self) -> Option<&str> {
        let (key, text) = self.sketch_ui.typing.as_ref().filter(|_| !self.sketch_ui.typing_all)?;
        (!text.trim().is_empty()).then_some(key)
    }

    /// A press beside a field with a typed number sets it as Enter does, true when it took the press.
    fn typed_press(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(key) = self.typed_key() else { return false };
        let label = self.dim_press(position);
        if label.as_deref() == Some(key) {
            return false;
        }
        // Looked up first, the number can move the shape away from the pointer.
        let tol = crate::sketch::snap::PIXEL_TOL / self.px_per_mm();
        let shape = self.sketch_point(position).and_then(|p| {
            let e = self.sketch.as_ref().filter(|e| e.tool == Tool::Dimension && label.is_none())?;
            e.dim_hit(p, tol * e.reach)
        });
        if self.set_typed(cx) {
            if let Some(label) = label {
                self.tap_dim(label, window, cx);
            } else if let Some(pick) = shape {
                self.sketch_do(cx, |e| e.dim_one(&pick));
            }
        }
        cx.notify();
        true
    }

    /// A click on a label opens its number for typing. A driven label is measured, it does not open.
    fn open_dim(&mut self, key: String) {
        let unit = crate::prefs::units::current();
        let dim = self.sketch.as_ref().and_then(|e| e.dims(0.0).into_iter().find(|d| d.key == key));
        if dim.as_ref().is_some_and(|d| d.driven) {
            return;
        }
        let value = dim.zip(self.sketch.as_ref()).map(|(d, e)| self.dim_text(&e.feature, &d, unit));
        self.sketch_ui.typing = Some((key, value.unwrap_or_default()));
        self.sketch_ui.typing_all = true;
    }

    fn tap_dim(&mut self, key: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.typed_key() != Some(&key) {
            self.open_dim(key.clone());
        }
        let Some((_, text)) = self.sketch_ui.typing.as_ref().filter(|(k, _)| *k == key) else { return };
        let Some(e) = &self.sketch else { return };
        let Some(dim) = e.dims(0.).into_iter().find(|d| d.key == key && !d.driven) else { return };
        let unit = if dim.angle { "deg" } else { crate::prefs::units::current().id() };
        let sketch = e.feature.clone();
        let opened = numpad::dimension(text, unit, window, cx, move |v, raw, cx| {
            if v.sketch.as_ref().is_none_or(|e| e.feature != sketch)
                || v.sketch_ui.typing.as_ref().is_none_or(|(k, _)| *k != key)
            {
                return true;
            }
            if let Some(text) = raw {
                if !v.apply_dim(key.clone(), text, cx) {
                    return false;
                }
            }
            v.close_dim();
            cx.notify();
            true
        });
        if !opened {
            self.value_tapped(cx);
        }
    }

    fn tap_entry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = &self.sketch else { return };
        let Some(text) = &e.entry else { return };
        let tool = e.tool;
        let unit = match tool {
            Tool::Rotate => "deg",
            Tool::Scale => "",
            _ => crate::prefs::units::current().id(),
        };
        let sketch = e.feature.clone();
        let opened = numpad::dimension(text, unit, window, cx, move |v, raw, cx| {
            if v.sketch.as_ref().is_none_or(|e| e.feature != sketch || e.tool != tool || e.entry.is_none()) {
                return true;
            }
            let Some(text) = raw else { return true };
            if text.trim().is_empty() {
                return false;
            }
            v.sketch_do(cx, |e| {
                let previous = e.entry.replace(text);
                let offset = e.offset.clone();
                let label = e.entry_key("enter", None);
                // A refused value stays in the keypad. Cancel still leaves the original gesture intact.
                if e.entry.is_some() {
                    e.entry = previous;
                    e.offset = offset;
                }
                label
            });
            v.sketch.as_ref().is_none_or(|e| e.entry.is_none())
        });
        if !opened {
            self.value_tapped(cx);
        }
    }

    fn dim_text(&self, sketch: &str, dim: &Dim, unit: crate::prefs::units::Unit) -> String {
        let expr = self.doc().and_then(|d| sketch::dim_expr::binding(d, sketch, &dim.key)).map(|(_, expr)| expr);
        match expr.filter(|e| annot::is_formula(Some(e))) {
            Some(expr) => i18n::show_stored(expr, i18n::decimal_mark()),
            None => annot::typing_text(dim.value, dim.angle, unit),
        }
    }

    /// A pressed label follows the pointer once it moves, its placement written live and committed on release.
    fn label_drag_to(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let p = self.sketch_point(position);
        let mm_per_px = 1. / self.px_per_mm();
        let Some(e) = self.sketch.as_mut() else { return false };
        let Some(ld) = e.label_drag.as_mut() else { return false };
        if let Some(to) = p.and_then(|p| ld.to(window_px(position), p)) {
            if let Some(at) = ld.at.clone() {
                place::write(&mut e.entities, &mut e.constraints, &at, place::clamp(to, mm_per_px));
            }
            cx.notify();
        }
        true
    }

    pub(super) fn sketch_notice(&mut self, cx: &mut Context<Self>) {
        if let Some(n) = self.sketch.as_mut().and_then(|e| e.notice.take()) {
            self.say(n, cx);
        }
    }

    pub(super) fn sketch_release(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sketch_ui.left_down = false;
        if self.sketch_gizmo_release(cx) {
            return;
        }
        // Moving the label of a new dimension with its number still open belongs to that dimension's step.
        let own = self.sketch.as_ref().is_some_and(|e| {
            let key = e.label_drag.as_ref().map(|d| d.key.as_str());
            key.is_some() && key == self.typed_key() && key == e.dim_fresh.as_ref().map(|f| f.key.as_str())
        });
        if let Some(end) = self.sketch.as_mut().and_then(Editor::label_release) {
            match end {
                place::LabelEnd::Placed => {
                    self.commit_sketch_as(own.then(|| DIM_STEP.into()), i18n::t("sketch.step.placeDim"), cx);
                }
                place::LabelEnd::Click(key) => self.tap_dim(key, window, cx),
                place::LabelEnd::Unchanged => {}
            }
            cx.notify();
            return;
        }
        if self.text_release(cx) {
            return;
        }
        if self.sketch.as_mut().is_some_and(Editor::pattern_release) {
            cx.notify();
            return;
        }
        self.sketch_box_end();
        if let Some(label) = self.sketch.as_mut().and_then(Editor::drag_end) {
            self.commit_sketch(label, cx);
        }
        cx.notify();
    }

    /// The cursor while sketching or picking a plane, true when it took it.
    pub(super) fn sketch_move(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.sketch_ui.picking {
            self.pick_hover(event.position, cx);
            return true;
        }
        if event.pressed_button != Some(MouseButton::Left)
            && self.sketch.as_ref().is_some_and(|e| e.label_drag.is_some())
        {
            self.sketch_release(window, cx);
        }
        // A release outside the window never reaches us, so an unpressed move ends a centre drag.
        if event.pressed_button != Some(MouseButton::Left) {
            self.sketch.as_mut().map(Editor::pattern_release);
        }
        if self.sketch_gizmo_move(event, cx) {
            return true;
        }
        if event.pressed_button == Some(MouseButton::Left) && self.label_drag_to(event.position, cx) {
            return true;
        }
        if event.pressed_button == Some(MouseButton::Left) && self.text_drag(event.position, cx) {
            return true;
        }
        if event.pressed_button == Some(MouseButton::Left) && self.sketch_box_to(event.position, cx) {
            return true;
        }
        self.hover_glyph(event.position, cx);
        self.project_hover(event.position, cx);
        self.sync_plane_edges();
        let Some(p) = self.sketch_point(event.position) else { return self.sketch.is_some() };
        let ppm = self.px_per_mm();
        self.sketch_reach(event.position, cx);
        let Some(e) = self.sketch.as_mut() else { return false };
        if e.drag.is_some() {
            if event.pressed_button == Some(MouseButton::Left) {
                e.drag_snapped(p, ppm, unsnapped(&event.modifiers));
                self.sketch_notice(cx);
            } else if let Some(label) = e.drag_end() {
                self.commit_sketch(label, cx);
            }
        } else {
            e.free = unsnapped(&event.modifiers);
            e.hover(p, ppm);
            // A mark on a point whose press goes to the badge or label over it would promise too much.
            if e.marks_point() && (self.glyph_at(event.position).is_some() || self.dim_press(event.position).is_some())
            {
                if let Some(e) = self.sketch.as_mut() {
                    e.cursor = Some(sketch::snap::Snap::free(p));
                }
            }
        }
        cx.notify();
        true
    }

    pub(super) fn sketch_modifiers(&mut self, m: &Modifiers, cx: &mut Context<Self>) {
        let ppm = self.px_per_mm();
        if self.sketch.as_mut().is_some_and(|e| e.set_free(unsnapped(m), ppm)) {
            cx.notify();
        }
    }

    /// Keeps the editor in step with the document after an undo or a panel edit.
    pub(super) fn sketch_sync(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = self.session.as_ref().map(|s| &s.doc) else { return };
        if self.sketch.as_mut().is_some_and(|e| !e.reload(doc)) {
            self.finish_sketch(cx);
            return;
        }
        if let (Some((key, _)), Some(e)) = (&self.sketch_ui.typing, &self.sketch) {
            if !e.dims(0.0).iter().any(|d| d.key == *key) {
                self.sketch_ui.typing = None;
            }
        }
        self.sync_plane_edges();
    }

    /// Typing a dimension, digits and Enter.
    /// The root binds Tab to walk focus and a binding runs before any key listener, so the shell hands Tab over here.
    pub fn sketch_tab(&mut self, ks: &Keystroke, window: &mut Window, cx: &mut Context<Self>) {
        if self.pattern_key(ks, window, cx) {
            return;
        }
        let ours = self.sketch.as_ref().is_some_and(|e| e.pattern.is_none())
            && self.sketch_ui.typing.is_none()
            && !self.text_form_open()
            && self.sketch_ui.focus.as_ref().is_some_and(|f| f.is_focused(window));
        if ours {
            let event = KeyDownEvent { keystroke: ks.clone(), is_held: false, prefer_character_input: false };
            self.sketch_key(&event, cx);
        }
    }

    pub(super) fn sketch_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if self.sketch_ui.typing.is_none() {
            let edge_on = self.sketch_edge_on();
            let Some(e) = self.sketch.as_mut() else { return };
            let k = event.keystroke.key.as_str();
            let m = &event.keystroke.modifiers;
            let mods = sketch::key_cursor::Mods {
                shift: m.shift,
                control: m.control || m.platform,
                alt: m.alt,
                meta: m.platform,
            };
            if let Some(label) = e.cursor_key(k, event.is_held, mods, edge_on) {
                if e.point_box.is_some() && sketch::key_cursor::arrow(k).is_some() {
                    e.open_point(crate::prefs::units::current(), i18n::decimal_mark());
                }
                self.sketch_notice(cx);
                if let Some(label) = label {
                    self.commit_sketch(label, cx);
                }
                cx.stop_propagation();
                cx.notify();
                return;
            }
            if e.pattern.is_some() && k == "enter" {
                let label = e.pattern_commit();
                if let Some(label) = label {
                    self.commit_sketch(label, cx);
                }
                cx.stop_propagation();
                cx.notify();
                return;
            }
            let ch = event.keystroke.key_char.as_deref();
            let m = &event.keystroke.modifiers;
            // AltGr arrives as Ctrl+Alt, and is how @ is typed on many layouts.
            let plain = !m.platform && (!(m.control || m.alt) || (m.control && m.alt && ch == Some("@")));
            let single = crate::commands::single_keys(cx);
            if plain && !numpad::replacing() && e.point_box.is_none() && e.step_sides(ch) {
                self.keep_sides(cx);
                cx.stop_propagation();
                cx.notify();
                return;
            }
            if numpad::replacing() {
                if let Some(b) = e.point_box.as_mut() {
                    match b.field {
                        point_entry::Field::X => b.x_typed = false,
                        point_entry::Field::Y => b.y_typed = false,
                    }
                } else if let Some(d) = e.dims_in.as_mut() {
                    d.fields[d.focus].text = None;
                }
            }
            let sizes = (e.point_box.is_none() && e.entry.is_none() && e.pattern.is_none() && plain)
                .then_some(())
                .filter(|_| {
                    e.dims_in.as_ref().is_some_and(|d| d.touched())
                        || matches!(k, "tab" | "backspace")
                        || point_entry::opener(k, ch, single)
                })
                .and_then(|_| e.dims_key(k, ch, m.shift, crate::prefs::units::current().to_mm(1.)));
            let label = if let Some(label) = sizes {
                label
            } else if e.point_box.is_some() {
                let unit = crate::prefs::units::current().to_mm(1.);
                e.point_key(k, ch, (unit, unit), i18n::decimal_mark())
            } else if e.entry.is_none()
                && e.pattern.is_none()
                && plain
                && point_entry::opens(e.tool)
                && point_entry::box_opener(k, ch, single, !e.clicks.is_empty())
            {
                if edge_on {
                    e.notice = Some(i18n::t("sketch.mode.edgeOn"));
                } else {
                    e.open_point(crate::prefs::units::current(), i18n::decimal_mark());
                    if let (Some(b), Some(c)) = (e.point_box.as_mut(), ch.filter(|_| k != "enter")) {
                        b.type_text(c);
                    }
                }
                None
            } else if e.entry.is_some() {
                e.entry_key(k, ch)
            } else if e.tool == Tool::Mirror && matches!(k, "enter" | "tab") {
                e.mirror_key(k)
            } else if matches!(e.tool, Tool::Spline | Tool::Bspline) && k == "enter" && !e.clicks.is_empty() {
                e.finish_curve(false)
            } else {
                return;
            };
            self.keep_sides(cx);
            self.sketch_notice(cx);
            if let Some(label) = label {
                self.commit_sketch(label, cx);
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }
        let Some((_, text)) = &mut self.sketch_ui.typing else { return };
        match event.keystroke.key.as_str() {
            "enter" => {
                self.set_typed(cx);
            }
            "escape" => self.close_dim(),
            "backspace" => {
                if std::mem::take(&mut self.sketch_ui.typing_all) {
                    text.clear();
                }
                text.pop();
            }
            _ => {
                if let Some(ch) = event.keystroke.key_char.as_deref().filter(|c| c.chars().all(|c| !c.is_control())) {
                    if std::mem::take(&mut self.sketch_ui.typing_all) {
                        text.clear();
                    }
                    text.push_str(ch);
                }
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// The next polygon, in this sketch or another, starts with the sides set last.
    fn keep_sides(&mut self, cx: &mut Context<Self>) {
        let Some(sides) = self.sketch.as_ref().map(|e| e.polygon_sides) else { return };
        let mut d = self.win.display.clone();
        d.sketch.polygon_sides = sides;
        self.set_display(d, cx);
    }

    /// The constraint glyphs the palette shows, each with its place in the window.
    fn glyphs_on_screen(&self) -> Vec<(Glyph, Point<Pixels>)> {
        let Some(e) = self.sketch.as_ref().filter(|_| self.win.display.sketch_marks()) else { return Vec::new() };
        let at = |id: &str, p: i64| e.fix_points(id).into_iter().find(|(k, _)| *k == p).map(|(_, q)| q);
        let k = label_size::scale();
        glyphs::constraint_glyphs(&e.solved.entities, &e.constraints, &e.solved.conflicts, &e.solved.over, &at)
            .into_iter()
            .filter_map(|g| {
                let s = self.to_screen(e.plane.to_3d(g.pos).as_vec3())?;
                let off = if g.beside { point(px(BESIDE.0 * k), px(BESIDE.1 * k)) } else { Point::default() };
                Some((g, s + off))
            })
            .collect()
    }

    /// The glyph a click would delete. Only in Select, under any other tool the click is the tool's, as in FundaCAD 1.
    fn glyph_at(&self, position: Point<Pixels>) -> Option<usize> {
        if self.sketch.as_ref().is_none_or(|e| e.tool != Tool::Select) {
            return None;
        }
        let screen: Vec<_> =
            self.glyphs_on_screen().iter().map(|(g, s)| (g.index, f32::from(s.x), f32::from(s.y))).collect();
        let (w, h) = glyph_size();
        glyphs::hit(&screen, f32::from(position.x), f32::from(position.y), (w / 2., h / 2.))
    }

    /// Lights what the hovered glyph's constraint acts on, as a hovered Relations row does.
    fn hover_glyph(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let now = self.glyph_at(position);
        if now == self.sketch_ui.glyph_hover {
            return;
        }
        let shapes = now.and_then(|i| self.sketch.as_ref()?.constraints.get(i)).map(glyphs::shapes_of);
        self.sketch_ui.glyph_hover = now;
        self.light_sketch_shapes(LitBy::Glyph, shapes, cx);
        cx.notify();
    }

    fn dim_at(&self, position: Point<Pixels>) -> Option<String> {
        let at = window_px(position);
        self.placed_dims().into_iter().rev().find(|p| p.pill.contains(at)).map(|p| p.dim.key)
    }

    /// The label a press at `position` takes. A tool that waits for a point gets one right under the pointer first, a
    /// label over it would else hide the only way to pick it.
    fn dim_press(&self, position: Point<Pixels>) -> Option<String> {
        let key = self.dim_at(position)?;
        let own = self.sketch_ui.typing.as_ref().is_some_and(|(k, _)| *k == key);
        let point = || {
            let e = self.sketch.as_ref().filter(|e| e.tool != Tool::Select)?;
            e.point_pick(self.sketch_point(position)?, LABEL_YIELDS / self.px_per_mm())
        };
        (own || point().is_none()).then_some(key)
    }

    fn sketch_reach(&mut self, position: Point<Pixels>, cx: &App) {
        let finger = self.touched == Some(position) || gpui_kit::base::GlobalState::is_touch_press(cx);
        if let Some(e) = &mut self.sketch {
            e.reach = if finger { sketch::point_refs::FINGER } else { 1.0 };
        }
    }

    /// Where labels stay, in the window: the view clear of the floating cards beside it and the readouts below, the
    /// stretch FundaCAD 1's labels kept to.
    fn label_area(&self) -> (DVec2, DVec2, annot::Cards) {
        use crate::shell::value_popup::room::{boxes, Side};
        let (o, s) = (window_px(self.win.bounds.origin), window_px(self.win.bounds.size.into()));
        let bottom = f32::from(crate::shell::status::reach()) as f64;
        let corners = |side| {
            boxes(side).into_iter().map(|b| (window_px(b.origin), window_px(b.bottom_right()))).collect::<Vec<_>>()
        };
        let cards = annot::Cards { left: corners(Side::Left), right: corners(Side::Right) };
        (o, o + s - DVec2::new(0., bottom), cards)
    }

    /// The open sketch's dimensions, each label moved along its dimension until it clears the constraint badges
    /// and the labels placed before it.
    fn placed_dims(&self) -> Vec<Placed> {
        let Some(e) = self.sketch.as_ref().filter(|_| self.win.display.sketch_dimensions()) else { return Vec::new() };
        let mm_per_px = 1.0 / self.px_per_mm();
        let unit = crate::prefs::units::current();
        let scale = f64::from(label_size::scale());
        let (w, h) = glyph_size();
        let glyph = DVec2::new(f64::from(w), f64::from(h)) / 2.;
        let mut taken: Vec<Rect> =
            self.glyphs_on_screen().into_iter().map(|(_, s)| Rect { c: window_px(s), half: glyph }).collect();
        let screen = |p: DVec2| self.to_screen(e.plane.to_3d(p).as_vec3()).map(window_px);
        let (lo, hi, cards) = self.label_area();
        let mut out = Vec::new();
        for dim in e.dims(annot::STANDOFF_PX * mm_per_px) {
            let caret = if self.sketch_ui.typing_all { "" } else { "|" };
            let typing =
                self.sketch_ui.typing.as_ref().filter(|(k, _)| *k == dim.key).map(|(_, t)| format!("{t}{caret}"));
            let bound = self.doc().and_then(|d| sketch::dim_expr::binding(d, &e.feature, &dim.key));
            let fx = annot::is_formula(bound.map(|(_, expr)| expr).or(dim.expr.as_deref()));
            let text = typing.unwrap_or_else(|| annot::fmt_dim(dim.value, dim.angle, dim.driven, fx, unit));
            let mut drawn = annot::draw(&dim, mm_per_px, 0.);
            let (Some(mut c), Some(ahead)) =
                (screen(drawn.label), screen(drawn.label + annot::slide(&dim) * mm_per_px))
            else {
                continue;
            };
            let half = annot::pill_size(&text, scale) / 2.;
            let step = ahead - c;
            let shift = annot::clear_shift(Rect { c, half }, step, &taken);
            if shift > 0. && step.length() > 1e-9 && dim.place.is_none() {
                drawn = annot::draw(&dim, mm_per_px, shift * mm_per_px / step.length());
                c = screen(drawn.label).unwrap_or(c);
            }
            let spot = c;
            let held = annot::clamp_label(c, half, lo, hi, &cards, annot::LABEL_GAP);
            if held != spot {
                c = annot::line_up(held, half, spot, &taken, annot::LABEL_GAP);
                c = annot::clamp_label(c, half, lo, hi, &cards, annot::LABEL_GAP);
            }
            let pill = Rect { c, half };
            taken.push(pill);
            let leader = annot::leader(c, half, spot);
            out.push(Placed { dim, text, lines: drawn.lines, pill, leader });
        }
        out
    }

    /// The status line part, None while not sketching.
    pub(super) fn sketch_status(&self) -> Option<String> {
        if self.sketch_ui.picking {
            let why = self.sketch_ui.refused.then(|| format!(", {}", i18n::t("sketch.pickPlaneRefused")));
            return Some(i18n::t("sketch.pickPlane") + &why.unwrap_or_default());
        }
        let e = self.sketch.as_ref()?;
        let state = e.hold().map_or_else(|| i18n::t("sketch.relations.notConstrained"), |h| h.words());
        let construction =
            if e.construction { format!(", {}", i18n::t("sketch.name.construction")) } else { String::new() };
        // An armed tool's name and prompt are in the pill, only Select's stay here.
        let tool = match e.tool {
            Tool::Select => format!("{}, {}, ", e.tool.label(), e.prompt()),
            _ => String::new(),
        };
        Some(format!("{}: {tool}{state}{construction}", e.name))
    }

    /// The pill and chip of the armed sketch tool, FundaCAD 1's titled prompt banner, None for Select.
    pub fn sketch_chrome(&self, cx: &App) -> Option<ToolChrome> {
        let e = self.sketch.as_ref().filter(|e| e.tool != Tool::Select)?;
        let key = e.tool.action().and_then(|a| commands::hint(cx, a));
        Some(ToolChrome::new(e.tool.label()).key(key).prompt(e.prompt().as_str()))
    }

    /// Puts up or takes down the armed sketch tool's chrome, leaving one another tool put up alone.
    pub(super) fn sync_sketch_chrome(&mut self, cx: &mut App) {
        match self.sketch_chrome(cx) {
            Some(c) => {
                tool_chrome::show(cx, c);
                self.sketch_chrome = true;
            }
            None if self.sketch_chrome => {
                tool_chrome::clear(cx);
                self.sketch_chrome = false;
            }
            None => {}
        }
    }

    /// Esc's carried part and sketch layers, true when one took the press. The shell's escape command asks this first.
    pub fn escape_local(&mut self, cx: &mut Context<Self>) -> bool {
        self.area_cancel(cx)
            || self.aim_escape(cx)
            || self.cancel_cube_pick(cx)
            || self.point_pick_escape(cx)
            || self.mechanism_cancel(cx)
            || self.freeform_escape(cx)
            || self.prop_escape(cx)
            || self.gizmo_escape(cx)
            || self.len_escape(cx)
            || self.push_escape(cx)
            || self.hole_escape(cx)
            || self.section_escape(cx)
            || self.draft_escape(cx)
            || self.ref_escape(cx)
            || self.stop_pick_escape(cx)
            || self.datum_escape(cx)
            || self.carry_cancel(cx)
            || self.hook_escape(cx)
            || self.sketch_escape(crate::ui::for_fingers(cx), cx)
    }

    /// Whether something waits for a press on the model and has no card or box to end it from.
    pub fn pick_waits(&self) -> bool {
        self.sketch_ui.picking
            || self.section_aiming()
            || self.draft_aiming()
            || self.key_aiming()
            || self.cube_pick.is_some()
            || self.point_picking()
            || self.placing()
            || self.ref_calibrating().is_some()
    }

    /// The Cancel button for `pick_waits`. Esc gives up the points taken one by one, this all of them.
    pub fn end_pick(&mut self, cx: &mut Context<Self>) {
        while self.escape_local(cx) && self.point_picking() {}
    }

    fn aim_escape(&mut self, cx: &mut Context<Self>) -> bool {
        let aiming = self.key_aiming();
        self.cancel_key_aim(cx);
        aiming
    }

    /// Esc ends a Press/Pull's stop face pick and keeps the tool, as pressPullTool.ts endStopPick.
    fn stop_pick_escape(&mut self, cx: &mut Context<Self>) -> bool {
        if self.arm() != Some(crate::tools::build::UP_TO) {
            return false;
        }
        self.set_arm(None, cx);
        true
    }

    /// A tap on field `i` of the sketch's value box, which types into it from then on.
    pub fn sketch_field_tapped(&mut self, i: usize, cx: &mut Context<Self>) {
        if let Some(e) = &mut self.sketch {
            if let Some(b) = &mut e.point_box {
                b.field = if i == 0 { point_entry::Field::X } else { point_entry::Field::Y };
            } else if let Some(d) = e.dims_in.as_mut().filter(|d| i < d.fields.len()) {
                d.focus = i;
            }
        }
        self.value_tapped(cx);
    }

    /// The floating value box's content while a sketch tool draws by keys, with its window spot and flip room.
    pub fn sketch_readout(&self) -> Option<(sketch::heads::Heads, Point<Pixels>, (f32, f32, f32))> {
        let e = self.sketch.as_ref()?;
        let h = sketch::heads::heads(e, crate::prefs::units::current(), i18n::decimal_mark())?;
        let s = self.to_screen(e.plane.to_3d(h.at).as_vec3())?;
        let gap = super::popup_spot::CURSOR;
        let at = point(s.x + px(gap), s.y + px(gap));
        Some((h, at, (s.x.as_f32(), gap, self.win.bounds.origin.x.as_f32())))
    }

    /// The box's tick, as Enter. With no size typed a finger's takes the shape as drawn.
    pub fn sketch_box_ok(&mut self, cx: &mut Context<Self>) {
        let fingers = crate::ui::for_fingers(cx);
        self.sketch_ui.ticked = fingers;
        let unit = crate::prefs::units::current().to_mm(1.);
        let mark = i18n::decimal_mark();
        self.sketch_do(cx, |e| match e.point_box.is_some() {
            true => e.point_key("enter", None, (unit, unit), mark),
            false if fingers => e.size_ok(unit),
            false => e.dims_key("enter", None, false, unit).flatten(),
        });
    }

    /// The box's cross, as Esc in the box, with a notice that brings the shape back.
    pub fn sketch_box_cancel(&mut self, cx: &mut Context<Self>) {
        self.sketch_ui.ticked = crate::ui::for_fingers(cx);
        match self.sketch.as_mut().filter(|e| e.point_box.is_some()) {
            Some(e) => {
                e.point_box = None;
                cx.notify();
            }
            None => drop(self.sketch_escape(true, cx)),
        }
    }

    fn sketch_escape(&mut self, offer: bool, cx: &mut Context<Self>) -> bool {
        let half = self.sketch.as_ref().filter(|_| offer).and_then(Editor::half);
        let took = self.sketch_peel(cx);
        if let Some(half) = half.filter(|_| self.sketch.as_ref().is_some_and(|e| e.half().is_none())) {
            self.offer_half(half, cx);
        }
        took
    }

    fn sketch_peel(&mut self, cx: &mut Context<Self>) -> bool {
        if self.sketch_ui.picking {
            self.end_plane_pick();
            self.light(None, cx);
            cx.notify();
            return true;
        }
        if self.sketch_gizmo_cancel(cx) {
            return true;
        }
        if self.text_form_open() && crate::ui::select::close_open(cx) || self.text_cancel(cx) {
            return true;
        }
        let Some(e) = &mut self.sketch else { return false };
        if e.label_cancel() {
            cx.notify();
            return true;
        }
        if self.sketch_ui.pattern_menu.is_some() {
            return self.pattern_menu_escape(cx);
        }
        let Some(e) = &mut self.sketch else { return false };
        if let Some(label) = e.pattern_escape() {
            if let Some(label) = label {
                self.commit_sketch(label, cx);
            }
            cx.notify();
            return true;
        }
        if e.drag.is_some() {
            self.said = None;
        }
        if self.sketch_ui.typing.take().is_some() {
            e.end_dim();
        } else if !e.escape() {
            self.finish_sketch(cx);
        }
        cx.notify();
        true
    }

    /// Delete in an open sketch or on what a plugin's view holds, false when neither takes it.
    pub(crate) fn delete_in_editor(&mut self, cx: &mut Context<Self>) -> bool {
        if self.freeform.is_some() {
            return self.freeform_delete(cx);
        }
        if self.sketch.is_none() {
            return self.hook_delete(cx);
        }
        self.sketch_do(cx, Editor::delete_selected);
        true
    }

    pub(super) fn sketch_do(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Editor) -> Option<String>) {
        let Some(e) = &mut self.sketch else { return };
        let label = f(e);
        if e.tool != Tool::Select && self.sketch_ui.glyph_hover.take().is_some() {
            self.sketch_ui.lit = None;
        }
        self.sketch_notice(cx);
        let label = self.dim_asked(label, cx);
        if let Some(label) = label {
            self.commit_sketch(label, cx);
        }
        cx.notify();
    }

    /// FundaCAD 1's Tie Loose Ends at the snap's reach, or `wide` once the person closed a gap from its toast.
    pub fn tie_loose_ends(&mut self, wide: Option<f64>, cx: &mut Context<Self>) {
        if self.sketch.is_none() {
            self.say(i18n::t("sketch.looseEnds.needSketch"), cx);
            return;
        }
        let snap = crate::sketch::snap::PIXEL_TOL / self.px_per_mm();
        let mut offer = None;
        self.sketch_do(cx, |e| {
            let (label, gap) = e.tie_loose_ends(snap, wide);
            offer = gap;
            label
        });
        let Some(gap) = offer else { return };
        let Some(raised) = self.sketch.as_ref().map(|e| e.feature.clone()) else { return };
        let me = cx.entity().downgrade();
        let ask = tr!("sketch.mode.tieGap", n = gap.open, gap = crate::sketch::loose::gap_text(gap.gap_mm));
        let toast = crate::overlay::Toast::info(ask).with_action(
            "coincident",
            i18n::t("sketch.mode.closeGap"),
            move |_, cx| {
                me.update(cx, |v, cx| {
                    if v.sketch.as_ref().is_some_and(|e| e.feature == raised) {
                        v.tie_loose_ends(Some(gap.reach), cx);
                    }
                })
                .ok();
            },
        );
        crate::overlay::toast(cx, toast);
    }

    pub fn sketch_mirror(&self) -> Option<crate::sketch::tools::MirrorView> {
        self.sketch.as_ref()?.mirror_view()
    }

    /// A Mirror panel action on the open sketch, committed as an undo step when it applied the mirror.
    pub fn sketch_mirror_do(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Editor) -> Option<String>) {
        self.sketch_do(cx, f);
    }

    /// Finishes the sketch and extrudes every closed area of it.
    /// Whether the open sketch closes any area to extrude.
    pub fn sketch_has_area(&self) -> bool {
        self.sketch.as_ref().is_some_and(|e| !e.regions().is_empty())
    }

    pub fn sketch_extrude(&mut self, revolve: bool, cx: &mut Context<Self>) {
        let Some(e) = &self.sketch else { return };
        if e.regions().is_empty() {
            self.say(i18n::t("sketch.noArea"), cx);
            return;
        }
        let id = e.feature.clone();
        let fill = e.fill_points();
        let axis = revolve.then(|| {
            let line = e.solved.entities.iter().filter(|x| e.is_construction(x.id())).find_map(|x| x.as_line_seg());
            let (a, b) = line.map_or((DVec2::ZERO, DVec2::Y), |(a, b)| (DVec2::new(a.x, a.y), DVec2::new(b.x, b.y)));
            let (o, d) = (e.plane.to_3d(a), e.plane.to_3d(b) - e.plane.to_3d(a));
            json!({"origin": [o.x, o.y, o.z], "dir": [d.x, d.y, d.z]})
        });
        let label = tr!("step.label.add", step = i18n::t(if revolve { "tool.revolve" } else { "tool.extrude" }));
        self.finish_sketch(cx);
        let r = self.edit_step(
            None,
            Some(label),
            move |d| {
                match &axis {
                    Some(axis) => sketch::add_revolve(d, &id, axis.clone(), &fill),
                    None => sketch::add_extrude(d, &id, 10.0, &fill),
                }
                .map(drop)
            },
            cx,
        );
        if let Err(e) = r {
            self.say(e, cx);
        }
    }

    /// The grid on the open sketch's plane around the view centre, while the palette's Sketch Grid is on.
    pub(super) fn sketch_grid(&self) -> Vec<super::renderer::DatumVertex> {
        use super::datums::draw;
        let mut out = Vec::new();
        let on = self.win.display.sketch.grid && self.win.display.shows(super::display::OverlayKind::Grid);
        let Some(e) = self.sketch.as_ref().filter(|_| on) else { return out };
        let mm_per_px = 1.0 / self.px_per_mm();
        let size = self.win.bounds.size;
        let diagonal = (size.width.as_f32() as f64).hypot(size.height.as_f32() as f64);
        let step = sketch::grid::step(mm_per_px);
        let lines = sketch::grid::lines(
            e.plane.to_2d(self.win.camera.target.as_dvec3()),
            step,
            sketch::grid::reach(mm_per_px, diagonal),
        );
        let view = draw::View::new(&self.win.camera, size.height.as_f32());
        let lift = e.plane.n * sketch::grid::lift(mm_per_px);
        let at = |p: DVec2| (e.plane.to_3d(p) + lift).as_vec3();
        for (segs, hex) in [(&lines.minor, sketch::grid::MINOR), (&lines.major, sketch::grid::MAJOR)] {
            let color = draw::linear(hex, 1.0);
            for (a, b) in segs {
                draw::line(&mut out, &view, at(*a), at(*b), 1.0, color);
            }
        }
        out
    }

    pub fn picking_plane(&self) -> bool {
        self.sketch_ui.picking
    }

    #[cfg(test)]
    pub fn resting(&self) -> bool {
        !self.win.motion.moving()
    }

    pub fn sketching(&self) -> bool {
        self.sketch.is_some()
    }

    pub fn sketch_palette(&self) -> Palette {
        self.win.display.sketch
    }

    pub(super) fn sketch_locked(&self) -> bool {
        self.sketch.is_some() && self.win.display.sketch.lock_view
    }

    /// Carries the palette's switches the editor reads into the open sketch.
    pub(super) fn apply_sketch_switches(&mut self) {
        let p = self.win.display.sketch;
        if let Some(e) = &mut self.sketch {
            (e.snap_grid, e.reference) = (p.snap, p.reference);
            e.polygon_sides = p.polygon_sides.clamp(*SIDES.start(), *SIDES.end());
        }
    }

    /// The sketch's name, its armed tool's command and whether new shapes are construction, None while not sketching.
    pub fn sketch_rail(&self) -> Option<(String, Option<&'static str>, bool)> {
        let e = self.sketch.as_ref()?;
        let selected = !e.selected.is_empty() && e.selected_bases().iter().all(|s| e.is_construction(s));
        Some((e.name.clone(), e.tool.action(), e.construction || selected))
    }

    pub fn set_sketch_toggle(&mut self, t: Toggle, on: bool, cx: &mut Context<Self>) {
        if t == Toggle::Construction {
            self.sketch_do(cx, Editor::toggle_construction);
            return;
        }
        let mut d = self.win.display.clone();
        d.sketch.set(t, on);
        self.set_display(d, cx);
    }

    pub fn sketch_look_at(&mut self, cx: &mut Context<Self>) {
        let Some(plane) = self.sketch.as_ref().map(|e| e.plane) else { return };
        self.look_at_plane(&plane, super::power::snap(cx));
        cx.notify();
    }

    /// The Relations summary, whether it is a conflict, and the rows: what was recorded, then what the geometry implies.
    pub fn sketch_relations(&self) -> Option<(String, bool, Vec<Row>)> {
        let e = self.sketch.as_ref()?;
        let conflict = !e.solved.conflicts.is_empty();
        let dof = if e.constraints.is_empty() { -1 } else { e.solved.dof };
        let mut rows = relations::constraint_rows(&e.entities, &e.constraints, &e.solved.conflicts, &e.solved.over);
        let ids = e.construction_ids();
        let construction = |id: &str| ids.contains(id);
        rows.extend(relations::implied_joins(&e.entities, &e.solved.entities, &construction, &e.constraints));
        Some((relations::summary(dof, conflict), conflict, rows))
    }

    /// Whether the open sketch is held, and what still moves.
    pub fn sketch_hold(&self) -> Option<Hold> {
        self.sketch.as_ref()?.hold()
    }

    /// How many curve ends of the open sketch meet nothing, and which of them the view last went to.
    pub fn sketch_open_ends(&self) -> (usize, Option<usize>) {
        let Some(e) = &self.sketch else { return (0, None) };
        let open = &e.arrangement().open;
        (open.len(), open.iter().position(|o| self.sketch_ui.is_shown_end(o)))
    }

    /// Goes to the next open end, close enough to see the gap to its neighbor.
    pub fn show_open_end(&mut self, cx: &mut Context<Self>) {
        let Some(e) = &self.sketch else {
            self.say(i18n::t("sketch.openEnds.needSketch"), cx);
            return;
        };
        let (arranged, plane) = (e.arrangement(), e.plane);
        let open = &arranged.open;
        let next = open.iter().position(|o| self.sketch_ui.is_shown_end(o)).map_or(0, |i| (i + 1) % open.len());
        let Some(end) = open.get(next) else {
            self.say(i18n::t("sketch.openEnds.none"), cx);
            return;
        };
        let span = crate::sketch::loose::profile_span(&e.solved.entities, &|id| e.is_construction(id));
        let gap = open.iter().filter(|o| *o != end).map(|o| o.at.distance(end.at)).fold(span, f64::min);
        let half = (gap * 6.).min(span * 0.15).max(1e-2);
        let corner = |dx: f64, dy: f64| plane.to_3d(end.at + DVec2::new(dx, dy) * half).as_vec3();
        let corners = [corner(-1., -1.), corner(1., -1.), corner(1., 1.), corner(-1., 1.)];
        let min = corners.iter().fold(Vec3::INFINITY, |m, c| m.min(*c));
        let max = corners.iter().fold(Vec3::NEG_INFINITY, |m, c| m.max(*c));
        self.sketch_ui.shown_end = Some((end.entity.clone(), end.p));
        let to = self.framing(self.win.camera.clone(), (min, max));
        self.fly_to(to, cx);
        cx.notify();
    }

    /// Lights the shapes `by` names, and with None unlights them as the pointer leaves it.
    pub fn light_sketch_shapes(&mut self, by: LitBy, ids: Option<Vec<String>>, cx: &mut Context<Self>) {
        let held = self.sketch_ui.lit.as_ref().is_some_and(|(was, _)| *was == by);
        let now = ids.map(|ids| (by, ids));
        if (now.is_some() || held) && self.sketch_ui.lit != now {
            self.sketch_ui.lit = now;
            cx.notify();
        }
    }

    /// Note: GPUI tells an element that is gone nothing, so a row that went away under the pointer never says it was
    /// left. What is lit follows the rows there are now.
    pub(super) fn settle_lit(&mut self) {
        let ids = match self.sketch_ui.lit.clone() {
            None | Some((LitBy::Glyph, _)) => return,
            Some((LitBy::Loose, _)) => match self.sketch_hold() {
                Some(Hold::Loose(ids)) => Some(ids),
                _ => None,
            },
            Some((LitBy::Relation(i), _)) => self
                .sketch_relations()
                .filter(|_| self.win.display.sketch_marks())
                .and_then(|(.., rows)| Some(rows.into_iter().nth(i)?.entities)),
            Some((LitBy::Dimension(slot), _)) => self.dimension_shapes(|r| r.slot == slot),
            Some((LitBy::Field, _)) => {
                self.sketch_ui.lit_dim.as_ref().and_then(|key| self.dimension_shapes(|r| r.dim.key == *key))
            }
            Some((LitBy::Shape(id), ids)) => {
                self.sketch.as_ref().filter(|e| e.entities.iter().any(|x| x["id"] == *id)).map(|_| ids)
            }
        };
        self.sketch_ui.lit = self.sketch_ui.lit.take().and_then(|(by, _)| Some((by, ids?)));
    }

    fn dimension_shapes(&self, is: impl Fn(&DimRow) -> bool) -> Option<Vec<String>> {
        let e = self.sketch.as_ref().filter(|_| self.win.display.sketch_dimensions())?;
        Some(e.dim_rows().into_iter().find(|r| is(r))?.shapes)
    }

    pub fn select_sketch_shapes(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        self.sketch_do(cx, |e| {
            e.select_only(ids);
            None
        });
    }

    /// A click in the Shapes list, `add` with Ctrl or Shift held.
    pub fn pick_sketch_shape(&mut self, id: &str, add: bool, cx: &mut Context<Self>) {
        self.sketch_do(cx, |e| {
            match add {
                true => e.toggle_shape(id),
                false => e.select_only(vec![id.to_string()]),
            }
            None
        });
    }

    pub fn delete_sketch_shape(&mut self, id: &str, cx: &mut Context<Self>) {
        self.sketch_ui.lit = None;
        self.sketch_do(cx, |e| e.delete_shape(id));
    }

    pub fn toggle_sketch_driven(&mut self, constraint: usize, cx: &mut Context<Self>) {
        self.sketch_do(cx, |e| e.toggle_driven(constraint));
    }

    /// The open sketch, for the palette's lists.
    pub fn sketch_editor(&self) -> Option<&Editor> {
        self.sketch.as_ref()
    }

    /// What a dimension's field shows, the formula where one drives it.
    pub fn sketch_dim_text(&self, dim: &Dim) -> String {
        let unit = crate::prefs::units::current();
        self.sketch.as_ref().map_or_else(String::new, |e| self.dim_text(&e.feature, dim, unit))
    }

    pub fn sketch_dim_bound(&self, dim: &Dim) -> bool {
        let (Some(e), Some(doc)) = (&self.sketch, self.doc()) else { return false };
        sketch::dim_expr::binding(doc, &e.feature, &dim.key).is_some()
    }

    /// Outlines the number of the row that has the focus.
    pub fn light_sketch_dim(&mut self, key: Option<String>, cx: &mut Context<Self>) {
        if self.sketch_ui.lit_dim != key {
            self.sketch_ui.lit_dim = key;
            cx.notify();
        }
    }

    pub fn set_sketch_list(&mut self, shapes: bool, open: bool, cx: &mut Context<Self>) {
        let mut d = self.win.display.clone();
        *(if shapes { &mut d.sketch.shapes_open } else { &mut d.sketch.dims_open }) = open;
        self.set_display(d, cx);
    }

    pub fn keep_sketch_constraint(&mut self, i: usize, cx: &mut Context<Self>) {
        self.sketch_do(cx, |e| e.promote(i));
    }

    pub fn delete_sketch_constraint(&mut self, i: usize, cx: &mut Context<Self>) {
        self.sketch_ui.lit = None;
        self.sketch_ui.glyph_hover = None;
        self.sketch_do(cx, |e| e.delete_constraint(i));
    }

    /// The plane of the one selected face when it is flat, as a click on it would start a sketch.
    pub(super) fn selected_face_plane(&self) -> Option<Value> {
        let [pick] = self.selection().picks.as_slice() else { return None };
        self.face_spec(pick)
    }

    /// What a sketch on the flat face `pick` stores.
    pub(super) fn face_spec(&self, pick: &crate::selection::Pick) -> Option<Value> {
        let crate::selection::Pick::Face { body, face, point, normal } = pick else { return None };
        let (point, normal) = (Vec3::from(*point), Vec3::from(*normal));
        let scene = self.scene.bodies.iter().find(|b| b.source.id == *body)?;
        if !drag::flat(scene, *face, normal) {
            return None;
        }
        let mut spec = Plane::on_face(point, normal).spec();
        spec["at"] = json!([point.x, point.y, point.z]);
        spec["face"] = json!({"kind": "face", "by": "nearest", "point": [point.x, point.y, point.z], "body": body});
        Some(spec)
    }

    pub fn can_sketch_on_selection(&self) -> bool {
        self.sketch.is_none() && self.selected_face_plane().is_some()
    }

    pub fn sketch_on_selection(&mut self, cx: &mut Context<Self>) {
        self.begin_sketch(cx);
    }

    pub(super) fn sketch_focus(&mut self, cx: &mut Context<Self>) -> FocusHandle {
        self.sketch_ui.focus.get_or_insert_with(|| cx.focus_handle()).clone()
    }

    pub(super) fn sketch_typing(&self) -> bool {
        self.sketch_ui.typing.is_some()
            || self.sketch.as_ref().is_some_and(|e| {
                e.entry.is_some()
                    || e.point_box.is_some()
                    || (!e.clicks.is_empty() && e.dims_in.as_ref().is_some_and(|d| d.touched()))
            })
    }

    /// The labels and the toolbar over the view, positioned in the view's own coordinates.
    pub(super) fn sketch_layer(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.sketch_sync(cx);
        let t = crate::theme::ActiveTheme::theme(&**cx).clone();
        if self.sketch_ui.picking || self.section_aiming() {
            let hex = |c: crate::theme::color::Rgb| {
                let ch = |v: f32| ((v * 255.0).round() as u32).min(255);
                (ch(c.r) << 16) | (ch(c.g) << 8) | ch(c.b)
            };
            let ground = hex(t.viewport_bg);
            self.sketch_ui.tile_ink = Some(super::origin_tiles::label_ink(ground, hex(t.text), ground));
            return self.tile_labels(t.text.into());
        }
        let placed = self.placed_dims();
        let e = self.sketch.as_ref()?;
        let origin = self.win.bounds.origin;
        let mut layer = div().absolute().top_0().left_0().size_full();
        for (i, p) in placed.into_iter().enumerate() {
            let d = &p.dim;
            let typing = self.sketch_ui.typing.as_ref().is_some_and(|(k, _)| *k == d.key);
            let flagged = |set: &std::collections::HashSet<usize>| d.constraint.is_some_and(|i| set.contains(&i));
            let (fill, ink) = if flagged(&e.solved.conflicts) {
                (t.error.mix(0.18, t.float_bg_solid), t.error.mix(0.6, t.text))
            } else if flagged(&e.solved.over) {
                (t.warn.mix(0.18, t.float_bg_solid), t.warn.mix(0.6, t.text))
            } else if typing {
                (t.accent.mix(0.18, t.float_bg_solid), t.accent_hot)
            } else {
                (t.float_bg, if d.driven { t.text_dim } else { t.text })
            };
            let size = p.pill.half * 2.;
            layer = layer.child(
                div()
                    .id(("sketch-dim", i))
                    .absolute()
                    .left(px((p.pill.c.x - p.pill.half.x) as f32) - origin.x)
                    .top(px((p.pill.c.y - p.pill.half.y) as f32) - origin.y)
                    .w(px(size.x as f32))
                    .h(px(size.y as f32))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(crate::theme::FLOAT_CHIP_RADIUS))
                    .squircle()
                    .bg(fill)
                    .shadow(t.float_shadow.clone())
                    .when(self.sketch_ui.lit_dim.as_ref() == Some(&d.key), |d| d.border_1().border_color(t.accent))
                    .when(!d.driven, |d| d.cursor_pointer())
                    .child(crate::ui::frost(crate::theme::FLOAT_CHIP_RADIUS, 1.))
                    .text_size(label_size::font(crate::theme::FS_SMALL))
                    .font_weight(crate::theme::W_MEDIUM)
                    .text_color(ink)
                    .child(div().when(typing && self.sketch_ui.typing_all, |d| d.bg(t.accent_wash)).child(p.text)),
            );
        }
        if let (Some(text), Some(c)) = (&e.entry, &e.cursor) {
            if let Some(s) = self.to_screen(e.plane.to_3d(c.p).as_vec3()) {
                let what = e.entry_tag();
                layer = layer.child(
                    div()
                        .absolute()
                        .left(s.x - origin.x + px(14.))
                        .top(s.y - origin.y + px(10.))
                        .p(px(value_popup::PILL_PAD))
                        .rounded(px(crate::theme::FLOAT_CHIP_RADIUS))
                        .squircle()
                        .bg(t.float_chip_bg)
                        .shadow(t.float_shadow.clone())
                        // The chip follows the cursor, so a mouse draws on through it.
                        .when(crate::ui::for_fingers(cx), |d| {
                            d.occlude().on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|v, _, window, cx| {
                                    cx.stop_propagation();
                                    v.tap_entry(window, cx);
                                }),
                            )
                        })
                        .debug_selector(|| "sketch-entry".into())
                        .child(value_popup::typed(&t, what, text, window, cx)),
                );
            }
        }
        let (accent, hot, error, warn, text, bg) = (t.accent, t.accent_hot, t.error, t.warn, t.text, t.float_bg);
        let solid = t.float_bg_solid;
        let (glyph_w, glyph_h) = glyph_size();
        let mark = GLYPH_ICON * label_size::scale();
        let shadow = t.float_shadow.clone();
        let badges_live = self.sketch.as_ref().is_some_and(|e| e.tool == Tool::Select);
        let mut seen: Vec<usize> = Vec::new();
        for (g, s) in self.glyphs_on_screen() {
            let hovered = self.sketch_ui.glyph_hover == Some(g.index);
            let nth = seen.iter().filter(|i| **i == g.index).count();
            seen.push(g.index);
            let id = glyphs::key(self.sketch.as_ref().and_then(|e| e.constraints.get(g.index)), g.index, nth);
            let (fill, ink) = match g.state {
                Some(relations::State::Conflict) => (error.mix(0.18, solid), error.mix(0.6, text)),
                Some(relations::State::Over) => (warn.mix(0.18, solid), warn.mix(0.6, text)),
                None => (bg, if g.soft { text.mix(0.7, accent) } else { hot }),
            };
            let fill = if hovered { ink.mix(0.18, fill) } else { fill };
            let tip = SharedString::from(glyphs::title(g.state, g.soft));
            let soft = g.soft && g.state.is_none();
            layer = layer.child(
                div()
                    .id(ElementId::Name(id.into()))
                    .absolute()
                    .left(s.x - origin.x - px(glyph_w / 2.))
                    .top(s.y - origin.y - px(glyph_h / 2.))
                    .w(px(glyph_w))
                    .h(px(glyph_h))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(crate::theme::FLOAT_CHIP_RADIUS))
                    .squircle()
                    .bg(fill)
                    .when(soft, |d| d.border_1().border_dashed().border_color(accent.mix(0.45, text)))
                    .shadow(shadow.clone())
                    .child(crate::ui::frost(crate::theme::FLOAT_CHIP_RADIUS, 1.))
                    .child(crate::ui::icon(g.icon, mark, ink))
                    .when(badges_live, |d| d.cursor_pointer().tooltip(crate::ui::tooltip::text(tip))),
            );
        }
        let hint = self.sketch.as_ref().and_then(|e| {
            let kind = e.line_axis_hint().or_else(|| Some(crate::sketch::relations::icon(e.along_hint()?.0.kind)))?;
            Some((kind, e.cursor.as_ref()?.p, &e.plane))
        });
        if let Some(s) = hint.and_then(|(k, at, plane)| Some((k, self.to_screen(plane.to_3d(at).as_vec3())?))) {
            layer = layer.child(
                div()
                    .absolute()
                    .left(s.1.x - origin.x - px(INFER_TAG.0 + glyph_w))
                    .top(s.1.y - origin.y - px(INFER_TAG.1))
                    .w(px(glyph_w))
                    .h(px(glyph_h))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(crate::theme::FLOAT_CHIP_RADIUS))
                    .squircle()
                    .bg(bg)
                    .shadow(shadow.clone())
                    .child(crate::ui::frost(crate::theme::FLOAT_CHIP_RADIUS, 1.))
                    .child(crate::ui::icon(s.0, mark, hot)),
            );
        }
        let snapped = self.sketch.as_ref().and_then(|e| {
            let c = e.cursor.as_ref()?;
            // Resting on a corner in Select, the mark says enough.
            let plain = e.tool == Tool::Select && e.drag.is_none() && c.label.is_none();
            let text = (!plain && crate::sketch::snap::shows_marker(matches!(e.tool, Tool::Select), c))
                .then(|| crate::sketch::snap::tag(c))??;
            Some((text, self.to_screen(e.plane.to_3d(c.p).as_vec3())?))
        });
        if let Some((tag, s)) = snapped {
            layer = layer.child(
                div()
                    .absolute()
                    .left(s.x - origin.x + px(SNAP_TAG.0))
                    .top(s.y - origin.y - px(SNAP_TAG.1 * label_size::scale()))
                    .px(px(crate::theme::S_2))
                    .rounded(px(crate::theme::FLOAT_CHIP_RADIUS))
                    .squircle()
                    .bg(bg)
                    .shadow(shadow.clone())
                    .child(crate::ui::frost(crate::theme::FLOAT_CHIP_RADIUS, 1.))
                    .text_size(label_size::font(crate::theme::FS_MICRO))
                    .font_weight(crate::theme::W_MEDIUM)
                    .text_color(text)
                    .whitespace_nowrap()
                    .child(tag),
            );
        }
        for (n, (_, s, icon)) in self.pattern_badges_on_screen().into_iter().enumerate() {
            let tip = SharedString::from(i18n::t("sketch.pattern.editTip"));
            layer = layer.child(
                div()
                    .id(("sketch-pattern", n))
                    .absolute()
                    .left(s.x - origin.x - px(glyph_w / 2.))
                    .top(s.y - origin.y - px(glyph_h / 2.))
                    .w(px(glyph_w))
                    .h(px(glyph_h))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(crate::theme::FLOAT_CHIP_RADIUS))
                    .squircle()
                    .bg(bg)
                    .shadow(shadow.clone())
                    .cursor_pointer()
                    .child(crate::ui::frost(crate::theme::FLOAT_CHIP_RADIUS, 1.))
                    .child(crate::ui::icon(icon, mark, hot))
                    .tooltip(crate::ui::tooltip::text(tip)),
            );
        }
        Some(layer.into_any_element())
    }

    /// The pattern badges with their place in the window, glyphs.ts patternGlyphs.
    fn pattern_badges_on_screen(&self) -> Vec<(String, Point<Pixels>, &'static str)> {
        let Some(e) = self.sketch.as_ref().filter(|_| self.win.display.sketch_marks()) else { return Vec::new() };
        e.pattern_badges()
            .into_iter()
            .filter_map(|(id, at, icon)| Some((id, self.to_screen(e.plane.to_3d(at).as_vec3())?, icon)))
            .collect()
    }

    fn pattern_badge_at(&self, position: Point<Pixels>) -> Option<String> {
        let (x, y) = (f32::from(position.x), f32::from(position.y));
        let (w, h) = glyph_size();
        self.pattern_badges_on_screen().into_iter().find_map(|(id, s, _)| {
            ((f32::from(s.x) - x).abs() <= w / 2. && (f32::from(s.y) - y).abs() <= h / 2.).then_some(id)
        })
    }

    fn sketch_pick(&self) -> u32 {
        self.win.select.unwrap_or(ACCENT)
    }

    /// Draws the sketch, the shape being drawn, the snap and the plane being picked, after the model.
    pub(super) fn paint_sketch(&self, accent: u32, ink: u32, window: &mut Window) {
        self.paint_sketch_box(rgb(self.sketch_pick()).into(), window);
        let line = |pts: &[DVec2], plane: &Plane, w: f32, color: Hsla, dash: bool, window: &mut Window| {
            let mut b = PathBuilder::stroke(px(w));
            if dash {
                b = b.dash_array(&[px(5.), px(4.)]);
            }
            let mut first = true;
            for q in pts {
                let Some(s) = self.to_screen(plane.to_3d(*q).as_vec3()) else { return };
                if first {
                    b.move_to(s);
                    first = false;
                } else {
                    b.line_to(s);
                }
            }
            if let Ok(p) = b.build() {
                window.paint_path(p, color);
            }
        };
        // A control polygon in the aid colour with a square on each pole, the picked one filled in the accent.
        let poles_at = |ring: Option<&[DVec2]>, poles: &[(DVec2, bool)], plane: &Plane, window: &mut Window| {
            if let Some(ring) = ring {
                line(ring, plane, 1.0, rgb_a(AID, 0.8), true, window);
            }
            let square = size(px(7.), px(7.));
            for (q, picked) in poles {
                if let Some(c) = self.to_screen(plane.to_3d(*q).as_vec3()) {
                    let b = Bounds::centered_at(c, square);
                    if *picked {
                        window.paint_quad(gpui::fill(b, rgb(self.sketch_pick())));
                    }
                    window.paint_quad(outline(b, rgb_a(AID, 0.9), BorderStyle::default()));
                }
            }
        };
        let fill = |pts: &[DVec2], plane: &Plane, color: Hsla, window: &mut Window| {
            let mut b = PathBuilder::fill();
            for (i, q) in pts.iter().enumerate() {
                let Some(s) = self.to_screen(plane.to_3d(*q).as_vec3()) else { return };
                if i == 0 {
                    b.move_to(s);
                } else {
                    b.line_to(s);
                }
            }
            b.close();
            if let Ok(p) = b.build() {
                window.paint_path(p, color);
            }
        };
        if self.sketch_ui.picking {
            return;
        }
        let Some(e) = &self.sketch else { return };
        let plane = e.plane;
        // FundaCAD 1's sketch face marker: the host face's outline in the accent over the dimmed model.
        for x in &e.plane_edges {
            line(&x.poly, &plane, 1.5, rgb_a(accent, OUTLINE_ALPHA), false, window);
        }
        for anchor in &e.face_anchors {
            if let Some(c) = self.to_screen(plane.to_3d(anchor.p).as_vec3()) {
                for arm in [size(px(7.), px(1.)), size(px(1.), px(7.))] {
                    window.paint_quad(gpui::fill(Bounds::centered_at(c, arm), rgb_a(accent, 0.6)));
                }
            }
        }
        let dot = |at: DVec2, d: f32, color: Hsla, window: &mut Window| {
            if let Some(c) = self.to_screen(plane.to_3d(at).as_vec3()) {
                let b = Bounds::centered_at(c, size(px(d), px(d)));
                window.paint_quad(gpui::fill(b, color).corner_radii(px(d / 2.)));
            }
        };
        if let Some(o) = crate::sketch::snap::origin(&plane) {
            dot(o.p, ORIGIN_DOT, rgb_a(AID, 0.9), window);
        }
        for x in e.edge_hot.iter().filter_map(|&k| e.plane_edges.get(k)) {
            line(&x.poly, &plane, 3.0, rgb(PROJECT_HOVER).into(), false, window);
        }
        if self.win.display.sketch.profile {
            for r in e.regions() {
                fill(&r, &plane, rgb_a(FILL, 0.18), window);
            }
        }
        let conflicted: Vec<String> = e
            .solved
            .conflicts
            .iter()
            .filter_map(|i| e.constraints.get(*i))
            .flat_map(|c| {
                ["line", "circle", "e", "e1", "e2", "l1", "l2"]
                    .map(|k| c.get(k).and_then(Value::as_str).map(|s| s.split('~').next().unwrap_or(s).to_string()))
            })
            .flatten()
            .collect();
        let picked = e.picked();
        let drawn = e.construction_ids();
        let color_of = |id: &str| {
            let sel = e.selected.iter().chain(&e.first).any(|s| s.split('~').next() == Some(id))
                || picked.iter().any(|p| p == id);
            if e.hot.as_deref().is_some_and(|h| h.split('~').next() == Some(id)) && !sel {
                HOT
            } else if sel || self.sketch_ui.lit.iter().any(|(_, ids)| ids.iter().any(|l| l == id)) {
                self.sketch_pick()
            } else if conflicted.iter().any(|c| c == id) {
                CONFLICT
            } else if drawn.contains(id) {
                CONSTRUCTION
            } else if e.solved.is_held(id) {
                ink
            } else {
                CURVE
            }
        };
        for x in &e.solved.entities {
            let id = x.id();
            let projected = matches!(x, fundacad_sketch::Entity::Projected { .. });
            if let Some(pts) = crate::sketch::loose::polyline(x).or_else(|| crate::sketch::curves::pick_path(x)) {
                let c = match color_of(id) {
                    c if projected && [CURVE, CONSTRUCTION, ink].contains(&c) => {
                        if e.is_stale(id) {
                            PROJECTED_STALE
                        } else {
                            PROJECTED
                        }
                    }
                    c => c,
                };
                line(&pts, &plane, 2.0, rgb(c).into(), drawn.contains(id) && !projected, window);
            }
            if let fundacad_sketch::Entity::Point { x, y, .. } = x {
                if let Some(c) = self.to_screen(plane.to_3d(DVec2::new(*x, *y)).as_vec3()) {
                    window.paint_quad(gpui::fill(Bounds::centered_at(c, size(px(6.), px(6.))), rgb(color_of(id))));
                }
            }
        }
        for d in e.derived() {
            let id = d["id"].as_str().unwrap_or("").split('#').next().unwrap_or("").to_string();
            let color = if e.pattern.as_ref().is_some_and(|q| q.id() == id) { PREVIEW } else { CURVE };
            if let Some(pts) = preview_points(d, &e.params) {
                line(&pts, &plane, 1.5, rgb_a(color, 0.85), false, window);
            }
        }
        if let Some(c) = e.pattern.as_ref().filter(|q| q.kind() == "patternCircular").map(|q| q.centre) {
            if let Some(s) = self.to_screen(plane.to_3d(c).as_vec3()) {
                window.paint_quad(
                    gpui::fill(Bounds::centered_at(s, size(px(9.), px(9.))), rgb(self.sketch_pick()))
                        .corner_radii(px(4.5)),
                );
            }
        }
        self.paint_pattern_gizmo(window);
        for (id, live, polys) in self.text_shapes() {
            let color = if live { rgb(PREVIEW).into() } else { rgb(color_of(&id)).into() };
            for pts in polys {
                line(&pts, &plane, 1.5, color, e.is_construction(&id), window);
            }
        }
        if let Some((on, lines)) = self.project_hover_lines() {
            for pts in lines {
                line(&pts, &on, 3.0, rgb(PROJECT_HOVER).into(), false, window);
            }
        }
        if let Some(pts) = self.text_drag_rect() {
            line(&pts, &plane, 1.0, rgb(CONSTRUCTION).into(), true, window);
        }
        for (id, mut pts) in e.polygons() {
            pts.push(pts[0]);
            line(&pts, &plane, 2.0, rgb(color_of(&id)).into(), e.is_construction(&id), window);
        }
        let loose = e.loose_now(crate::sketch::snap::PIXEL_TOL / self.px_per_mm());
        let arranged = e.arrangement();
        let red: std::collections::HashSet<(&str, i64)> =
            arranged.open.iter().map(|o| (o.entity.as_str(), o.p)).collect();
        let untied = loose.untied.iter().map(|u| &u.end).filter(|u| !red.contains(&(u.entity.as_str(), u.p)));
        let open = arranged.open.iter().map(|o| (o.at, LOOSE_OPEN));
        for (at, color) in open.chain(untied.map(|u| (u.at, LOOSE_UNTIED))) {
            if let Some(c) = self.to_screen(plane.to_3d(at).as_vec3()) {
                let dot = size(px(LOOSE_DOT), px(LOOSE_DOT));
                window.paint_quad(gpui::fill(Bounds::centered_at(c, dot), rgb(color)).corner_radii(px(LOOSE_DOT / 2.)));
            }
        }
        if let Some(end) = arranged.open.iter().find(|o| self.sketch_ui.is_shown_end(o)) {
            if let Some(c) = self.to_screen(plane.to_3d(end.at).as_vec3()) {
                let ring = Bounds::centered_at(c, size(px(LOOSE_DOT * 2.), px(LOOSE_DOT * 2.)));
                let ring = outline(ring, rgb(LOOSE_OPEN), BorderStyle::default());
                window.paint_quad(ring.border_widths(px(crate::theme::S_0)).corner_radii(px(LOOSE_DOT)));
            }
        }
        for p in self.placed_dims() {
            for (a, b) in p.lines {
                line(&[a, b], &plane, 1.0, rgb(AID).into(), false, window);
            }
            if let Some((a, b)) = p.leader {
                let at = |v: DVec2| point(px(v.x as f32), px(v.y as f32));
                let mut path = PathBuilder::stroke(px(1.)).dash_array(&[px(3.), px(3.)]);
                path.move_to(at(a));
                path.line_to(at(b));
                if let Ok(path) = path.build() {
                    window.paint_path(path, rgb_a(AID, 0.8));
                }
                let dot = size(px(LOOSE_DOT * 0.6), px(LOOSE_DOT * 0.6));
                window.paint_quad(
                    gpui::fill(Bounds::centered_at(at(b), dot), rgb(AID)).corner_radii(px(LOOSE_DOT * 0.3)),
                );
            }
        }
        for m in e.pole_marks() {
            poles_at(m.polygon.as_deref(), &m.poles, &plane, window);
        }
        if let Some(pv) = e.preview() {
            if let Some(ring) = crate::sketch::draw::control_polygon(&pv) {
                let poles: Vec<_> = ring.iter().map(|q| (*q, false)).collect();
                poles_at(Some(&ring), &poles, &plane, window);
            }
            if let Some(pts) = preview_points(pv, &e.params) {
                line(&pts, &plane, 1.5, rgb_a(PREVIEW, 0.8), true, window);
            }
        }
        if let Some((along, a, b)) = e.along_hint() {
            let past = (b - a).normalize_or_zero() * (GUIDE_PAST / self.px_per_mm());
            for (from, to) in [(a, a - past), (b, b + past)] {
                line(&[from, to], &plane, 1.0, rgb_a(SNAP, 0.6), true, window);
            }
            line(&along.path, &plane, 3.0, rgb(self.sketch_pick()).into(), false, window);
        }
        for pv in e.modify_preview() {
            if let Some(pts) = preview_points(pv, &e.params) {
                line(&pts, &plane, 1.5, rgb_a(PREVIEW, 0.8), true, window);
            }
        }
        for pts in e.text_previews() {
            line(&pts, &plane, 1.5, rgb_a(PREVIEW, 0.8), true, window);
        }
        for at in e.picked_points() {
            dot(at, PICKED_DOT, rgb(self.sketch_pick()).into(), window);
        }
        if let Some(s) = &e.cursor {
            for g in &s.guides {
                line(&[*g, s.p], &plane, 1.0, rgb_a(SNAP, 0.6), true, window);
            }
            if crate::sketch::snap::shows_marker(matches!(e.tool, Tool::Select), s) {
                if let Some(c) = self.to_screen(plane.to_3d(s.p).as_vec3()) {
                    let mark = Bounds::centered_at(c, size(px(10.), px(10.)));
                    if e.marks_point() {
                        window.paint_quad(gpui::fill(mark, rgb_a(SNAP, 0.45)));
                    }
                    window.paint_quad(outline(mark, rgb(SNAP), BorderStyle::default()));
                }
            }
        }
    }
}

impl Ui {
    fn is_shown_end(&self, end: &crate::sketch::loose::End) -> bool {
        self.shown_end.as_ref().is_some_and(|(id, p)| *id == end.entity && *p == end.p)
    }
}

/// Whether the held keys turn snapping off. AltGr reads as Ctrl with Alt.
fn unsnapped(m: &Modifiers) -> bool {
    (m.control && !m.alt) || m.platform
}

fn preview_points(mut pv: Value, params: &std::collections::HashMap<String, f64>) -> Option<Vec<DVec2>> {
    if pv["type"] == "slot" {
        let mut pts = crate::sketch::polygon_points(&pv, params)?;
        pts.push(pts[0]);
        return Some(pts);
    }
    if pv["type"] == "polygon" {
        let n = pv["sides"].as_u64().unwrap_or(6) as usize;
        let (c, r, a) =
            (DVec2::new(pv["x"].as_f64()?, pv["y"].as_f64()?), pv["radius"].as_f64()?, pv["angle"].as_f64()?);
        let tau = std::f64::consts::TAU;
        return Some((0..=n).map(|k| c + DVec2::from_angle(a.to_radians() + k as f64 / n as f64 * tau) * r).collect());
    }
    pv["id"] = json!("_preview");
    crate::sketch::loose::polyline(crate::sketch::solve::resolve(&[pv], params).first()?)
}

/// The sketch commands, in the Sketch group.
pub fn install(viewport: &Entity<Viewport>, cx: &mut App) {
    let on = |id: &'static str, label: Label, f: fn(&mut Viewport, &mut Context<Viewport>), cx: &mut App| {
        let v = viewport.clone();
        commands::register(cx, id, label, Group::Sketch, move |_, cx| v.update(cx, f));
    };
    on("sketch", Label::Key("tool.sketch"), Viewport::begin_sketch, cx);
    on("sketch-xy", Label::With("sketch.command.on", &[("plane", "XY")]), |v, cx| v.new_sketch(json!("XY"), cx), cx);
    on("sketch-xz", Label::With("sketch.command.on", &[("plane", "XZ")]), |v, cx| v.new_sketch(json!("XZ"), cx), cx);
    on("sketch-yz", Label::With("sketch.command.on", &[("plane", "YZ")]), |v, cx| v.new_sketch(json!("YZ"), cx), cx);
    on("edit-sketch", Label::Key("sketch.command.edit"), Viewport::edit_last_sketch, cx);
    on("normal-to-sketch", Label::Key("sketchPalette.normalToSketch"), Viewport::sketch_look_at, cx);
    on("finish-sketch", Label::Key("command.finish"), Viewport::finish_sketch, cx);
    on("tie-loose-ends", Label::Key("tool.tieLooseEnds"), |v, cx| v.tie_loose_ends(None, cx), cx);
    on("next-open-end", Label::Key("sketch.openEnds.next"), Viewport::show_open_end, cx);
    on("sketch-extrude", Label::Key("sketch.command.finishExtrude"), |v, cx| v.sketch_extrude(false, cx), cx);
    on("sketch-revolve", Label::Key("sketch.command.finishRevolve"), |v, cx| v.sketch_extrude(true, cx), cx);
    let tools = [
        ("line", "tool.line", Tool::Line),
        ("rectangle", "tool.rectangle", Tool::Rectangle),
        ("circle", "tool.circle", Tool::Circle),
        ("arc", "tool.arc", Tool::Arc),
        ("polygon", "tool.polygon", Tool::Polygon),
        ("spline", "tool.spline", Tool::Spline),
        ("bspline", "tool.bspline", Tool::Bspline),
        ("point", "tool.point", Tool::Point),
        ("slot", "tool.slot", Tool::Slot),
        ("centerRectangle", "tool.centerRectangle", Tool::CenterRectangle),
        ("rectangle3", "tool.rectangle3", Tool::Rectangle3),
        ("circle2", "tool.circle2", Tool::Circle2),
        ("circle3", "tool.circle3", Tool::Circle3),
        ("ellipse", "tool.ellipse", Tool::Ellipse),
        ("dimension", "tool.dimension", Tool::Dimension),
        ("trim", "tool.trim", Tool::Trim),
        ("offset", "tool.offset", Tool::Offset),
        ("extend", "tool.extend", Tool::Extend),
        ("break", "tool.break", Tool::Break),
        ("fillet-sketch", "tool.fillet", Tool::Fillet),
        ("chamfer-sketch", "tool.chamfer", Tool::Chamfer),
        ("mirror-sketch", "tool.mirror", Tool::Mirror),
        ("move-sketch", "tool.moveRotate", Tool::Move),
        ("copy-sketch", "tool.copy", Tool::Copy),
        ("rotate-sketch", "tool.rotate", Tool::Rotate),
        ("scale-sketch", "tool.scale", Tool::Scale),
        ("patternRect", "tool.rectPattern", Tool::Pattern("patternRect")),
        ("patternCircular", "tool.circularPattern", Tool::Pattern("patternCircular")),
        ("boltCircle", "tool.boltCircle", Tool::Pattern("boltCircle")),
        ("hexHoles", "tool.hexHoles", Tool::Pattern("hexHoles")),
        ("honeycomb", "tool.honeycomb", Tool::Pattern("honeycomb")),
        ("gridHoles", "tool.gridHoles", Tool::Pattern("gridHoles")),
        ("project", "tool.project", Tool::Project),
        ("text", "tool.text", Tool::Text),
    ];
    for (id, label, tool) in tools {
        let v = viewport.clone();
        commands::register(cx, id, Label::Key(label), Group::Sketch, move |_, cx| {
            let keyed = commands::keyed();
            v.update(cx, |v, cx| {
                v.sketch_ui.typing = None;
                if v.sketch.is_none() {
                    if !v.sketch_ui.picking {
                        v.begin_sketch(cx);
                    }
                    if v.sketch.is_none() {
                        v.sketch_ui.armed = v.sketch_ui.picking.then_some(tool);
                        return;
                    }
                }
                v.sketch_do(cx, |e| e.arm_command(tool, keyed));
            })
        });
    }
    on(
        "construction",
        Label::Key("sketchPalette.toggle.construction"),
        |v, cx| v.sketch_do(cx, Editor::toggle_construction),
        cx,
    );
    for &kind in crate::sketch::rules::ONE_LINE.iter().chain(crate::sketch::rules::TWO_LINES) {
        let v = viewport.clone();
        commands::register(cx, kind, Label::Key(crate::sketch::rules::label(kind)), Group::Sketch, move |_, cx| {
            v.update(cx, |v, cx| {
                v.sketch_ui.typing = None;
                v.sketch_do(cx, |e| e.rule_key(kind))
            })
        });
    }
    for &kind in crate::sketch::picks::KINDS {
        let v = viewport.clone();
        commands::register(cx, kind, Label::Key(crate::sketch::picks::label(kind)), Group::Sketch, move |_, cx| {
            v.update(cx, |v, cx| {
                v.sketch_ui.typing = None;
                v.sketch_do(cx, |e| e.pick_key(kind))
            })
        });
    }
    on(
        "break-link",
        Label::With("sketch.menu.breakLink", &[("n", "1")]),
        |v, cx| v.sketch_do(cx, Editor::break_link),
        cx,
    );
}

#[cfg(test)]
#[path = "sketch_polish_tests.rs"]
mod polish_tests;

#[cfg(test)]
#[path = "sketch_finger_tests.rs"]
pub(super) mod finger_tests;

#[cfg(test)]
#[path = "sketch_point_pick_tests.rs"]
mod point_pick_tests;

#[cfg(test)]
#[path = "sketch_pattern_tests.rs"]
mod pattern_tests;

#[cfg(test)]
#[path = "sketch_typed_tests.rs"]
mod typed_tests;

#[cfg(test)]
#[path = "sketch_infer_tests.rs"]
mod infer_tests;

#[cfg(test)]
#[path = "sketch_pad_tests.rs"]
mod pad_tests;

#[cfg(test)]
#[path = "sketch_text_tests.rs"]
mod text_tests;
