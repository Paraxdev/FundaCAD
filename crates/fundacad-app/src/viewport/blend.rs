//! The edge drag, FundaCAD 1's edgeFeatureTool.ts: pick edges and drag the handle, one way along it is a fillet, the
//! other a chamfer, with no feature at the origin. The engine's rebuild of each value is the live preview, as the face
//! push's, and letting go records one undo step. Dragging a fillet or chamfer face resizes that feature.

#[cfg(test)]
#[path = "edge_blend_tests.rs"]
mod tests;

use fundacad_core::body_ids::same_but_map;
use glam::{Vec2, Vec3};
use gpui::*;
use serde_json::{json, Map, Value};

use super::crease::Way;
use super::gizmo::HandleKind;
use super::Viewport;
use crate::edgedrag::{self as ed, BlendRange, Commit, Gate, Outcomes, Reply, Treatment, Verdict};
use crate::i18n::tr;
use crate::overlay::{self, Choice};
use crate::selection::Pick;
use crate::tools::{self, Doc};

/// Fields one treatment has and the other does not, dropped when a drag crosses the origin.
const OWN_FIELDS: &[&str] = &["radius", "distance", "distance2", "chamferType", "profile", "continuity", "sizeType"];

#[derive(Clone)]
pub(super) struct Target {
    pub(super) edges: Vec<Value>,
    pub(super) anchor: Vec3,
    pub(super) tangent: Option<Vec3>,
}

/// A question a press left for the mouse up, which has the window to ask it in.
pub(super) enum Ask {
    /// The edges, and the document they were picked on, since a yes on a document changed meanwhile starts nothing.
    Many(Target, Doc),
    TooMany(usize),
}

pub(super) struct Blend {
    id: String,
    edges: Vec<Value>,
    /// The edges' lines as the drag found them, before the blend rounds them away.
    lines: Vec<Vec<Vec3>>,
    /// The feature as it was, and its index, when the drag resizes one.
    original: Option<(usize, Value)>,
    anchor: Vec3,
    tangent: Option<Vec3>,
    way: Way,
    positive: Treatment,
    kind: Treatment,
    signed: f64,
    /// The signed value and the swipe in mm when the handle was taken, while the button is held.
    grab: Option<(f64, f64)>,
    moved: bool,
    /// The heads-up box's typed text, None while it shows the value.
    typing: Option<String>,
    /// Let go without a drag: the box waits for Enter or Esc.
    open: bool,
    /// Let go and committed unverified, waiting for the reply to the last value sent.
    released: bool,
    /// Enter on this typed text waits for the engine's verdict, a refusal keeps the box open with it.
    awaiting: Option<String>,
    range: BlendRange,
    outcomes: Outcomes,
    /// Each preview sent, with the document revision it made, None for the bare model.
    sent: Vec<(u64, Option<Value>)>,
    /// The latest revision the engine answered.
    replied: u64,
    before: Doc,
    /// The steps that failed before, see `Viewport::later_refusal`.
    failing: Option<Vec<String>>,
    edit: Option<Edit>,
    /// The fillet's profile and continuity the popup's switches set, a null for the field taken out.
    extras: Map<String, Value>,
}

/// A refusal on screen that names no size yet, for the engine's later answer to replace.
pub(super) struct FitAsked {
    revision: u64,
    sent: Value,
    kind: Treatment,
    edges: usize,
    said: String,
}

/// A fillet or chamfer opened from History, FundaCAD 1's startEdit: while it is live the model stops just after it,
/// over the sharp edges it rounds drawn as a ghost.
pub(super) struct Edit {
    /// The revision of the build rolled back to just before the feature, until it lands.
    rollback: Option<u64>,
    ghost: Vec<Vec<Vec3>>,
    label: String,
    /// The parameter the size is bound to, written in place of the feature, as FundaCAD 1's bareParamRef.
    param: Option<String>,
}

/// `doc` built up to the edited feature at `at`, up to just before it when it is not `shown`.
fn rolled_back(mut doc: Doc, at: usize, shown: bool) -> Doc {
    crate::timeline::ops::set_rollback(&mut doc, at + usize::from(shown));
    doc
}

fn edges_of(f: &Value) -> Vec<Value> {
    match &f["edges"] {
        Value::Array(a) => a.clone(),
        Value::Null => Vec::new(),
        e => vec![e.clone()],
    }
}

/// Where a stored edge is: its `point`, or the middle a match selector keeps.
pub(super) fn point_of(selector: &Value) -> Option<Vec3> {
    let p = selector.get("point").or_else(|| selector.get("fp")?.get("mid"))?;
    let p: Vec<f32> = p.as_array()?.iter().filter_map(Value::as_f64).map(|c| c as f32).collect();
    Some(Vec3::from_slice(p.get(..3)?))
}

const EXPRESSION: &str = "This size is an expression, change it in History";

/// The parameter a drag of `field` on feature `id` writes: the one bound to it, or the one its binding names alone.
/// Ok(None) when the field is unbound, Err when it follows an expression a drag cannot write.
pub(super) fn bound_param(doc: &Doc, id: &str, field: &str) -> Result<Option<String>, &'static str> {
    let Some(defs) = doc.get("paramDefs").and_then(Value::as_object) else { return Ok(None) };
    let bound = defs.iter().find(|(_, d)| {
        let t = |k: &str| d.get("target").and_then(|t| t.get(k)).and_then(Value::as_str);
        t("kind") == Some("feature") && t("feature") == Some(id) && t("field") == Some(field)
    });
    let Some((name, d)) = bound else { return Ok(None) };
    let expr = d.get("expr").and_then(Value::as_str).unwrap_or_default().trim();
    if expr.parse::<f64>().is_ok_and(f64::is_finite) {
        return Ok(Some(name.clone()));
    }
    // Writing a parameter that is itself an expression would overwrite that expression with a number.
    let named = |n: &str| match defs.get(n) {
        Some(d) => {
            d.get("expr").and_then(Value::as_str).is_some_and(|e| e.trim().parse::<f64>().is_ok_and(f64::is_finite))
        }
        None => doc.get("parameters").and_then(|p| p.get(n)).is_some(),
    };
    let bare = expr.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_')
        && expr.chars().all(|c| c.is_alphanumeric() || c == '_');
    if bare && expr != name && named(expr) {
        Ok(Some(expr.to_string()))
    } else {
        Err(EXPRESSION)
    }
}

/// Why the step cannot be opened for a drag, None when it can.
fn edit_refusal(f: &Value) -> Option<&'static str> {
    let kind = Treatment::of(f.get("type")?.as_str()?)?;
    if !f.get(kind.field()).is_some_and(Value::is_number) {
        return Some(EXPRESSION);
    }
    let edges = edges_of(f);
    if edges.is_empty() || !edges.iter().all(|e| point_of(e).is_some()) {
        return Some("These edges have no point to drag from, change the size in History");
    }
    None
}

impl Blend {
    fn axis(&self) -> Vec3 {
        self.way.axis(self.positive)
    }

    fn value(&self) -> f64 {
        (self.signed.abs() * 1000.0).round() / 1000.0
    }

