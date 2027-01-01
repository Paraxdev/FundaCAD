//! Shaping a freeform body in the view: its points, edges and faces are picked and pulled on a surface drawn here, the
//! document takes each change once it is let go.

use std::collections::HashSet;
use std::sync::Arc;

use fundacad_client::Doc;
use fundacad_core::freeform::within_limit;
use fundacad_core::schema::Freeform;
use fundacad_freeform::{Cage, Problem, Refusal, P3};
use glam::{DVec3, Vec2, Vec3};
use gpui::{Context, EventEmitter, Hsla, Modifiers, MouseButton, MouseMoveEvent, Pixels, Point, Window};
use serde_json::{json, Value};

use super::area::{all_inside, drag_box, point_in, polyline_in, Mode, Rect};
use super::gizmo::freeform::Drag;
use super::gizmo::{to_segment, Handle};
use super::scene::Body;
use super::Viewport;
use crate::freeform::command::Command;
use crate::freeform::drawn::{self, Drawn, From, Offer};
use crate::freeform::start::{Form, Start};
use crate::freeform::{edge, Filter, Part, Pose, Sculpt};
use crate::i18n::{self, tr};
use crate::selection::Pick;
use crate::tools;

/// The step a new body was added as, for the shell to select in History.
pub struct FreeformMade(pub String);

impl EventEmitter<FreeformMade> for Viewport {}

const POINT_REACH: f32 = 9.0;
const EDGE_REACH: f32 = 6.0;
const POINT_R: f32 = 3.5;
/// Past this many points the ones behind the body are drawn too, looking each one up would hold the view up.
const MOST_HIDDEN: usize = 1500;
/// Past this many picked faces only the way they face says whether they are in sight.
const MOST_LIT: usize = 100;

struct Press {
    at: Point<Pixels>,
    part: Option<(Part, Vec3)>,
    add: bool,
    taps: bool,
}

pub(super) struct FreeformEdit {
    id: String,
    sculpt: Sculpt,
    origin: DVec3,
    /// How far a running pull slides the whole body.
    carry: DVec3,
    /// The document from before the edit, for Cancel.
    before: Doc,
    /// The shape a new body still is, until anything else is done to it.
    start: Option<Start>,
    /// The sketches it can start from, read once one is asked for.
    drawn: Option<Vec<Drawn>>,
    offer: Offer,
    /// `Viewport::win.changes` as last read.
    changes: u64,
    writing: bool,
    /// Something else changed the document meanwhile, which Cancel must not take back.
    foreign: bool,
    /// The build that has the last change.
    revision: Option<u64>,
    live: Option<Arc<Body>>,
    serial: u64,
    /// Counts what the card's numbers follow.
    ticks: u64,
    hover: Option<Part>,
    gizmo_hover: Option<Handle>,
    press: Option<Press>,
    drag: Option<Drag>,
    pulled: Option<Cage>,
    boxing: Option<(Vec2, Vec2, bool)>,
    distance: Option<f64>,
    hidden: Vec<bool>,
}

impl FreeformEdit {
    pub(super) fn drag(&self) -> Option<&Drag> {
        self.drag.as_ref()
    }

    pub(super) fn lone(&self) -> bool {
        self.sculpt.moved().len() < 2
    }

    fn redraw(&mut self) {
        self.live = None;
        self.ticks += 1;
    }

    /// The body as shown, `like` lending its id and looks.
    fn body(&mut self, like: &Body) -> Arc<Body> {
        let kept = self.live.take().filter(|l| l.id == like.id && l.name == like.name);
        let live = kept.unwrap_or_else(|| {
            self.serial += 1;
            let mut body = self.sculpt.body(like, &self.id, (self.origin + self.carry).to_array());
            body.etag = format!("live{}", self.serial);
            Arc::new(body)
        });
        self.live = Some(live.clone());
        live
    }
}

/// What the card shows.
pub struct FreeformView {
    pub id: String,
    pub start: Option<Start>,
    pub offer: Offer,
    pub filter: Filter,
    pub on_cage: bool,
    pub points: usize,
    pub edges: usize,
    pub faces: usize,
    pub middle: Option<[f64; 3]>,
    pub commands: Vec<(Command, bool)>,
    pub creased: bool,
    pub axes: Vec<usize>,
    pub closed: bool,
    pub surface: bool,
    pub operation: String,
    pub distance: f64,
    pub issue: Option<String>,
}

/// The last shape after Finish, held until the engine has built it so the one before does not flash up.
pub(super) struct Landing {
    revision: u64,
    id: String,
    live: Arc<Body>,
}

fn flat(p: Point<Pixels>) -> Vec2 {
    Vec2::new(p.x.as_f32(), p.y.as_f32())
}

/// Whether the step `id` made any of the body's faces, and whether it made them all.
fn owned(b: &Body, id: &str) -> (bool, bool) {
    let own = |o: &Option<String>| o.as_deref() == Some(id);
    (b.face_owners.iter().any(own), !b.face_owners.is_empty() && b.face_owners.iter().all(own))
}

fn read(doc: &Doc, id: &str) -> Option<Freeform> {
    let f = tools::feature(doc, id).filter(|f| is(f))?;
    serde_json::from_value(f.clone()).ok().filter(|f: &Freeform| within_limit(&f.faces))
}

pub fn is(f: &Value) -> bool {
    f.get("type").and_then(Value::as_str) == Some("freeform")
}

fn why(r: &Refusal) -> String {
    i18n::t(match r {
        Refusal::Unfit => "freeform.refused.unfit",
        Refusal::NothingLeft => "freeform.refused.nothingLeft",
        Refusal::UnlikeFaces => "freeform.refused.unlikeFaces",
        Refusal::Broken(p) => return broken(p),
    })
}

fn broken(p: &Problem) -> String {
    i18n::t(match p {
        Problem::CrowdedEdge { .. } => "freeform.refused.crowdedEdge",
        Problem::PinchedPoint { .. } => "freeform.refused.pinchedPoint",
        _ => "freeform.refused.unfit",
    })
}

const AXES: [&str; 3] = ["x", "y", "z"];

/// Writes the cage and what goes with it into the step, nothing else of it changes.
fn store(f: &mut Value, stored: &Freeform) {
    let Ok(new) = serde_json::to_value(stored) else { return };
    for key in ["origin", "points", "faces", "creases", "symmetry", "result", "operation"] {
        match (new.get(key), f.as_object_mut()) {
            (Some(v), Some(f)) if !v.is_null() => {
                f.insert(key.into(), v.clone());
            }
            (_, Some(f)) => {
                f.remove(key);
            }
            _ => {}
        }
    }
}

fn seed(start: &Start, cage: &Cage, center: P3) -> Value {
    let mut f = json!({"type": "freeform", "origin": [0, 0, 0], "points": [], "faces": []});
    if let Ok(mut stored) = serde_json::from_value::<Freeform>(json!({"id": "", "points": [], "faces": []})) {
        stored.set_cage(cage);
        stored.set_center(center);
        stored.result = start.open().then(|| "surface".to_string());
        store(&mut f, &stored);
    }
    f
}

impl Viewport {
    pub(super) fn freeform_edit(&self) -> Option<&FreeformEdit> {
        self.freeform.as_ref()
    }

    /// The step being shaped.
    pub fn freeform_step(&self) -> Option<&str> {
        self.freeform.as_ref().map(|e| e.id.as_str())
    }

    pub fn freeform_ticks(&self) -> u64 {
        self.freeform.as_ref().map_or(0, |e| e.ticks)
    }

    pub fn start_freeform(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        let doc = self.doc().ok_or_else(|| i18n::t("files.openDocumentFirst"))?.clone();
        let (picked, drawn) = self.freeform_picked(&doc).unzip();
        self.freeform_clear(cx)?;
        let sketches = drawn.as_deref().unwrap_or_default();
        let refused = picked.and_then(Result::err);
        let made = picked.and_then(Result::ok).map(|s| (s, s.cage(sketches)));
        let (refused, made) = match made {
            Some((_, Err(why))) => (Some(why), None),
            Some((s, Ok(made))) => (None, Some((s, made))),
            None => (refused, None),
        };
        let (start, (cage, center)) = match made {
            Some(made) => made,
            None => {
                let start = Start::new(Form::default());
                (start, start.cage(&[]).map_err(i18n::t)?)
            }
        };
        let offer = drawn::offer(&start, sketches);
        let (id, made) = tools::stamped(&doc, tools::Start { feature: seed(&start, &cage, center), need: Vec::new() });
        let mut shown = doc.clone();
        tools::insert(&mut shown, made.feature.clone())?;
        let label = tr!("step.label.add", step = crate::timeline::labels::name_of(&shown, &id));
        self.undo.hold();
        let added =
            self.edit_step(Some(start_key(&id)), Some(label), move |d| tools::insert(d, made.feature.clone()), cx);
        if let Err(e) = added.and_then(|r| self.freeform_open(&id, doc, Some(start), r)) {
            self.undo.release();
            return Err(e);
        }
        if let Some(e) = self.freeform.as_mut() {
            (e.drawn, e.offer) = (drawn, offer);
        }
        if start.form.drawn() {
            self.freeform_bring_in(cx);
        }
        if let Some(why) = refused {
            self.say(i18n::t(why), cx);
        }
        self.show_built();
        cx.emit(FreeformMade(id));
        cx.notify();
        Ok(())
    }

    /// What a new body starts as when an area or a sketch is selected, with every sketch of the document.
    fn freeform_picked(&self, doc: &Doc) -> Option<(Result<Start, &'static str>, Vec<Drawn>)> {
        let picks = &self.picking.selection.picks;
        picks.iter().find(|p| matches!(p, Pick::Area { .. } | Pick::Sketch { .. }))?;
        let all = drawn::all(doc);
        let from = picks.iter().find_map(|p| {
            let (id, point) = match p {
                Pick::Area { sketch, point } => (sketch, Some(*point)),
                Pick::Sketch { feature } => (feature, None),
                _ => return None,
            };
            let sketch = all.iter().position(|d| &d.id == id)?;
            let piece = point.and_then(|p| all[sketch].areas.iter().position(|a| a.holds(id, p)));
            Some(From { sketch, piece: piece.unwrap_or(0), axis: 0 })
        })?;
        let form = if all[from.sketch].areas.is_empty() { Form::Pipe } else { Form::Extrusion };
        Some((drawn::start(form, Some(from), &all), all))
    }

    /// Opens the step `id` for shaping, false when it is no freeform body.
    pub fn open_freeform_step(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let Some(doc) = self.doc().filter(|d| tools::feature(d, id).is_some_and(is)).cloned() else { return false };
        let opened = self.freeform_clear(cx).and_then(|()| {
            self.undo.hold();
            self.freeform_open(id, doc, None, None)
        });
        if let Err(e) = opened {
            self.undo.release();
            self.say(e, cx);
            return true;
        }
        self.show_built();
        cx.notify();
        true
    }

    fn freeform_clear(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        if self.freeform.is_some() {
            return Err(i18n::t("freeform.busy"));
        }
        if self.tool.is_some() || self.sketch.is_some() {
            return Err(i18n::t("ctx.busy"));
        }
        if self.push.is_some() {
            return Err(i18n::t("viewport.pushing"));
        }
        self.blend_before_step(cx);
        self.finish_key_aim(cx);
        self.end_plane_pick();
        self.end_pick_run();
        self.clear_selection(cx);
        self.select_light(None, cx);
        self.hover = None;
        self.picking.hover_edge = None;
        self.set_highlight(None, cx);
        Ok(())
    }