    #[cfg(test)]
    pub(super) fn signed(&self) -> f64 {
        self.signed
    }

    /// The feature and the sharp edges it rounds, None while the model is on its way back to before it.
    pub(super) fn drawn_here(&self) -> Option<(&str, Vec<Vec<Vec3>>)> {
        let lines = match &self.edit {
            Some(e) if e.rollback.is_some() => return None,
            Some(e) => &e.ghost,
            None => &self.lines,
        };
        Some((&self.id, if lines.len() == self.edges.len() { lines.clone() } else { Vec::new() }))
    }

    pub(super) fn typed(&self) -> Option<&str> {
        self.typing.as_deref().filter(|t| !t.is_empty())
    }

    pub(super) fn before(&self) -> &Doc {
        &self.before
    }

    pub(super) fn param(&self) -> Option<&str> {
        self.edit.as_ref()?.param.as_deref()
    }

    pub(super) fn is_released(&self) -> bool {
        self.released
    }

    fn neutral(&self) -> bool {
        self.value() < ed::MIN_EDGE_VALUE
    }

    fn feature(&self, kind: Treatment, value: f64) -> Value {
        let mut f = match &self.original {
            Some((_, o)) if o.get("type").and_then(Value::as_str) == Some(kind.kind()) => o.clone(),
            Some((_, o)) => {
                let mut f = o.clone();
                if let Some(m) = f.as_object_mut() {
                    OWN_FIELDS.iter().for_each(|k| drop(m.remove(*k)));
                }
                f
            }
            None => json!({"id": self.id, "edges": self.edges}),
        };
        f["type"] = json!(kind.kind());
        f[kind.field()] = json!(value);
        if kind == Treatment::Fillet {
            set_extras(&mut f, &self.extras);
        }
        f
    }

    /// What the model shows now, None for no feature.
    fn current(&self) -> Option<Value> {
        (!self.neutral()).then(|| self.feature(self.kind, self.value()))
    }

    /// `before` with `feature` in place of the dragged one.
    fn doc_with(&self, feature: Option<&Value>) -> Result<Doc, String> {
        let mut doc = self.before.clone();
        let original = self.original.as_ref().and_then(|(_, o)| Treatment::of(o["type"].as_str()?));
        let bound =
            self.edit.as_ref().and_then(|e| e.param.as_deref()).zip(original).zip(feature).and_then(|((p, k), f)| {
                (Treatment::of(f["type"].as_str()?) == Some(k)).then(|| Some((p, f.get(k.field())?.as_f64()?)))?
            });
        match (&self.original, feature) {
            (Some(_), Some(_)) if bound.is_some() => {
                let (param, value) = bound.expect("checked");
                fundacad_client::set_param(&mut doc, param, value)?;
                if let (Some((at, _)), true) = (&self.original, self.kind == Treatment::Fillet) {
                    let list =
                        doc.get_mut("features").and_then(Value::as_array_mut).ok_or("the document has no features")?;
                    set_extras(&mut list[*at], &self.extras);
                }
            }
            (Some((at, _)), f) => {
                let list =
                    doc.get_mut("features").and_then(Value::as_array_mut).ok_or("the document has no features")?;
                match f {
                    Some(f) => list[*at] = f.clone(),
                    None => drop(list.remove(*at)),
                }
            }
            (None, Some(f)) => tools::insert(&mut doc, f.clone())?,
            (None, None) => {}
        }
        match (&self.edit, &self.original) {
            (Some(_), Some((at, _))) if self.live() => Ok(rolled_back(doc, *at, feature.is_some())),
            _ => Ok(doc),
        }
    }

    fn same_kind(&self) -> bool {
        self.original
            .as_ref()
            .is_some_and(|(_, o)| Treatment::of(o["type"].as_str().unwrap_or_default()) == Some(self.kind))
    }

    /// The edited feature's size is back where it was, so letting go changes nothing.
    fn unchanged(&self) -> bool {
        let Some((_, o)) = self.original.as_ref().filter(|_| self.edit.is_some() && self.same_kind()) else {
            return false;
        };
        o.get(self.kind.field()).and_then(Value::as_f64) == Some(self.value())
            && self.extras.iter().all(|(k, v)| o.get(k).unwrap_or(&Value::Null) == v)
    }

    /// Why letting go cannot write what the handle shows: a bound size turned into the other treatment would leave
    /// its parameter bound to a field the feature no longer has.
    fn refusal(&self) -> Option<String> {
        let p = self.edit.as_ref()?.param.as_ref().filter(|_| !self.same_kind() && !self.neutral())?;
        Some(format!("The size follows the parameter {p}, so it stays a {}", self.kind.other().label().to_lowercase()))
    }

    pub(super) fn first_sent(&self) -> Option<u64> {
        self.sent.first().map(|(r, _)| *r)
    }

    fn sent_at(&self, revision: u64) -> Option<&Option<Value>> {
        self.sent.iter().rev().find(|(r, _)| *r <= revision).map(|(_, f)| f)
    }

    fn verdict(&self) -> Verdict {
        match self.current() {
            None => Verdict::Unknown,
            Some(f) => match self.outcomes.verdict(&ed::feature_key(&f)) {
                Verdict::Unknown => self.range.verdict(self.value()),
                v => v,
            },
        }
    }

    fn shown_value(&self) -> Option<f64> {
        let f = self.outcomes.shown.as_ref()?;
        (Treatment::of(f.get("type")?.as_str()?) == Some(self.kind)).then(|| f.get(self.kind.field())?.as_f64())?
    }

    /// An edit to the text Enter waits on takes it back into the box.
    fn resume_typing(&mut self) {
        if let Some(t) = self.awaiting.take() {
            self.typing = Some(t);
        }
    }

    fn live(&self) -> bool {
        self.grab.is_some() || self.open
    }
}

fn set_extras(f: &mut Value, extras: &Map<String, Value>) {
    let Some(m) = f.as_object_mut() else { return };
    for (k, v) in extras {
        match v {
            Value::Null => drop(m.remove(k)),
            v => drop(m.insert(k.clone(), v.clone())),
        }
    }
}

/// The midpoint of `line` and the direction of the segment nearest it.
pub(super) fn mid_and_tangent(line: &[Vec3]) -> Option<(Vec3, Option<Vec3>)> {
    let mid = super::edges::midpoint(line)?;
    let tangent = line
        .windows(2)
        .min_by(|a, b| a[0].lerp(a[1], 0.5).distance(mid).total_cmp(&b[0].lerp(b[1], 0.5).distance(mid)))
        .and_then(|w| (w[1] - w[0]).try_normalize());
    Some((mid, tangent))
}

/// What Tab makes of the box's size: FC1's switchTreatment, a typed number held to the absolute floor only since the
/// drag bounds would cap a deliberate size, and `seed` standing in on the origin.
fn tab_switch(
    kind: Treatment,
    value: f64,
    typed: Option<f64>,
    seed: Option<f64>,
    bounds: ed::Bounds,
) -> (Treatment, f64) {
    match (typed, seed) {
        (Some(v), _) => ed::switch_treatment(kind, v, ed::Bounds { min: ed::MIN_EDGE_VALUE, max: f64::INFINITY }),
        (None, Some(v)) => ed::switch_treatment(kind, v, bounds),
        (None, None) => ed::switch_treatment(kind, value, bounds),
    }
}