    fn freeform_open(
        &mut self,
        id: &str,
        before: Doc,
        start: Option<Start>,
        revision: Option<u64>,
    ) -> Result<(), String> {
        let stored = self.doc().and_then(|d| read(d, id)).ok_or_else(|| i18n::t("freeform.refused.tooLarge"))?;
        let sculpt = Sculpt::new(stored.cage(), &stored.mirrored()).map_err(|p| broken(&p))?;
        self.freeform_landing = None;
        self.freeform = Some(FreeformEdit {
            id: id.into(),
            sculpt,
            origin: DVec3::from(stored.center()),
            carry: DVec3::ZERO,
            before,
            start,
            drawn: None,
            offer: Offer::default(),
            changes: self.win.changes,
            writing: false,
            foreign: false,
            revision,
            live: None,
            serial: 0,
            ticks: 1,
            hover: None,
            gizmo_hover: None,
            press: None,
            drag: None,
            pulled: None,
            boxing: None,
            distance: None,
            hidden: Vec::new(),
        });
        Ok(())
    }

    /// Reads the cage again after an undo or a change made elsewhere, ending the edit when its step is gone.
    fn freeform_follow(&mut self) {
        let now = self.win.changes;
        let Some(e) = self.freeform.as_ref().filter(|e| e.changes != now && !e.writing) else { return };
        let stored = self.session.as_ref().and_then(|s| read(&s.doc, &e.id));
        let Some(e) = self.freeform.as_mut() else { return };
        e.changes = now;
        let read = stored.is_some_and(|f| {
            let cage = f.cage();
            if cage != *e.sculpt.cage() {
                e.start = None;
            }
            e.origin = DVec3::from(f.center());
            e.sculpt.reread(cage, &f.mirrored()).is_ok()
        });
        if !read {
            self.undo.release();
            self.freeform = None;
            return;
        }
        (e.drag, e.pulled, e.press, e.hover, e.carry) = (None, None, None, None, DVec3::ZERO);
        e.redraw();
    }

    /// Marks an edit no button of the card made.
    pub(super) fn freeform_edited(&mut self) {
        if let Some(e) = self.freeform.as_mut().filter(|e| !e.writing) {
            e.foreign = true;
        }
    }

    /// Puts the shape as drawn here in place of the one the engine built.
    pub(super) fn freeform_show(&mut self, bodies: &mut Vec<Arc<Body>>) {
        self.freeform_follow();
        if let Some(l) = &self.freeform_landing {
            stand_in(bodies, &l.id, l.live.clone());
        }
        let alone = self.freeform_alone();
        let Some(e) = self.freeform.as_mut() else { return };
        if alone {
            let like = self.built.iter().find(|b| owned(b, &e.id).1).cloned();
            let like = like.unwrap_or_else(|| {
                Arc::new(Body { id: format!("{}-live", e.id), name: i18n::t("tool.freeform"), ..Body::default() })
            });
            let live = e.body(&like);
            stand_in(bodies, &e.id, live);
        } else if e.drag.is_some() {
            bodies.push(e.body(&Body { id: format!("{}-live", e.id), ..Body::default() }));
        }
    }

    pub(super) fn freeform_built(&mut self, revision: u64) {
        self.freeform_landing.take_if(|l| revision >= l.revision);
    }

    fn freeform_operation(&self) -> String {
        let f = self.freeform.as_ref().zip(self.doc()).and_then(|(e, d)| tools::feature(d, &e.id));
        f.and_then(|f| f.get("operation")?.as_str()).unwrap_or("new").to_string()
    }

    /// Whether the shape is a body by itself. A later step may have changed that body, or joined it to another, then
    /// what the engine built is what shows.
    fn freeform_alone(&self) -> bool {
        let Some(e) = self.freeform.as_ref() else { return false };
        let of: Vec<_> = self.built.iter().map(|b| owned(b, &e.id)).collect();
        self.freeform_operation() == "new" && (of.iter().any(|o| o.1) || !of.iter().any(|o| o.0))
    }

    pub fn freeform_view(&self) -> Option<FreeformView> {
        let e = self.freeform.as_ref()?;
        let f = tools::feature(self.doc()?, &e.id)?;
        let s = &e.sculpt;
        let issue = self.issues.iter().find(|i| i.feature_id == e.id && !i.note).map(|i| i.message.clone());
        Some(FreeformView {
            id: e.id.clone(),
            start: e.start,
            offer: e.offer.clone(),
            filter: s.filter,
            on_cage: s.on_cage,
            points: s.picked_points().len(),
            edges: s.picked_edges().len(),
            faces: s.picked_faces().len(),
            middle: s.center().map(|c| (c + e.origin + e.carry).to_array()),
            commands: Command::ALL.map(|c| (c, s.ready(c))).to_vec(),
            creased: s.creased(),
            axes: s.axes().to_vec(),
            closed: s.cage().is_closed(),
            surface: f.get("result").and_then(Value::as_str) == Some("surface"),
            operation: self.freeform_operation(),
            distance: self.freeform_distance(),
            issue,
        })
    }

    /// What Extrude and Thicken go by: what was typed, else a round step that suits what is picked.
    fn freeform_distance(&self) -> f64 {
        let Some(e) = self.freeform.as_ref() else { return 1.0 };
        e.distance.unwrap_or_else(|| super::gizmo::feel::nice_step(e.sculpt.usual_distance().max(1e-3)))
    }

    pub(super) fn freeform_prompt(&self) -> Option<String> {
        let e = self.freeform.as_ref()?;
        Some(i18n::t(match (e.sculpt.picks.is_empty(), crate::ui::touch_prompt()) {
            (true, false) => "freeform.prompt.pick",
            (true, true) => "freeform.prompt.pick.touch",
            (false, false) => "freeform.prompt.pull",
            (false, true) => "freeform.prompt.pull.touch",
        }))
    }

    /// Takes a new cage into the document as one undo step. `picks` are what is picked on it.
    fn freeform_write(
        &mut self,
        cage: &Cage,
        axes: &[usize],
        picks: Option<Vec<Part>>,
        what: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let key = self.freeform.as_ref().and_then(|e| e.start.map(|_| start_key(&e.id)));
        let starting = picks.is_none() && key.is_some() && what == START;
        let Some(e) = self.freeform.as_mut() else { return Ok(()) };
        let Some(mut stored) = self.session.as_ref().and_then(|s| read(&s.doc, &e.id)) else { return Ok(()) };
        stored.set_cage(cage);
        if starting {
            stored.set_center(e.origin.to_array());
        }
        let cage = stored.cage();
        let (was, is) = (e.sculpt.cage().is_closed(), cage.is_closed());
        if was != is {
            stored.result = (!is).then(|| "surface".to_string());
        }
        if !is {
            stored.operation = None;
        }
        e.sculpt.reread(cage, axes).map_err(|p| broken(&p))?;
        let kept = e.sculpt.axes();
        stored.symmetry = (!kept.is_empty()).then(|| kept.iter().map(|a| AXES[*a].to_string()).collect());
        if let Some(p) = picks {
            e.sculpt.picks = p;
        }
        if !starting {
            e.start = None;
        }
        e.redraw();
        let key = key.filter(|_| starting);
        self.freeform_put(move |f| store(f, &stored), what, key, cx)
    }