impl Viewport {
    pub(super) fn project(&self, p: Vec3) -> Option<Vec2> {
        let b = self.win.bounds;
        let (w, h) = (b.size.width.as_f32().max(1.0), b.size.height.as_f32().max(1.0));
        let c = self.win.camera.projection(w / h) * self.win.camera.view() * p.extend(1.0);
        (c.w > 1e-6).then(|| Vec2::new((c.x / c.w + 1.0) * 0.5 * w, (1.0 - c.y / c.w) * 0.5 * h))
    }

    pub(super) fn local(&self, position: Point<Pixels>) -> Vec2 {
        let l = position - self.win.bounds.origin;
        Vec2::new(l.x.as_f32(), l.y.as_f32())
    }

    /// Millimetres per screen pixel at `p`.
    pub(super) fn mm_per_px(&self, p: Vec3) -> f64 {
        self.px_size(p).unwrap_or(1.0)
    }

    /// Millimetres per screen pixel at `p`, None where `p` does not project.
    pub(super) fn px_size(&self, p: Vec3) -> Option<f64> {
        let step = self.radius.max(1e-3) * 0.01;
        let right = self.win.camera.view().row(0).truncate().normalize_or_zero();
        match (self.project(p), self.project(p + right * step)) {
            (Some(a), Some(b)) if a.distance(b) > 1e-6 => Some((step / a.distance(b)) as f64),
            _ => None,
        }
    }

    /// Across the edge and the view, away from the model's centre, as FundaCAD 1's edgeHandleAxis. For a point no edge
    /// of the mesh runs through.
    pub(super) fn handle_across(&self, anchor: Vec3, tangent: Option<Vec3>) -> Vec3 {
        let forward = (self.win.camera.target - self.win.camera.eye()).normalize_or_zero();
        let across = tangent.map(|t| t.cross(forward)).filter(|a| a.length_squared() > 1e-6);
        let axis = across.unwrap_or_else(|| self.win.camera.view().row(0).truncate()).normalize_or_zero();
        let centre = self.scene.bounds().map_or(Vec3::ZERO, |(c, _)| c);
        if (anchor - centre).dot(axis) < 0.0 {
            -axis
        } else {
            axis
        }
    }

    /// manipulator.ts handleScale at `anchor`: the drag handle's size over its full one, as the push handle's.
    pub(super) fn handle_scale(&self, anchor: Vec3) -> f32 {
        let diagonal = (!self.scene.bodies.is_empty()).then_some(self.radius * 2.0);
        super::gizmo::push_scale(diagonal, self.mm_per_px(anchor) as f32)
    }

    /// The handle on screen: its root on the edge and its tip.
    pub(super) fn handle_px(&self, anchor: Vec3, axis: Vec3) -> Option<(Vec2, Vec2)> {
        let a = self.project(anchor)?;
        let dir = self.project(anchor + axis * self.radius.max(1e-3) * 0.1).map(|t| t - a);
        let dir = dir.and_then(|d| d.try_normalize()).unwrap_or(Vec2::X);
        Some((a, a + dir * super::gizmo::feel::SHORT_ARROW * self.handle_scale(anchor)))
    }

    /// How far `at` is outside the drawn handle at `anchor`, negative inside it, as the push handle is grabbed.
    pub(super) fn handle_reach(&self, anchor: Vec3, axis: Vec3, at: Vec2) -> Option<f32> {
        let (root, tip) = self.handle_px(anchor, axis)?;
        Some(super::gizmo::parts::push_reach(root, tip, at, self.handle_scale(anchor)))
    }

    /// The edges a handle shows for while nothing is dragged: the picked ones only, as FC1 edgeNudge.
    pub(super) fn blend_target(&self) -> Option<Target> {
        let busy = self.tool.is_some() || self.sketch.is_some() || self.push.is_some() || self.blend.is_some();
        if busy || self.len_open() || !crate::prefs::direct_edit::edge_drag() {
            return None;
        }
        let picked: Vec<&Pick> =
            self.picking.selection.picks.iter().filter(|p| matches!(p, Pick::Edge { .. })).collect();
        let line = |bi: usize, ei: usize| self.picking.lines().get(bi).and_then(|l| l.get(ei));
        if let Some(Pick::Edge { body, edge, mid, .. }) = picked.last() {
            let tangent = match (picked.len(), self.scene.body_index(body)) {
                (1, Some(bi)) => line(bi, *edge as usize).and_then(|l| mid_and_tangent(l)).and_then(|(_, t)| t),
                _ => None,
            };
            let edges = picked.iter().filter_map(|p| p.selector()).collect();
            return Some(Target { edges, anchor: Vec3::from(*mid), tangent });
        }
        None
    }

    fn target_reach(&self, target: &Target, at: Vec2) -> Option<f32> {
        self.handle_reach(target.anchor, self.handle_way(target.anchor, target.tangent).axis(Treatment::Fillet), at)
    }

    pub(super) fn blend_hover_at(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let at = self.local(position);
        let hot = match &self.blend {
            Some(b) => b.grab.is_none() && self.handle_reach(b.anchor, b.axis(), at).is_some_and(|r| r <= 0.0),
            None => self.blend_on_knob(position) || self.area_on_knob(position),
        };
        if hot != self.blend_hot {
            self.blend_hot = hot;
            cx.notify();
        }
    }

    pub(super) fn blend_on_knob(&self, position: Point<Pixels>) -> bool {
        let at = self.local(position);
        self.blend_target().and_then(|t| self.target_reach(&t, at)).is_some_and(|r| r <= 0.0)
    }

    /// What a press starts a blend on: only the knob of the selected edges' handle, as FC1. A bare square edge starts
    /// one only once dragged across it, see `edge_drag`, so a press or a slip still selects.
    pub(super) fn press_target(&self, position: Point<Pixels>) -> Option<Target> {
        let at = self.local(position);
        self.blend_target().filter(|t| self.target_reach(t, at).is_some_and(|r| r <= 0.0))
    }

    /// A press that starts a blend: on the knob or on an edge. True when it took it. The edges take their tangent
    /// chains along unless `single`, Shift, or zoomed in on them.
    pub(super) fn blend_press(&mut self, position: Point<Pixels>, single: bool, cx: &mut Context<Self>) -> bool {
        if self.tool.is_some() || self.sketch.is_some() || self.push.is_some() {
            return false;
        }
        if self.blend_grab_edit(position, cx) {
            return true;
        }
        if self.blend.as_ref().is_some_and(|b| b.open) {
            self.blend_away(cx);
        }
        self.blend_settle();
        if self.blend.is_some() {
            return false;
        }
        let Some(t) = self.press_target(position) else { return false };
        self.blend_start(t, position, single, cx)
    }

    /// Starts the blend on `t` held at `position`, after the checks `blend_press` makes. True when the press is spent.
    pub(super) fn blend_start(
        &mut self,
        t: Target,
        position: Point<Pixels>,
        single: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let t = Target { edges: self.with_chains(&t.edges, single), ..t };
        let Some(before) = self.session.as_ref().map(|s| s.doc.clone()) else { return false };
        match ed::edge_gate(t.edges.len()) {
            Gate::Refuse => {
                self.say(tr_many("tool.fillet.tooManyBody", t.edges.len()), cx);
                self.blend_ask = Some(Ask::TooMany(t.edges.len()));
                return true;
            }
            Gate::Warn => {
                self.blend_ask = Some(Ask::Many(t, before));
                return true;
            }
            Gate::Go => {}
        }
        let blend = self.new_blend(t, before);
        let proj = self.swipe(&blend, position);
        self.blend = Some(Blend { grab: Some((blend.signed, proj)), ..blend });
        self.hover = None;
        cx.notify();
        true
    }

    /// Whether an entered value still waits for the engine's answer before it commits.
    pub fn commit_waits(&self) -> bool {
        self.blend.as_ref().is_some_and(|b| b.awaiting.is_some())
    }

    /// Gives the keys back to the value box of a blend that stays open, as after a refused value.
    pub fn focus_value_box(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.blend_editing().is_some() {
            let focus = self.sketch_focus(cx);
            window.focus(&focus, cx);
        }
    }

    /// Opens the fillet or chamfer `id` from History for a drag, as FundaCAD 1's startEdit: the model rolls back to
    /// just before it to show the sharp edges, then the blend goes back on top with its value box open. True when it
    /// opened, a refusal is said in the status and the History rows stay the way to change it.
    pub fn open_blend_step(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.tool.is_some() || self.sketch.is_some() || self.push.is_some() {
            return false;
        }
        self.blend_settle();
        if self.blend.is_some() {
            return false;
        }
        let Some(before) = self.session.as_ref().map(|s| s.doc.clone()) else { return false };
        let Some(at) = tools::index_of(&before, id) else { return false };
        let Some(f) = tools::feature(&before, id).cloned() else { return false };
        let Some(kind) = f.get("type").and_then(Value::as_str).and_then(Treatment::of) else { return false };
        let param = match edit_refusal(&f).map_or_else(|| bound_param(&before, id, kind.field()), Err) {
            Ok(p) => p,
            Err(why) => {
                self.say(why.into(), cx);
                return false;
            }
        };
        self.end_pick_run();
        let value = f[kind.field()].as_f64().unwrap_or_default();
        let edges = edges_of(&f);
        let anchor = point_of(&edges[0]).unwrap_or_default();
        let mut outcomes = Outcomes::default();
        outcomes.note(Some(&f), Reply::Built);
        let label = format!("Edit {}", crate::timeline::labels::name_of(&before, id));
        let rollback = rolled_back(before.clone(), at, false);
        self.blend = Some(Blend {
            id: id.to_string(),
            edges,
            lines: Vec::new(),
            original: Some((at, f)),
            anchor,
            tangent: None,
            way: self.handle_way(anchor, None),
            positive: kind,
            kind,
            signed: value,
            grab: None,
            moved: false,
            typing: Some(String::new()),
            open: true,
            released: false,
            awaiting: None,
            range: BlendRange::default().note(value, true),
            outcomes,
            sent: Vec::new(),
            replied: 0,
            before,
            failing: self.failing(),
            edit: Some(Edit { rollback: None, ghost: Vec::new(), label, param }),
            extras: Map::new(),
        });
        self.picking.selection.picks.clear();
        self.picking.revision += 1;
        self.blend_send(rollback, None, cx);
        let b = self.blend.as_mut().expect("just set");
        match b.sent.last() {
            Some((r, _)) => b.edit.as_mut().expect("just set").rollback = Some(*r),
            None => self.blend_preview(cx),
        }
        let focus = self.sketch_focus(cx);
        window.focus(&focus, cx);
        cx.notify();
        true
    }

    /// A press on the knob of a blend opened from History takes the handle again, the box stays open.
    pub(super) fn blend_grab_edit(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some(b) = self.blend.as_ref().filter(|b| b.open && b.grab.is_none()) else { return false };
        if b.edit.as_ref().is_none_or(|e| e.rollback.is_some()) {
            return false;
        }
        let at = self.local(position);
        if !self.handle_reach(b.anchor, b.axis(), at).is_some_and(|r| r <= 0.0) {
            return false;
        }
        // The eye may have moved since, and the pull is read off where it is now.
        let way = self.handle_way(b.anchor, b.tangent);
        let b = self.blend.as_mut().expect("checked above");
        b.way = way;
        let proj = self.swipe(self.blend.as_ref().expect("checked above"), position);
        let b = self.blend.as_mut().expect("checked above");
        b.grab = Some((b.signed, proj));
        b.moved = false;
        b.typing = None;
        b.awaiting = None;
        cx.notify();
        true
    }

    /// The rolled back build of a blend opened from History has landed: its sharp edges become the ghost and the
    /// handle runs across the first of them. True when `revision` was that build.
    fn blend_rolled_back(&mut self, revision: u64, cx: &mut Context<Self>) -> bool {
        let Some(b) = self.blend.as_ref() else { return false };
        if !b.edit.as_ref().and_then(|e| e.rollback).is_some_and(|r| revision >= r) {
            return false;
        }
        let lines = self.picking.lines();
        let ghost: Vec<Vec<Vec3>> = b
            .edges
            .iter()
            .filter_map(|sel| {
                let mut sel = sel.clone();
                sel["point"] = json!(point_of(&sel)?.to_array());
                Some(sel)
            })
            .filter_map(|sel| match super::resolve::resolve(&self.scene, lines, &sel)? {
                Pick::Edge { body, edge, .. } => lines.get(self.scene.body_index(&body)?)?.get(edge as usize).cloned(),
                _ => None,
            })
            .collect();
        let first = ghost.first().and_then(|l| mid_and_tangent(l));
        let single = b.edges.len() == 1;
        let (anchor, tangent) = match first {
            Some((mid, t)) => (mid, t.filter(|_| single)),
            None => (b.anchor, None),
        };
        let way = self.handle_way(anchor, tangent);
        let b = self.blend.as_mut().expect("checked above");
        b.replied = b.replied.max(revision);
        (b.anchor, b.tangent, b.way) = (anchor, tangent, way);
        let e = b.edit.as_mut().expect("checked above");
        e.rollback = None;
        e.ghost = ghost;
        self.blend_preview(cx);
        true
    }

    fn new_blend(&self, t: Target, before: Doc) -> Blend {
        let way = self.handle_way(t.anchor, t.tangent);
        Blend {
            id: tools::next_id(&before),
            lines: self.entry_lines(&t.edges),
            edges: t.edges,
            original: None,
            anchor: t.anchor,
            tangent: t.tangent,
            way,
            positive: Treatment::Fillet,
            kind: Treatment::Fillet,
            signed: 0.0,
            grab: None,
            moved: false,
            typing: None,
            open: false,
            released: false,
            awaiting: None,
            range: BlendRange::default(),
            outcomes: Outcomes::default(),
            sent: Vec::new(),
            replied: 0,
            before,
            failing: self.failing(),
            edit: None,
            extras: Map::new(),
        }
    }