    /// Slides the whole body by its origin.
    fn freeform_carry(&mut self, by: DVec3, cx: &mut Context<Self>) -> Result<(), String> {
        let Some(e) = self.freeform.as_mut() else { return Ok(()) };
        let Some(mut stored) = self.session.as_ref().and_then(|s| read(&s.doc, &e.id)) else { return Ok(()) };
        stored.set_center((e.origin + by).to_array());
        (e.origin, e.carry, e.start) = (DVec3::from(stored.center()), DVec3::ZERO, None);
        e.redraw();
        self.freeform_put(move |f| store(f, &stored), "freeform.pull", None, cx)
    }

    /// Changes the step from the card or the view.
    fn freeform_put(
        &mut self,
        change: impl Fn(&mut Value) + Send + Sync + 'static,
        what: &str,
        key: Option<String>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let Some(e) = self.freeform.as_mut() else { return Ok(()) };
        let id = e.id.clone();
        e.writing = true;
        let name = self.doc().map(|d| crate::timeline::labels::name_of(d, &id)).unwrap_or_default();
        let label = tr!("sketch.name.of", label = i18n::t(what), subject = name);
        let set = move |d: &mut Doc| {
            let mut f = tools::feature(d, &id).cloned().ok_or("the step is gone")?;
            change(&mut f);
            tools::replace(d, &id, f)
        };
        let done = self.edit_step(key, Some(label), set, cx);
        let changes = self.win.changes;
        if let Some(e) = self.freeform.as_mut() {
            e.writing = false;
            match &done {
                Ok(r) => {
                    e.changes = changes;
                    e.revision = r.or(e.revision);
                }
                // What the document kept is read back.
                Err(_) => e.changes = changes.wrapping_sub(1),
            }
        }
        if done.is_err() {
            self.show_built();
        }
        done.map(|_| ())
    }

    fn freeform_try(&mut self, done: Result<(), String>, cx: &mut Context<Self>) {
        if let Err(e) = done {
            self.say(e, cx);
        }
        cx.notify();
    }

    /// Starts over as another shape, one from a sketch keeps to the sketch and the area it was on.
    pub fn freeform_start_form(&mut self, form: Form, cx: &mut Context<Self>) {
        let Some(was) = self.freeform.as_ref().and_then(|e| e.start) else { return };
        if !form.drawn() {
            return self.freeform_start_as(Start::new(form), cx);
        }
        let sketches = self.doc().map(drawn::all).unwrap_or_default();
        let wish = was.form.drawn().then_some(From { axis: 0, ..was.from });
        match drawn::start(form, wish, &sketches) {
            Ok(start) => {
                if let Some(e) = self.freeform.as_mut() {
                    e.drawn = Some(sketches);
                }
                self.freeform_start_as(start, cx);
                self.freeform_bring_in(cx);
            }
            Err(why) => self.freeform_try(Err(i18n::t(why)), cx),
        }
    }

    /// Frames the body when a part of it is out of the view.
    fn freeform_bring_in(&mut self, cx: &mut Context<Self>) {
        let Some(e) = &self.freeform else { return };
        let all: Vec<_> = e.sculpt.cage().points.iter().map(|p| self.freeform_world(*p)).collect();
        let on_screen = self.projector();
        if all.iter().all(|p| on_screen(*p).is_some_and(|at| self.win.bounds.contains(&at))) {
            return;
        }
        let none = (glam::Vec3::MAX, glam::Vec3::MIN);
        let around = all.iter().fold(none, |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        let to = self.framing(self.win.camera.clone(), around);
        self.fly_to(to, cx);
    }

    /// The same shape from another sketch, area or axis.
    pub fn freeform_start_from(&mut self, mut from: From, cx: &mut Context<Self>) {
        let Some((start, e)) = self.freeform.as_ref().and_then(|e| Some((e.start?, e))) else { return };
        if from.sketch != start.from.sketch {
            let sketch = e.drawn.as_deref().and_then(|d| d.get(from.sketch));
            from.piece = sketch.map_or(0, |d| drawn::piece(start.form, d));
        }
        self.freeform_start_as(Start { from, counts: [0, start.counts[1], start.counts[2]], ..start }, cx);
        self.freeform_bring_in(cx);
    }

    pub fn freeform_start_as(&mut self, start: Start, cx: &mut Context<Self>) {
        let Some(e) = self.freeform.as_mut().filter(|e| e.start.is_some()) else { return };
        let sketches = e.drawn.as_deref().unwrap_or_default();
        let start = if start.form.drawn() { drawn::with(start, start.from, sketches) } else { Ok(start) };
        let made = start.and_then(|s| Ok((s, s.cage(sketches)?, drawn::offer(&s, sketches))));
        let (start, (cage, center), offer) = match made {
            Ok(m) => m,
            Err(why) => return self.freeform_try(Err(i18n::t(why)), cx),
        };
        let was = (e.start.replace(start), e.origin, std::mem::replace(&mut e.offer, offer));
        e.origin = DVec3::from(center);
        e.sculpt.picks.clear();
        let done = self.freeform_write(&cage, &[], None, START, cx);
        if done.is_err() {
            if let Some(e) = self.freeform.as_mut() {
                (e.start, e.origin, e.offer) = was;
            }
        }
        self.freeform_try(done, cx);
    }

    pub fn freeform_run(&mut self, c: Command, cx: &mut Context<Self>) {
        let distance = self.freeform_distance();
        let Some(e) = self.freeform.as_ref().filter(|e| e.drag.is_none() && e.sculpt.ready(c)) else { return };
        let axes = e.sculpt.axes().to_vec();
        let what = if e.sculpt.creased() && c == Command::Crease { "freeform.cmd.smooth" } else { c.label() };
        let done = e.sculpt.run(c, distance).map_err(|r| why(&r));
        let done = done.and_then(|(cage, picks)| self.freeform_write(&cage, &axes, Some(picks), what, cx));
        self.freeform_try(done, cx);
    }

    pub fn freeform_mirror(&mut self, axis: usize, on: bool, cx: &mut Context<Self>) {
        let Some(e) = self.freeform.as_ref() else { return };
        let done = e.sculpt.mirrored(axis, on).map_err(|r| why(&r));
        let done = done.and_then(|(cage, axes)| self.freeform_write(&cage, &axes, None, "freeform.symmetry", cx));
        self.freeform_try(done, cx);
    }

    pub fn freeform_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        let Some(e) = self.freeform.as_mut() else { return };
        e.sculpt.filter = filter;
        e.sculpt.picks.retain(|p| filter.takes(kind(p)));
        (e.hover, e.ticks) = (None, e.ticks + 1);
        cx.notify();
    }