    /// Opens the question a press on too many edges left, as FundaCAD 1's confirmEdgeCount. A yes starts the blend
    /// with its value box open, since the drag that asked has been let go by then.
    pub(super) fn blend_ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ask) = self.blend_ask.take() else { return };
        let (question, choices, target) = match ask {
            Ask::TooMany(n) => {
                let ok =
                    Choice::primary(tr!("tool.fillet.ok")).icon("check").hint(tr_many("tool.fillet.tooManyBody", n));
                (tr_many("tool.fillet.tooMany", n), vec![ok], None)
            }
            Ask::Many(t, before) => {
                let n = t.edges.len();
                let go = Choice::primary(tr_many("tool.fillet.manyAction", n))
                    .icon("fillet")
                    .hint(tr_many("tool.fillet.manyBody", n));
                (tr_many("tool.fillet.manyTitle", n), vec![Choice::plain(tr!("common.cancel")), go], Some((t, before)))
            }
        };
        let answer = overlay::confirm(window, cx, question, choices);
        let Some((target, picked_on)) = target else { return };
        cx.spawn_in(window, async move |this, cx| {
            if answer.recv().await.ok().flatten() != Some(1) {
                return;
            }
            let _ = this.update_in(cx, |v, w, cx| {
                if v.blend_begin(target, &picked_on, cx) {
                    let focus = v.sketch_focus(cx);
                    w.focus(&focus, cx);
                }
            });
        })
        .detach();
    }

    /// Starts a blend on `t` with its value box open. False when something else took the view meanwhile, or the
    /// document is no longer the `picked_on` one its edges name.
    fn blend_begin(&mut self, t: Target, picked_on: &Doc, cx: &mut Context<Self>) -> bool {
        if self.tool.is_some() || self.sketch.is_some() || self.push.is_some() || self.blend.is_some() {
            return false;
        }
        let Some(before) = self.session.as_ref().map(|s| s.doc.clone()).filter(|d| d == picked_on) else {
            return false;
        };
        self.blend = Some(Blend { grab: Some((0.0, 0.0)), ..self.new_blend(t, before) });
        self.blend_release(cx);
        self.blend_open()
    }

    /// How far the cursor has swiped across the dragged edge, in mm.
    fn swipe(&self, b: &Blend, position: Point<Pixels>) -> f64 {
        self.swipe_at(b.anchor, b.tangent, b.axis(), position)
    }

    /// FundaCAD 1's swipeProj: directions projected from a 40 px world step at `anchor`, long enough to beat rounding
    /// and short enough that perspective has not bent it.
    pub(super) fn swipe_at(&self, anchor: Vec3, tangent: Option<Vec3>, axis: Vec3, position: Point<Pixels>) -> f64 {
        let Some(o) = self.project(anchor) else { return 0.0 };
        let mm = self.mm_per_px(anchor);
        let along = |v: Vec3| self.project(anchor + v * (mm * 40.0) as f32).map_or(Vec2::ZERO, |p| p - o);
        let edge = tangent.map_or(Vec2::ZERO, along);
        ed::swipe_offset_px(o, edge, along(axis), self.local(position)) as f64 * mm
    }

    /// A push or an edge drag is under way, which edit_step refuses other edits through.
    pub fn edits_held(&self) -> bool {
        self.push.as_ref().is_some_and(|p| !p.released)
            || self.blend.as_ref().is_some_and(|b| !b.released)
            || self.next_pull_held()
    }

    pub(super) fn blend_held(&self) -> bool {
        self.blend.as_ref().is_some_and(|b| b.grab.is_some())
    }

    /// The held blend is a drag already, so letting go at 0 ends it and opens no value box.
    pub(super) fn blend_dragged(&mut self) {
        if let Some(b) = self.blend.as_mut() {
            b.moved = true;
        }
    }

    pub(super) fn blend_to(&mut self, position: Point<Pixels>, fine: bool, cx: &mut Context<Self>) {
        let Some(b) = self.blend.as_ref() else { return };
        let Some((grab_signed, grab_proj)) = b.grab else { return };
        let signed = ed::scrub_signed(&ed::Scrub {
            grab_signed,
            grab_proj,
            proj: self.swipe(b, position),
            per_px: self.mm_per_px(b.anchor),
            fine,
            rates: b.way.rates(b.positive),
            limit: ed::drag_limit(Some(self.radius as f64 * 2.0)),
        });
        let b = self.blend.as_mut().expect("checked above");
        if signed == b.signed {
            return;
        }
        b.moved = true;
        b.typing = None;
        b.signed = signed;
        let (kind, _) = ed::treatment_at(b.positive, signed);
        // At the origin there is no side, so the label holds still rather than flickering at the crossing.
        if !b.neutral() && kind != b.kind {
            b.kind = kind;
            b.range = BlendRange::default();
            b.outcomes.forget();
        }
        self.blend_preview(cx);
    }

    /// Sends what the handle says unless it is a size already refused, which leaves the last one that built on screen.
    fn blend_preview(&mut self, cx: &mut Context<Self>) {
        let Some(b) = self.blend.as_mut() else { return };
        if b.edit.as_ref().is_some_and(|e| e.rollback.is_some()) {
            return cx.notify();
        }
        let current = b.current();
        let key = current.as_ref().map(ed::feature_key);
        b.outcomes.refresh(key.as_deref());
        if b.verdict() == Verdict::Refused {
            self.blend_search();
            cx.notify();
            return;
        }
        let doc = match b.doc_with(current.as_ref()) {
            Ok(d) => d,
            Err(e) => return self.say(e, cx),
        };
        self.blend_send(doc, current, cx);
    }

    /// Asks again for the size that fits when the handle is back on a refusal whose search an edit dropped.
    fn blend_search(&mut self) {
        let (Some(b), Some(session)) = (self.blend.as_ref(), self.session.as_ref()) else { return };
        let Some(sent) = b.current() else { return };
        let key = ed::feature_key(&sent);
        let asked = self.blend_fit.as_ref().map(|a| &a.sent);
        let Some(revision) = b.outcomes.search_due(&key, asked) else { return };
        let (Ok(doc), Some(said)) = (b.doc_with(Some(&sent)), b.outcomes.refusal.clone()) else { return };
        session.client.find_fit(revision, doc, &b.id);
        self.blend_fit = Some(FitAsked { revision, sent, kind: b.kind, edges: b.edges.len(), said });
    }

    fn blend_send(&mut self, doc: Doc, preview: Option<Value>, cx: &mut Context<Self>) {
        let (Some(b), Some(session)) = (self.blend.as_mut(), self.session.as_mut()) else { return };
        if session.doc == doc {
            return cx.notify();
        }
        match session.edit(move |d| {
            d.clone_from(&doc);
            Ok(())
        }) {
            Ok(Some(revision)) => {
                b.sent.push((revision, preview));
                self.win.changes += 1;
                // The client drops the search with any edit.
                self.blend_fit = None;
            }
            Ok(None) => {}
            Err(e) => self.refuse(e, cx),
        }
        self.round_sync();
        cx.notify();
    }

    /// The engine's answer for `revision`: what built, what was refused and why. A late refusal of a committed value
    /// puts back the one that built.
    pub(super) fn blend_reply(&mut self, revision: u64, result: Option<&Map<String, Value>>, cx: &mut Context<Self>) {
        // Edge indices are the old mesh's, the cursor's next move finds the hovered edge again.
        if self.blend_rolled_back(revision, cx) {
            return;
        }
        let Some(b) = self.blend.as_mut() else { return };
        b.replied = b.replied.max(revision);
        let Some(sent) = b.sent_at(revision).cloned() else { return };
        // A late answer for the treatment the drag crossed away from says nothing of this one.
        let other = sent.as_ref().and_then(|f| Treatment::of(f.get("type")?.as_str()?)).is_some_and(|k| k != b.kind);
        let later = self.blend_later(revision, &sent);
        let released = self.blend.as_ref().is_some_and(|b| b.released);
        if let Some(why) = later.clone().filter(|_| released) {
            let before = self.blend.as_ref().map(|b| b.before.clone()).unwrap_or_default();
            self.blend_send(before, None, cx);
            self.blend = None;
            return self.say(why, cx);
        }
        let refused = !other && self.blend_note(revision, sent, result, later, cx);
        let Some(b) = self.blend.as_mut() else { return };
        if b.awaiting.is_some() && !ed::enter_waits(b.verdict(), b.sent.last().map(|(r, _)| *r), b.replied) {
            let text = b.awaiting.take();
            self.blend_commit(text, cx);
        }
        let Some(b) = self.blend.as_ref() else { return };
        if b.released && b.sent.last().is_none_or(|(r, _)| *r <= revision) {
            if let Some(why) = b.outcomes.refusal.clone().filter(|_| refused) {
                self.say(why, cx);
            }
            self.blend_record();
            self.blend = None;
        }
        cx.notify();
    }

    /// The later step the value last sent breaks, while the blend itself builds.
    fn blend_later(&self, revision: u64, sent: &Option<Value>) -> Option<String> {
        let b = self.blend.as_ref().filter(|b| b.original.is_some() && sent.is_some())?;
        let last = b.sent.last().is_none_or(|(r, _)| *r <= revision);
        self.later_refusal(&b.id, b.failing.as_deref()).filter(|_| last && self.step_refusal(&b.id).is_none())
    }

    /// Notes the reply in the blend's outcomes and holds what last built when it refused. True when it refused.
    fn blend_note(
        &mut self,
        revision: u64,
        sent: Option<Value>,
        result: Option<&Map<String, Value>>,
        later: Option<String>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(b) = self.blend.as_mut() else { return false };
        let mut asked = None;
        let reply = match (&sent, result) {
            (_, None) => Reply::Failed,
            (None, Some(_)) => Reply::Built,
            (Some(f), Some(r)) => {
                let errors = r.get("featureErrors").and_then(Value::as_array).into_iter().flatten();
                let mine =
                    errors.into_iter().find(|e| e.get("feature_id").and_then(Value::as_str) == Some(b.id.as_str()));
                let size = f.get(b.kind.field()).and_then(Value::as_f64).unwrap_or(0.0);
                b.range = b.range.note(size, mine.is_none());
                match mine {
                    None => later.map_or(Reply::Built, Reply::Refused),
                    Some(e) => {
                        let kind = Treatment::of(f["type"].as_str().unwrap_or_default()).unwrap_or(b.kind);
                        let code = e.get("code").and_then(Value::as_str);
                        let message = e.get("message").and_then(Value::as_str).unwrap_or_default();
                        let searching = e.get("searching") == Some(&Value::Bool(true));
                        let reason = if searching { ed::waiting_reason } else { super::refusal::blend_reason };
                        let said = reason(kind, b.edges.len(), code, message);
                        if searching {
                            let (sent, edges) = (f.clone(), b.edges.len());
                            asked = Some(FitAsked { revision, sent, kind, edges, said: said.clone() });
                        }
                        Reply::Refused(said)
                    }
                }
            }
        };
        let refused = matches!(reply, Reply::Refused(_));
        b.outcomes.note(sent.as_ref(), reply);
        if let Some(a) = &asked {
            b.outcomes.owe(&a.sent, a.revision);
        }
        let key = b.current().map(|f| ed::feature_key(&f));
        b.outcomes.refresh(key.as_deref());
        let last = b.sent.last().is_none_or(|(r, _)| *r <= revision);
        if refused && last {
            // Holds the last size that built on screen, as FundaCAD 1's preview hold.
            let shown = b.outcomes.shown.clone();
            if b.released {
                b.signed = b.shown_value().unwrap_or(0.0);
            }
            // A resize refused with nothing of its own on screen keeps the feature as it was.
            let doc = match (&shown, &b.original) {
                (None, Some(_)) => Ok(b.before.clone()),
                _ => b.doc_with(shown.as_ref()),
            };
            let refused_doc = asked.as_ref().and_then(|a| b.doc_with(Some(&a.sent)).ok());
            let id = b.id.clone();
            if let Ok(doc) = doc {
                self.blend_send(doc, shown, cx);
            }
            // Any edit drops the search, so it is asked for after the one above.
            if let (Some(asked), Some(doc), Some(session)) = (asked, refused_doc, &self.session) {
                session.client.find_fit(asked.revision, doc, &id);
                self.blend_fit = Some(asked);
            }
            self.blend_search();
        }
        refused
    }

    /// The refusal of `revision` with the size that fits, put where the one without it still shows.
    pub(super) fn blend_fitted(&mut self, revision: u64, refusal: &Map<String, Value>, cx: &mut Context<Self>) {
        let Some(asked) = self.blend_fit.take_if(|a| a.revision == revision) else { return };
        let text = |k: &str| refusal.get(k).and_then(Value::as_str);
        let why =
            super::refusal::blend_reason(asked.kind, asked.edges, text("code"), text("message").unwrap_or_default());
        if let Some(b) = self.blend.as_mut() {
            b.outcomes.reword(&asked.sent, &why);
        }
        if self.said.as_ref() == Some(&asked.said) {
            self.say(why, cx);
        }
        cx.notify();
    }

    fn blend_record(&mut self) {
        let (Some(b), Some(session)) = (self.blend.as_ref(), self.session.as_ref()) else { return };
        if !same_but_map(&session.doc, &b.before) {
            self.undo.record(b.before.clone(), None, b.edit.as_ref().map(|e| e.label.clone()));
        }
    }

    /// Ends a released blend still waiting for its reply, keeping what the document holds now.
    pub(super) fn blend_settle(&mut self) {
        if self.blend.as_ref().is_some_and(|b| b.released) {
            self.blend_record();
            self.blend = None;
        }
    }

    /// Before an undo or redo: a released blend is kept as its own step, an open one is put back as Esc would.
    pub(super) fn blend_before_step(&mut self, cx: &mut Context<Self>) {
        self.blend_settle();
        if let Some(before) = self.blend.as_ref().map(|b| b.before.clone()) {
            self.blend_send(before, None, cx);
            self.blend = None;
        }
    }

    pub(super) fn blend_release(&mut self, cx: &mut Context<Self>) {
        let Some(b) = self.blend.as_mut().filter(|b| b.grab.is_some()) else { return };
        b.grab = None;
        if !b.moved && b.edit.is_some() {
            b.typing = Some(String::new());
            return cx.notify();
        }
        if !b.moved && b.original.is_some() {
            self.blend = None;
            return cx.notify();
        }
        if !b.moved && b.original.is_none() {
            // A press that never travelled opens the value box at the usual size.
            b.signed = ed::seed_value(b.kind, ed::value_bounds(Some(self.radius as f64 * 2.0)));
            b.open = true;
            b.typing = Some(String::new());
            self.blend_preview(cx);
            return;
        }
        self.blend_commit(None, cx);
    }

    /// A click away from the open box, which takes typed text as Enter would, as FundaCAD 1's commit read the box.
    pub(super) fn blend_away(&mut self, cx: &mut Context<Self>) {
        let Some(b) = self.blend.as_ref().filter(|b| b.open) else { return };
        if b.awaiting.is_some() || b.typing.as_deref().is_some_and(|t| !t.trim().is_empty()) {
            self.blend_enter(cx);
        } else {
            self.blend_commit(None, cx);
        }
    }

    /// Enter on the box: a typed value nobody has answered yet waits for the engine before it commits.
    fn blend_enter(&mut self, cx: &mut Context<Self>) {
        let Some(b) = self.blend.as_mut() else { return };
        if b.awaiting.is_some() {
            return;
        }
        let text = b.typing.take().unwrap_or_default();
        if !text.trim().is_empty() {
            match crate::inspector::parse(crate::inspector::Kind::Length, &text) {
                Ok(v) => {
                    b.signed = v.max(ed::MIN_EDGE_VALUE) * if b.kind == b.positive { 1.0 } else { -1.0 };
                    b.moved = true;
                }
                Err(e) => {
                    b.typing = Some(text);
                    return self.say(e, cx);
                }
            }
        }
        if b.grab.is_some() {
            return cx.notify();
        }
        self.blend_preview(cx);
        let Some(b) = self.blend.as_mut() else { return };
        if ed::enter_waits(b.verdict(), b.sent.last().map(|(r, _)| *r), b.replied) {
            b.awaiting = Some(text);
            return cx.notify();
        }
        self.blend_commit(Some(text), cx);
    }

    /// Lets go of the value on the handle, `typed` holding the box's text when it came from the keyboard.
    pub(super) fn blend_commit(&mut self, typed: Option<String>, cx: &mut Context<Self>) {
        let Some(b) = self.blend.as_mut() else { return };
        let settled = b.current().is_some_and(|f| b.outcomes.settled(&ed::feature_key(&f)));
        let decision = ed::commit_decision(b.value(), b.verdict(), settled, b.shown_value(), typed.is_some());
        match decision {
            Commit::Stay => {
                b.awaiting = None;
                b.typing = typed;
                return cx.notify();
            }
            Commit::Cancel => {
                let before = b.before.clone();
                self.blend_send(before, None, cx);
                self.blend = None;
            }
            Commit::Commit { value, .. } => {
                let origin = b.neutral() && b.original.is_some();
                b.signed = value;
                if let Some(why) = b.refusal() {
                    let before = b.before.clone();
                    self.blend_send(before, None, cx);
                    self.blend = None;
                    return self.say(why, cx);
                }
                if origin || b.unchanged() {
                    // Let go on the origin of a resize, or on the size an edit opened with, keeps the feature as it was.
                    let before = b.before.clone();
                    self.blend_send(before, None, cx);
                    self.blend = None;
                    return cx.notify();
                }
                b.open = false;
                b.typing = None;
                let current = b.current();
                if let Ok(doc) = b.doc_with(current.as_ref()) {
                    self.blend_send(doc, current, cx);
                }
                let b = self.blend.as_mut().expect("still there");
                let waiting = b.sent.last().is_some_and(|(r, _)| *r > b.replied);
                if waiting && !b.neutral() {
                    b.released = true;
                } else {
                    self.blend_record();
                    self.blend = None;
                }
            }
        }
        cx.notify();
    }

    pub(super) fn blend_typing(&self) -> bool {
        self.blend.as_ref().is_some_and(|b| b.live() && b.typing.is_some())
    }

    /// The feature the blend makes or edits, until it is let go.
    pub(super) fn blend_editing(&self) -> Option<&str> {
        self.blend.as_ref().filter(|b| !b.released).map(|b| b.id.as_str())
    }

    /// Where the dragged or open blend's handle stands and its way.
    pub(super) fn blend_arrow(&self) -> Option<(Vec3, Vec3)> {
        self.blend.as_ref().filter(|b| b.live()).map(|b| (b.anchor, b.axis()))
    }

    pub(super) fn blend_open(&self) -> bool {
        self.blend.as_ref().is_some_and(|b| b.open)
    }

    /// The value box's keys: digits, Enter, Tab to switch treatment, Esc to put the model back. True when taken.
    pub(super) fn blend_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(b) = self.blend.as_mut().filter(|b| b.live()) else { return false };
        let bounds = ed::value_bounds(Some(self.radius as f64 * 2.0));
        match event.keystroke.key.as_str() {
            "enter" => self.blend_enter(cx),
            "tab" => {
                cx.stop_propagation();
                let typed = [b.typing.as_deref(), b.awaiting.as_deref()]
                    .into_iter()
                    .flatten()
                    .find(|t| !t.trim().is_empty())
                    .and_then(|t| crate::inspector::parse(crate::inspector::Kind::Length, t).ok());
                b.awaiting = None;
                let seed = b.neutral().then(|| ed::seed_value(b.kind.other(), bounds));
                let (kind, value) = tab_switch(b.kind, b.value(), typed, seed, bounds);
                b.kind = kind;
                b.positive = kind;
                b.signed = value;
                // Tab while held lets go of the handle and leaves the value to the box.
                if b.grab.is_some() {
                    b.grab = None;
                    b.moved = true;
                    b.open = true;
                }
                b.range = BlendRange::default();
                b.outcomes.forget();
                self.blend_preview(cx);
            }
            "escape" if crate::shell::value_popup::close_panels() => {}
            "escape" => {
                let before = b.before.clone();
                self.blend_send(before, None, cx);
                self.blend = None;
            }
            "backspace" => {
                b.resume_typing();
                b.typing.get_or_insert_with(String::new).pop();
            }
            _ => {
                let Some(ch) = event.keystroke.key_char.as_deref() else { return true };
                if ch.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '+' | '-' | '*' | '/' | ' ')) {
                    b.resume_typing();
                    if crate::shell::numpad::replacing() {
                        b.typing = None;
                    }
                    b.typing.get_or_insert_with(String::new).push_str(ch);
                }
            }
        }
        cx.notify();
        true
    }

    /// The document a save writes: the one an edit opened from History started on while it is still open, since
    /// the open edit holds the rollback marker moved.
    pub(super) fn blend_unedited(&self) -> Option<&Doc> {
        self.blend.as_ref().filter(|b| b.edit.is_some() && !b.released).map(|b| &b.before)
    }

    pub(super) fn blend_status(&self) -> Option<String> {
        if let Some(b) = &self.blend {
            if b.edit.as_ref().is_some_and(|e| e.rollback.is_some()) {
                return Some(format!("rolling back to before the {}", b.kind.label().to_lowercase()));
            }
            if let Some(why) = &b.outcomes.refusal {
                return Some(why.clone());
            }
            return Some(match b.neutral() {
                true => "on the origin no feature is made, drag one way to fillet, the other to chamfer".into(),
                false => format!("{} {}", b.kind.label(), ed::fmt_length(b.value())),
            });
        }
        self.blend_target().map(|_| {
            if crate::ui::touch_prompt() {
                crate::i18n::t("viewport.edgeLen.tapArrow")
            } else {
                "drag the handle: one way fillets, the other chamfers".into()
            }
        })
    }

    /// The handle's arrow and knob, over the model.
    /// manipulator.ts createDragHandle across the edge, `idle`, `hot` while hovered or held, `cut` while the
    /// kernel refuses the value, outlined in `bg`.
    pub(super) fn paint_blend(&self, bounds: Bounds<Pixels>, [idle, hot, cut, bg]: [Hsla; 4], window: &mut Window) {
        if self.blend.is_none() && self.tool.is_some() {
            return self.paint_blend_handle(bounds, [idle, hot, cut, bg], window);
        }
        let (anchor, axis, refused, held) = match (&self.blend, self.blend_target()) {
            (Some(b), _) => (b.anchor, b.axis(), b.outcomes.refusal.is_some(), b.grab.is_some()),
            (None, Some(t)) => (t.anchor, self.handle_way(t.anchor, t.tangent).axis(Treatment::Fillet), false, false),
            (None, None) => {
                let Some((a, k, scale)) = self.area_arrow() else { return };
                let o = Vec2::new(bounds.origin.x.as_f32(), bounds.origin.y.as_f32());
                let color = if self.blend_hot { hot } else { idle };
                return super::gizmo::drag_handle(window, HandleKind::Pull, [a + o, k + o], scale, [color, bg]);
            }
        };
        if let Some(e) = self.blend.as_ref().and_then(|b| b.edit.as_ref()) {
            self.paint_ghost(&e.ghost, bounds, idle.opacity(0.55), window);
        }
        if let Some(b) = self.blend.as_ref().filter(|b| b.grab.is_some() && !b.neutral()) {
            let ghost = b.edit.as_ref().map(|e| e.ghost.as_slice()).unwrap_or_default();
            if let Some(color) = super::edge_band::band_colour(refused || self.round_drawn(), self.engine_behind(), hot)
            {
                self.paint_band(b.lines.iter().chain(ghost), b.value(), bounds, color, window);
            }
        }
        let Some((a, k)) = self.handle_px(anchor, axis) else { return };
        let color = match (refused, held || self.blend_hot) {
            (true, _) => cut,
            (false, true) => hot,
            (false, false) => idle,
        };
        let o = Vec2::new(bounds.origin.x.as_f32(), bounds.origin.y.as_f32());
        let kind = self.blend.as_ref().map_or(Some(Treatment::Fillet), |b| (!b.neutral()).then_some(b.kind));
        super::gizmo::drag_handle(
            window,
            HandleKind::Blend(kind),
            [a + o, k + o],
            self.handle_scale(anchor),
            [color, bg],
        );
    }

    /// The sharp edges a blend opened from History rounds, as FundaCAD 1's BlendEditGhost guide.
    fn paint_ghost(&self, lines: &[Vec<Vec3>], bounds: Bounds<Pixels>, color: Hsla, window: &mut Window) {
        let at = |v: Vec2| point(bounds.origin.x + px(v.x), bounds.origin.y + px(v.y));
        for line in lines {
            let mut path = PathBuilder::stroke(px(1.6));
            let mut started = false;
            for p in line {
                match (self.project(*p), started) {
                    (Some(s), true) => path.line_to(at(s)),
                    (Some(s), false) => {
                        path.move_to(at(s));
                        started = true;
                    }
                    (None, _) => started = false,
                }
            }
            if let Ok(p) = path.build() {
                window.paint_path(p, color);
            }
        }
    }

    /// What the edge drag's value popup shows while a blend is dragged or open, FundaCAD 1's dim box on the direct
    /// entry: the size, the treatment and its fillet switches, and the engine's refusal.
    pub fn edge_readout(&self) -> Option<EdgeReadout> {
        let b = self.blend.as_ref().filter(|b| b.live())?;
        // The popup puts the unit after the field.
        let size = ed::fmt_length(b.value()).trim_end_matches(" mm").to_string();
        let value = match &b.typing {
            Some(t) if t.is_empty() => format!("{size}|"),
            Some(t) => format!("{t}|"),
            _ if b.neutral() => "0".into(),
            _ => size,
        };
        let s = self.to_screen(b.anchor)?;
        Some(EdgeReadout {
            id: b.id.clone(),
            fillet: b.kind == Treatment::Fillet,
            name: crate::i18n::t(b.kind.size_key()),
            value,
            feature: b.feature(b.kind, b.value().max(ed::MIN_EDGE_VALUE)),
            at: point(s.x + px(READOUT_GAP), s.y + px(READOUT_GAP)),
            beside: (s.x.as_f32(), READOUT_GAP, self.win.bounds.origin.x.as_f32()),
            refusal: b.outcomes.refusal.clone(),
        })
    }

    /// A popup switch on the dragged fillet, `field` its profile or continuity, a null taking it out.
    pub fn set_edge_option(&mut self, field: &str, value: Value, cx: &mut Context<Self>) {
        let Some(b) = self.blend.as_mut().filter(|b| b.live() && b.kind == Treatment::Fillet) else { return };
        b.extras.insert(field.to_string(), value);
        b.moved = true;
        b.range = BlendRange::default();
        b.outcomes.forget();
        self.blend_preview(cx);
    }

    /// The popup's tick, as Enter in its box.
    pub fn edge_ok(&mut self, cx: &mut Context<Self>) {
        if self.blend.as_ref().is_some_and(|b| b.grab.is_none()) {
            self.blend_enter(cx);
        }
    }

    /// The popup's cross, as Esc: the model goes back.
    pub fn edge_cancel(&mut self, cx: &mut Context<Self>) {
        let Some(b) = self.blend.as_ref() else { return };
        let before = b.before.clone();
        self.blend_send(before, None, cx);
        self.blend = None;
        cx.notify();
    }
}

/// dimInput.ts CURSOR_GAP, how far right of and below the handle's root the popup starts.
const READOUT_GAP: f32 = 16.0;

pub struct EdgeReadout {
    pub id: String,
    pub fillet: bool,
    pub name: String,
    /// The size or the typed text with its caret.
    pub value: String,
    /// The blend as the handle has it, for the switches, with a floor size on the origin.
    pub feature: Value,
    pub at: Point<Pixels>,
    pub beside: (f32, f32, f32),
    pub refusal: Option<String>,
}

fn tr_many(key: &str, count: usize) -> String {
    let cap = ed::EDGE_CAP;
    tr!(key, count = count, cap = cap, kind = "fillet", label = Treatment::Fillet.label())
}