    pub fn freeform_on_cage(&mut self, on: bool, cx: &mut Context<Self>) {
        let Some(e) = self.freeform.as_mut() else { return };
        e.sculpt.on_cage = on;
        (e.hover, e.ticks) = (None, e.ticks + 1);
        cx.notify();
    }

    pub fn freeform_set_surface(&mut self, on: bool, cx: &mut Context<Self>) {
        let set = move |f: &mut Value| {
            let Some(f) = f.as_object_mut() else { return };
            f.remove("result");
            if on {
                f.insert("result".into(), json!("surface"));
                f.remove("operation");
            }
        };
        let done = self.freeform_put(set, "freeform.result", None, cx);
        self.freeform_try(done, cx);
    }

    pub fn freeform_set_operation(&mut self, op: &str, cx: &mut Context<Self>) {
        let op = op.to_string();
        let set = move |f: &mut Value| f["operation"] = json!(op);
        let done = self.freeform_put(set, "field.operation", None, cx);
        self.freeform_try(done, cx);
    }

    pub fn freeform_set_distance(&mut self, v: f64, cx: &mut Context<Self>) {
        if let Some(e) = self.freeform.as_mut() {
            (e.distance, e.ticks) = (Some(v), e.ticks + 1);
        }
        cx.notify();
    }

    /// Brings the middle of what is picked to `v` along `axis`.
    pub fn freeform_place(&mut self, axis: usize, v: f64, cx: &mut Context<Self>) -> Result<(), String> {
        let Some(e) = self.freeform.as_ref() else { return Ok(()) };
        let Some(middle) = e.sculpt.center() else { return Ok(()) };
        let mut pose = Pose::still(middle);
        pose.shift[axis] = v - middle[axis] - e.origin[axis];
        if let Some(by) = e.sculpt.carried(&pose) {
            return self.freeform_carry(by, cx);
        }
        let axes = e.sculpt.axes().to_vec();
        let cage = e.sculpt.posed(&pose).map_err(|r| why(&r))?;
        self.freeform_write(&cage, &axes, None, "freeform.pull", cx)
    }

    /// Ends the edit and keeps the shape.
    pub fn freeform_finish(&mut self, cx: &mut Context<Self>) -> bool {
        self.freeform_drop_drag();
        let alone = self.freeform_alone();
        let Some(mut e) = self.freeform.take() else { return false };
        self.undo.release();
        let waits = e.revision.filter(|r| self.build_seen.built.is_none_or(|b| b < *r));
        if let (Some(revision), Some(live), true) = (waits, e.live.take(), alone) {
            self.freeform_landing = Some(Landing { revision, id: e.id, live });
        }
        self.show_built();
        cx.notify();
        true
    }

    /// Ends the edit and takes back all it did, the body too when it was made in it.
    pub fn freeform_cancel(&mut self, cx: &mut Context<Self>) -> bool {
        self.freeform_drop_drag();
        let Some(e) = self.freeform.take() else { return false };
        let kept = tools::feature(&e.before, &e.id).cloned();
        if e.foreign {
            self.undo.release();
            let (id, label) = (e.id.clone(), i18n::t("common.cancel"));
            let back = move |d: &mut Doc| match kept.clone() {
                Some(f) => tools::replace(d, &id, f),
                None => {
                    if let Some(all) = d.get_mut("features").and_then(Value::as_array_mut) {
                        all.retain(|f| f.get("id").and_then(Value::as_str) != Some(id.as_str()));
                    }
                    Ok(())
                }
            };
            if let Err(why) = self.edit_step(None, Some(label), back, cx) {
                self.say(why, cx);
            }
        } else {
            self.undo.rewind();
            self.undo.release();
            let before = e.before;
            if self.doc() != Some(&before) {
                let back = self.session.as_mut().map(|s| {
                    s.edit(move |d| {
                        d.clone_from(&before);
                        Ok(())
                    })
                });
                if let Some(Err(why)) = back {
                    log::info!("the canceled freeform body did not go back: {why}");
                }
                self.win.changes += 1;
            }
        }
        self.show_built();
        cx.notify();
        true
    }

    fn freeform_drop_drag(&mut self) -> bool {
        let Some(e) = self.freeform.as_mut() else { return false };
        let held = e.drag.take().is_some() | e.boxing.take().is_some();
        (e.press, e.pulled, e.carry) = (None, None, DVec3::ZERO);
        if held {
            e.sculpt.draw(None);
            e.redraw();
        }
        held
    }

    /// Something of the cage follows the pointer.
    pub(super) fn freeform_pulled(&self) -> bool {
        self.freeform.as_ref().is_some_and(|e| e.drag.is_some() || e.boxing.is_some())
    }

    /// Lets go of what is dragged for an undo pressed meanwhile, true when something was held.
    pub(super) fn freeform_held(&mut self, cx: &mut Context<Self>) -> bool {
        let held = self.freeform_drop_drag();
        if held {
            self.show_built();
            cx.notify();
        }
        held
    }

    pub(super) fn freeform_escape(&mut self, cx: &mut Context<Self>) -> bool {
        if self.freeform_held(cx) {
            return true;
        }
        let Some(e) = self.freeform.as_mut() else { return false };
        if !e.sculpt.picks.is_empty() {
            e.sculpt.picks.clear();
            e.ticks += 1;
            cx.notify();
            return true;
        }
        if e.start.is_some() {
            return self.freeform_cancel(cx);
        }
        self.freeform_finish(cx)
    }

    pub(super) fn freeform_delete(&mut self, cx: &mut Context<Self>) -> bool {
        self.freeform_run(Command::Delete, cx);
        self.freeform.is_some()
    }

    pub fn freeform_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        match key {
            "enter" => self.freeform_finish(cx),
            "delete" | "backspace" => self.freeform_delete(cx),
            _ => false,
        }
    }

    pub fn freeform_pick_all(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(e) = self.freeform.as_mut() else { return false };
        e.sculpt.pick_all();
        e.ticks += 1;
        cx.notify();
        true
    }

    pub fn freeform_pick_named(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(e) = self.freeform.as_mut() else { return };
        let Some((what, n)) = name.split_at_checked(1).and_then(|(w, n)| Some((w, n.parse::<usize>().ok()?))) else {
            return;
        };
        let part = match what {
            "p" if n < e.sculpt.handles().len() => Part::Point(n as u32),
            "e" if n < e.sculpt.edges.len() => Part::Edge(e.sculpt.edges[n]),
            "f" if n < e.sculpt.cage().faces.len() => Part::Face(n as u32),
            _ => return,
        };
        e.sculpt.pick(Some(part), true);
        e.ticks += 1;
        cx.notify();
    }

    /// The middle of what is picked in the world and in the body, and how far it reaches, as it rests.
    pub(super) fn freeform_middle(&self) -> Option<(DVec3, DVec3, DVec3)> {
        let e = self.freeform.as_ref()?;
        if let Some(d) = &e.drag {
            return Some((d.at, d.pose.about, DVec3::ZERO));
        }
        let (lo, hi) = e.sculpt.extent()?;
        let middle = (lo + hi) / 2.0;
        Some((middle + e.origin, middle, hi - lo))
    }

    /// The middle of what is picked, of the whole body while nothing is.
    pub(super) fn freeform_focus(&self) -> Option<Vec3> {
        if let Some((at, ..)) = self.freeform_middle() {
            return Some(at.as_vec3());
        }
        let handles = self.freeform.as_ref()?.sculpt.handles();
        let (lo, hi) = super::scene::span(handles.iter().map(|p| DVec3::from(*p).as_vec3()))?;
        Some(self.freeform_world(((lo + hi) / 2.0).as_dvec3().to_array()))
    }

    fn freeform_world(&self, p: P3) -> Vec3 {
        self.freeform.as_ref().map_or(Vec3::ZERO, |e| (DVec3::from(p) + e.origin + e.carry).as_vec3())
    }

    /// Whether what lies at `p` can be picked. A cut lies in the model, so nothing of it is ever covered.
    fn freeform_in_sight(&self, p: Vec3) -> bool {
        matches!(self.freeform_operation().as_str(), "cut" | "intersect") || !self.hidden_by_model(p)
    }

    /// The part under the pointer and the place pressed on it: a point before an edge before a face.
    fn freeform_part_at(&self, position: Point<Pixels>, wider: f32) -> Option<(Part, Vec3)> {
        let s = &self.freeform.as_ref()?.sculpt;
        let (to, at) = (self.projector(), flat(position));
        let nearest = |mut found: Vec<(f32, Part, Vec3)>| {
            found.sort_by(|a, b| {
                let depth = |v: Vec3| self.win.camera.depth(v);
                a.0.total_cmp(&b.0).then(depth(a.2).total_cmp(&depth(b.2)))
            });
            found.into_iter().find(|(_, _, w)| self.freeform_in_sight(*w)).map(|(_, p, w)| (p, w))
        };
        if s.filter.takes(Filter::Points) {
            let near = s.handles().iter().enumerate().filter_map(|(k, p)| {
                let w = self.freeform_world(*p);
                let d = flat(to(w)?).distance(at);
                (d <= POINT_REACH * wider).then_some((d, Part::Point(k as u32), w))
            });
            if let Some(hit) = nearest(near.collect()) {
                return Some(hit);
            }
        }
        if s.filter.takes(Filter::Edges) {
            let near = (0..s.edges.len()).filter_map(|i| {
                let line: Vec<Vec3> = s.line(i).into_iter().map(|p| self.freeform_world(p)).collect();
                let on: Vec<Vec2> = line.iter().map(|w| to(*w).map(flat)).collect::<Option<_>>()?;
                let (d, k) = on
                    .windows(2)
                    .enumerate()
                    .map(|(k, w)| (to_segment(at, w[0], w[1]), k))
                    .min_by(|a, b| a.0.total_cmp(&b.0))?;
                let (a, b) = (on[k], on[k + 1]);
                let t = ((at - a).dot(b - a) / (b - a).length_squared().max(1e-6)).clamp(0.0, 1.0);
                (d <= EDGE_REACH * wider).then(|| (d, Part::Edge(s.edges[i]), line[k].lerp(line[k + 1], t)))
            });
            if let Some(hit) = nearest(near.collect()) {
                return Some(hit);
            }
        }
        if !s.filter.takes(Filter::Faces) {
            return None;
        }
        let (o, d) = self.ray_at(position);
        let place = |k: u32| self.freeform_world(s.skin.positions[k as usize]);
        let hit = s.skin.triangles.iter().zip(&s.skin.faces).filter_map(|(t, f)| {
            let along = super::pick::intersect(o, d, place(t[0]), place(t[1]), place(t[2]))?.0;
            Some((along, *f))
        });
        let (along, f) = hit.min_by(|a, b| a.0.total_cmp(&b.0))?;
        let w = o + d * along;
        self.freeform_in_sight(w).then_some((Part::Face(f), w))
    }

    pub(super) fn freeform_press(&mut self, position: Point<Pixels>, mods: &Modifiers, cx: &mut Context<Self>) -> bool {
        if self.freeform.is_none() {
            return false;
        }
        let touch = self.touched == Some(position) || gpui::last_pointer() == gpui::PointerKind::Touch;
        let add = mods.shift || mods.control || mods.platform;
        // A finger has no key to hold, so what it taps adds up. Empty space lets go.
        let taps = add || touch;
        let handle = (!add).then(|| self.freeform_handle_at(position)).flatten();
        let drag = handle.and_then(|h| self.freeform_grab(h, position, None));
        let part = match drag {
            Some(_) => None,
            None => self.freeform_part_at(position, if touch { 2.0 } else { 1.0 }),
        };
        if let Some(e) = self.freeform.as_mut() {
            e.press = drag.is_none().then_some(Press { at: position, part, add, taps });
            e.drag = drag;
        }
        cx.notify();
        true
    }

    /// False while the view is turned or panned, so navigation keeps its own handling.
    pub(super) fn freeform_move(&mut self, m: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        let Some(e) = self.freeform.as_ref() else { return false };
        if self.nav.is_some() || m.pressed_button.is_some_and(|b| b != MouseButton::Left) {
            return false;
        }
        if e.drag.is_some() || e.boxing.is_some() || e.press.is_some() {
            if m.pressed_button.is_none() {
                self.freeform_release(cx);
                return true;
            }
            self.freeform_pull(m, cx);
            return true;
        }
        let handle = self.freeform_handle_at(m.position);
        let part = handle.is_none().then(|| self.freeform_part_at(m.position, 1.0)).flatten().map(|(p, _)| p);
        if let Some(e) = self.freeform.as_mut().filter(|e| (e.gizmo_hover, e.hover) != (handle, part)) {
            (e.gizmo_hover, e.hover) = (handle, part);
            cx.notify();
        }
        true
    }

    fn freeform_pull(&mut self, m: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(e) = self.freeform.as_mut() else { return };
        if let Some(b) = &mut e.boxing {
            b.1 = flat(m.position);
            return cx.notify();
        }
        if let Some(Press { at, part, add, .. }) = e.press.take_if(|p| Self::dragged(p.at, m.position)) {
            // A finger turns the view from anywhere but what is picked.
            let finger = self.touched == Some(at);
            let held = |p: &Part| !finger || e.sculpt.picks.contains(p);
            let Some((part, on)) = part.filter(|(p, _)| !add && held(p)) else {
                if finger {
                    return self.touch_orbit(at, m, cx);
                }
                e.boxing = Some((flat(at), flat(m.position), add));
                return cx.notify();
            };
            if !e.sculpt.picks.contains(&part) {
                e.sculpt.pick(Some(part), false);
            }
            let drag = self.freeform_grab(Handle::Free, at, Some(on));
            if let Some(e) = self.freeform.as_mut() {
                e.drag = drag;
            }
        }
        let Some(e) = self.freeform.as_ref() else { return };
        let Some(next) = e.drag.as_ref().and_then(|d| self.freeform_dragged(d, m.position, &m.modifiers)) else {
            return;
        };
        if let Some(by) = e.sculpt.carried(&next.pose) {
            let Some(e) = self.freeform.as_mut() else { return };
            if e.carry != by {
                e.carry = by;
                e.redraw();
            }
            e.drag = Some(next);
            self.show_built();
            return cx.notify();
        }
        let same = e.pulled.is_some() && e.drag.as_ref().is_some_and(|d| d.pose == next.pose);
        let cage = (!same).then(|| e.sculpt.posed(&next.pose));
        let Some(e) = self.freeform.as_mut() else { return };
        e.drag = Some(next);
        match cage {
            Some(Ok(cage)) => {
                e.sculpt.draw(Some(&cage.points));
                e.pulled = Some(cage);
                e.redraw();
                self.show_built();
            }
            Some(Err(r)) => self.say(why(&r), cx),
            None => {}
        }
        cx.notify();
    }

    pub(super) fn freeform_release(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(e) = self.freeform.as_mut() else { return false };
        if let Some((from, to, add)) = e.boxing.take() {
            self.freeform_boxed(from, to, add);
        } else if let Some(d) = e.drag.take() {
            let axes = e.sculpt.axes().to_vec();
            let carry = e.carry;
            if carry != DVec3::ZERO {
                let done = self.freeform_carry(carry, cx);
                self.freeform_try(done, cx);
                return true;
            }
            match e.pulled.take().filter(|_| !d.pose.is_still()) {
                Some(cage) => {
                    let done = self.freeform_write(&cage, &axes, None, "freeform.pull", cx);
                    self.freeform_try(done, cx);
                }
                None => {
                    e.sculpt.draw(None);
                    e.redraw();
                    self.show_built();
                }
            }
        } else if let Some(p) = e.press.take() {
            e.sculpt.pick(p.part.map(|(p, _)| p), if p.part.is_some() { p.taps } else { p.add });
            e.ticks += 1;
        }
        cx.notify();
        true
    }

    fn freeform_boxed(&mut self, from: Vec2, to: Vec2, add: bool) {
        let Some(e) = self.freeform.as_ref() else { return };
        let (rect, mode) = drag_box(from, to);
        let project = self.projector();
        let on = |line: Vec<P3>| -> Option<Vec<Vec2>> {
            line.into_iter().map(|p| project(self.freeform_world(p)).map(flat)).collect()
        };
        let s = &e.sculpt;
        let found = boxed(s, &rect, mode, on);
        let Some(e) = self.freeform.as_mut() else { return };
        if !add {
            e.sculpt.picks.clear();
        }
        let known: HashSet<Part> = e.sculpt.picks.iter().copied().collect();
        e.sculpt.picks.extend(found.into_iter().filter(|p| !known.contains(p)));
        e.ticks += 1;
    }

    pub(super) fn freeform_left(&mut self, cx: &mut Context<Self>) {
        if let Some(e) = self.freeform.as_mut() {
            if e.hover.take().is_some() | e.gizmo_hover.take().is_some() {
                cx.notify();
            }
        }
    }

    pub(super) fn paint_freeform(&mut self, [accent, hover, bg]: [Hsla; 3], window: &mut Window) {
        let Some(e) = self.freeform.as_ref() else { return };
        if e.drag.is_none() {
            let count = e.sculpt.handles().len();
            let shown = e.sculpt.filter.takes(Filter::Points) && count <= MOST_HIDDEN;
            let hidden = match shown {
                true => e.sculpt.handles().iter().map(|p| !self.freeform_in_sight(self.freeform_world(*p))).collect(),
                false => Vec::new(),
            };
            if let Some(e) = self.freeform.as_mut() {
                e.hidden = hidden;
            }
        }
        let Some(e) = self.freeform.as_ref() else { return };
        let s = &e.sculpt;
        let to = self.projector();
        let on =
            |line: &[P3]| -> Option<Vec<Vec2>> { line.iter().map(|p| to(self.freeform_world(*p)).map(flat)).collect() };
        let line = |window: &mut Window, i: usize, width: f32, color: Hsla| {
            if let Some(pts) = on(&s.line(i)) {
                super::key_aim::stroke(window, &pts, width, color);
            }
        };
        if s.on_cage || !self.freeform_alone() {
            for i in 0..s.edges.len() {
                line(window, i, 1.0, accent.opacity(0.45));
            }
        }
        let hot = if e.drag.is_some() { None } else { e.hover };
        let picked: HashSet<Part> = s.picks.iter().copied().collect();
        let exact = s.picks.len() <= MOST_LIT;
        let lit = s.picks.iter().map(|p| (*p, accent)).chain(hot.map(|p| (p, hover)));
        for (part, color) in lit {
            match part {
                Part::Face(f) => {
                    let Some(mut pts) = on(&s.outline(f)).filter(|p| p.len() > 2) else { continue };
                    if self.freeform_face_in_sight(f, exact) {
                        super::gizmo::freeform::fill(window, &pts, color.opacity(0.28));
                    }
                    pts.push(pts[0]);
                    super::key_aim::stroke(window, &pts, 1.5, color);
                }
                Part::Edge([a, b]) => {
                    if let Some(i) = s.edge_at(edge(a, b)) {
                        line(window, i, 3.0, color);
                    }
                }
                Part::Point(_) => {}
            }
        }
        if s.filter.takes(Filter::Points) {
            // A black dot off the body would be lost on a dark background.
            let rim = if bg.l < 0.5 { gpui::white().opacity(0.6) } else { bg.opacity(0.9) };
            for (k, p) in s.handles().iter().enumerate() {
                let part = Part::Point(k as u32);
                let (picked, hovered) = (picked.contains(&part), hot == Some(part));
                if e.hidden.get(k).copied().unwrap_or(false) && !picked {
                    continue;
                }
                let Some(at) = to(self.freeform_world(*p)).map(flat) else { continue };
                let (r, color) = match (picked, hovered) {
                    (true, _) => (POINT_R + 1.0, accent),
                    (_, true) => (POINT_R + 1.0, hover),
                    _ => (POINT_R, gpui::black().opacity(0.85)),
                };
                super::point_pick::dot(window, at, r + 1.2, rim);
                super::point_pick::dot(window, at, r, color);
            }
        }
        self.paint_freeform_gizmo(e.gizmo_hover, window);
        if let Some((from, now, _)) = e.boxing {
            super::area::paint_box(drag_box(from, now), Point::default(), accent, window);
        }
    }

    fn freeform_face_in_sight(&self, face: u32, exact: bool) -> bool {
        let Some(e) = self.freeform.as_ref() else { return false };
        if e.drag.is_some() {
            return true;
        }
        let Some(corners) = e.sculpt.middle(face) else { return false };
        let [a, b, c] = corners.map(|p| self.freeform_world(p));
        if exact {
            return self.freeform_in_sight((a + b + c) / 3.0);
        }
        (b - a).cross(c - a).dot(self.facing()) >= 0.0
    }
}

const START: &str = "freeform.shape";

fn start_key(id: &str) -> String {
    format!("freeform:{id}:start")
}

fn kind(p: &Part) -> Filter {
    match p {
        Part::Point(_) => Filter::Points,
        Part::Edge(_) => Filter::Edges,
        Part::Face(_) => Filter::Faces,
    }
}

/// Puts `live` in the place of the body the step `id` made. One it shares with other steps stays as it was built.
fn stand_in(bodies: &mut Vec<Arc<Body>>, id: &str, live: Arc<Body>) {
    match bodies.iter().position(|b| owned(b, id).1) {
        Some(i) => bodies[i] = live,
        None if bodies.iter().any(|b| owned(b, id).0) => {}
        None => bodies.push(live),
    }
}

/// What a box takes: points when any kind may be picked, since they carry the rest along.
fn boxed(s: &Sculpt, rect: &Rect, mode: Mode, on: impl Fn(Vec<P3>) -> Option<Vec<Vec2>>) -> Vec<Part> {
    match s.filter {
        Filter::All | Filter::Points => (0..s.handles().len())
            .filter(|k| on(vec![s.handles()[*k]]).is_some_and(|p| point_in(p[0], rect)))
            .map(|k| Part::Point(k as u32))
            .collect(),
        Filter::Edges => (0..s.edges.len())
            .filter(|i| on(s.line(*i)).is_some_and(|l| polyline_in(&l, rect, mode)))
            .map(|i| Part::Edge(s.edges[i]))
            .collect(),
        Filter::Faces => (0..s.cage().faces.len() as u32)
            .filter(|f| {
                on(s.outline(*f)).is_some_and(|mut l| match mode {
                    Mode::Window => all_inside(&l, rect),
                    Mode::Crossing => {
                        l.extend(l.first().copied());
                        polyline_in(&l, rect, mode)
                    }
                })
            })
            .map(Part::Face)
            .collect(),
    }
}

#[cfg(test)]
#[path = "freeform_edit_tests.rs"]
mod tests;
