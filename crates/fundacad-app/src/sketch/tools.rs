//! The modify tools' click flows, FundaCAD 1's sketch/modifyFlow.ts and mirrorFlow.ts: Trim, Extend, Fillet, Offset,
//! Mirror and Move. Each finished edit is one undo step.

use fundacad_sketch::{Curve, Entity};
use glam::DVec2;
use serde_json::{json, Value};

use super::modify::{self, Cutter};
use super::point_refs::Pick;
use super::selection::base;
use super::{fresh_id, snap, Editor, Tool};
use crate::i18n::{t, tr};

/// An offset being placed: its source and the side and distance the cursor or the typed value set.
#[derive(Clone, Debug, PartialEq)]
pub struct OffsetPick {
    pub id: String,
    pub side: f64,
    pub mag: f64,
    /// The projected shapes added for this offset from plane edges, gone again if it is cancelled.
    pub added: Vec<String>,
}

/// A Mirror run: what to mirror, the mirror line (its shape id, None for an origin axis, and two points on it) and
/// whether the next click picks the line.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mirror {
    pub objects: Vec<String>,
    pub line: Option<(Option<String>, DVec2, DVec2)>,
    pub picking_line: bool,
    /// The selection from before the run, back on Cancel or Esc as in FundaCAD 1.
    pub pre: Vec<String>,
}

/// What the Mirror panel shows, FundaCAD 1's MirrorPanelView in a sketch: each field's rows by name.
#[derive(Clone, Debug, PartialEq)]
pub struct MirrorView {
    pub objects: Vec<String>,
    pub line: Option<String>,
    pub picking_line: bool,
}

impl MirrorView {
    pub fn ready(&self) -> bool {
        !self.objects.is_empty() && self.line.is_some()
    }
}

/// An offset copy: its source's id, its shape and whether its radius moves by -value.
type OffsetCopy = (String, Value, bool);

const FILLET_RADIUS: f64 = 2.0;
const CHAMFER_DISTANCE: f64 = 2.0;
const APART: f64 = 1e-4;
/// The keys a move rewrites, so a size held by a parameter keeps it.
const POINT_KEYS: [&str; 10] = ["x1", "y1", "x2", "y2", "mx", "my", "x", "y", "points", "poles"];

fn prefix(ty: &str) -> &str {
    match ty {
        "rectangle" => "rect",
        "" => "shape",
        t => t,
    }
}

/// What a key adds to a number: nothing for a letter, and a comma stays one only where `mark` is the comma.
fn number_typed(ch: &str, mark: char) -> String {
    if !ch.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-')) {
        return String::new();
    }
    if mark == ',' {
        ch.to_string()
    } else {
        ch.replace(',', ".")
    }
}

fn curve_json(c: &Curve) -> Option<Value> {
    Some(match c {
        Curve::Line { x1, y1, x2, y2 } => json!({"type": "line", "x1": x1, "y1": y1, "x2": x2, "y2": y2}),
        Curve::Circle { x, y, r } => json!({"type": "circle", "x": x, "y": y, "radius": r}),
        Curve::Arc { x1, y1, x2, y2, mx, my } => {
            json!({"type": "arc", "x1": x1, "y1": y1, "x2": x2, "y2": y2, "mx": mx, "my": my})
        }
        // FundaCAD 1's breakLink: a projected B-spline or tessellated edge offsets as the spline through its points.
        Curve::Poly(pts) => {
            json!({"type": "spline", "points": pts.iter().map(|p| json!({"x": p.x, "y": p.y})).collect::<Vec<_>>()})
        }
    })
}

impl Editor {
    /// Arms a tool from its command. Move and Mirror take the selection with them. The undo label when it kept a
    /// pending pattern.
    pub fn arm(&mut self, tool: Tool) -> Option<String> {
        let pre = self.selected.clone();
        let points = self.sel_points.clone();
        let sel = self.selected_bases();
        let kept = self.set_tool(tool);
        match tool {
            Tool::Dimension => {
                let picks: Vec<Pick> =
                    pre.into_iter().map(Pick::Shape).chain(points.into_iter().map(Pick::Point)).collect();
                return self.seed_dimension(&picks).or(kept);
            }
            Tool::Move | Tool::Copy | Tool::Rotate | Tool::Scale => self.selected = sel,
            Tool::Pattern(_) => {
                let keep: Vec<String> = sel.into_iter().filter(|s| !self.guard(s)).collect();
                self.selected = keep;
                self.pattern_begin();
            }
            Tool::Mirror => {
                let objects = sel.into_iter().filter(|s| !self.guard(s)).collect();
                self.mirror = Some(Mirror { objects, pre, ..Mirror::default() });
            }
            _ => {}
        }
        kept
    }

    /// A tool's command: its key pressed again while Arc is armed toggles the tangent arc, as in FundaCAD 1, a rail
    /// button or palette row only arms. The undo label when it kept a pending pattern.
    pub fn arm_command(&mut self, tool: Tool, keyed: bool) -> Option<String> {
        if keyed && tool == Tool::Arc && self.tool == Tool::Arc {
            self.toggle_tangent_arc();
            return None;
        }
        self.arm(tool)
    }

    /// FundaCAD 1's prompt for what the tool wants now.
    pub fn prompt(&self) -> String {
        if self.point_box.is_some() {
            return t("sketch.point.prompt");
        }
        if let Some(p) = self.pattern_prompt() {
            return p;
        }
        if self.offset.is_some() {
            return format!("{} · C {}", t("sketch.offset.pickSide"), t("sketch.offset.chain"));
        }
        if let Some(m) = self.mirror.as_ref().filter(|_| self.tool == Tool::Mirror) {
            return mirror_prompt(m);
        }
        if self.tangent_arc && self.tool == Tool::Arc {
            return t("sketch.mode.tangentArc");
        }
        if self.gizmo.is_some() || (self.gizmo_shows() && self.movable_box().is_some()) {
            return t(match self.tool {
                Tool::Rotate => "sketch.modify.rotateIdle",
                Tool::Scale => "sketch.modify.scaleIdle",
                _ => "sketch.modify.moveIdle",
            });
        }
        if !self.clicks.is_empty() {
            match self.tool {
                Tool::Move | Tool::Copy => return t("sketch.modify.clickDestination"),
                Tool::Rotate => return t("sketch.modify.rotateHint"),
                Tool::Scale => return t("sketch.modify.scaleHint"),
                _ => {}
            }
        }
        self.tool.prompt()
    }

    /// The shapes a modify tool has picked so far, drawn as picked.
    pub fn picked(&self) -> Vec<String> {
        let mut out: Vec<String> = self.first.iter().cloned().collect();
        out.extend(self.fillet.iter().flat_map(|(a, b)| [a.clone(), b.clone()]));
        out.extend(self.offset.iter().flat_map(|o| self.offset_sources(&o.id)));
        if let Some(m) = &self.mirror {
            out.extend(m.objects.iter().cloned());
            out.extend(m.line.iter().filter_map(|l| l.0.clone()));
        }
        out
    }

    fn solved_of(&self, id: &str) -> Option<&Entity> {
        self.solved.entities.iter().find(|e| e.id() == id)
    }

    /// Projected geometry is fixed: true, with the notice, when `id` is projected.
    fn guard(&mut self, id: &str) -> bool {
        let p = matches!(self.solved_of(id), Some(Entity::Projected { .. }));
        if p {
            self.notice = Some(t("sketch.projectedFixed"));
        }
        p
    }

    /// The shape in plain numbers without its id: solved values for what the solver knows, else the document's JSON.
    pub fn shape(&self, id: &str) -> Option<Value> {
        let doc = self.entities.iter().find(|e| e.get("id").and_then(Value::as_str) == Some(id));
        let solved = match self.solved_of(id) {
            Some(Entity::Line { x1, y1, x2, y2, .. }) => {
                Some(json!({"type": "line", "x1": x1, "y1": y1, "x2": x2, "y2": y2}))
            }
            Some(Entity::Circle { x, y, radius, .. }) => {
                Some(json!({"type": "circle", "x": x, "y": y, "radius": radius}))
            }
            Some(Entity::Arc { x1, y1, x2, y2, mx, my, .. }) => {
                Some(json!({"type": "arc", "x1": x1, "y1": y1, "x2": x2, "y2": y2, "mx": mx, "my": my}))
            }
            Some(Entity::Rectangle { x, y, width, height, angle, .. }) => {
                let mut r = json!({"type": "rectangle", "x": x, "y": y, "width": width, "height": height});
                if *angle != 0.0 {
                    r["angle"] = json!(angle);
                }
                Some(r)
            }
            Some(Entity::Spline { points, .. }) => Some(
                json!({"type": "spline", "points": points.iter().map(|p| json!({"x": p.x, "y": p.y})).collect::<Vec<_>>()}),
            ),
            Some(Entity::Point { x, y, .. }) => Some(json!({"type": "point", "x": x, "y": y})),
            Some(Entity::Ellipse { x, y, rx, ry, angle, .. }) => {
                Some(json!({"type": "ellipse", "x": x, "y": y, "rx": rx, "ry": ry, "angle": angle}))
            }
            Some(Entity::Projected { curve, .. }) => curve_json(curve),
            _ => None,
        };
        let mut out = solved.or_else(|| doc.cloned())?;
        if let Some(o) = out.as_object_mut() {
            o.remove("id");
            o.remove("construction");
            // These never reach the solver, so their parameter names are read here or every tool sees zero.
            if matches!(o.get("type").and_then(Value::as_str), Some("polygon" | "slot" | "text")) {
                for k in ["x", "y", "x1", "y1", "x2", "y2", "radius", "sides", "angle", "width", "height", "boxWidth"] {
                    if let Some(v) = o.get(k).and_then(Value::as_str).and_then(|s| self.params.get(s).copied()) {
                        o.insert(k.into(), json!(v));
                    }
                }
            }
        }
        Some(out)
    }

    fn doc_construction(&self, id: &str) -> bool {
        self.is_construction(id)
    }

    /// Adds `shape` under a fresh id, construction when `construction`.
    fn push_shape(&mut self, mut shape: Value, construction: bool) -> String {
        let ty = shape.get("type").and_then(Value::as_str).unwrap_or_default().to_string();
        let id = fresh_id(prefix(&ty), &self.taken());
        shape["id"] = json!(id);
        if construction {
            shape["construction"] = json!(true);
        }
        self.entities.push(shape);
        id
    }

    /// The shape `id` replaced by `pieces` under fresh ids, in its place, and every constraint naming it dropped.
    fn replace(&mut self, id: &str, pieces: Vec<Value>) {
        let construction = self.doc_construction(id);
        let Some(at) = self.entities.iter().position(|e| e.get("id").and_then(Value::as_str) == Some(id)) else {
            return;
        };
        self.entities.remove(at);
        self.drop_constraints_on(id);
        let n = self.entities.len();
        for p in pieces {
            self.push_shape(p, construction);
        }
        let added: Vec<Value> = self.entities.drain(n..).collect();
        let ids: Vec<String> = added.iter().filter_map(|e| Some(e.get("id")?.as_str()?.to_string())).collect();
        self.entities.splice(at..at, added);
        self.pattern_sources_became(&[id.to_string()], &ids);
    }

    /// The geometry of `id` set to `shape`'s, its id, construction and other keys kept.
    fn set_shape(&mut self, id: &str, shape: &Value) {
        let Some(e) = self.entities.iter_mut().find(|e| e.get("id").and_then(Value::as_str) == Some(id)) else {
            return;
        };
        if let (Some(o), Some(s)) = (e.as_object_mut(), shape.as_object()) {
            for (k, v) in s {
                o.insert(k.clone(), v.clone());
            }
        }
    }

    /// Snap joins the edit of `changed` pulled apart, dropped rather than snapped back, FundaCAD 1's
    /// dropSeparatedJoins. A coincident the user applied stays, but for the one between two changed shapes, whose
    /// corner the edit cut away.
    fn drop_separated_joins(&mut self, changed: &[&str]) {
        let now = super::solve::resolve(&self.entities, &self.params);
        let after: Vec<Entity> = self
            .solved
            .entities
            .iter()
            .map(|e| {
                if changed.contains(&e.id()) {
                    now.iter().find(|n| n.id() == e.id()).unwrap_or(e).clone()
                } else {
                    e.clone()
                }
            })
            .collect();
        let at = |es: &[Entity], e: &Value, p: &Value| {
            let q = es.iter().find(|x| Some(x.id()) == e.as_str())?.ref_point(p.as_f64().unwrap_or(0.0) as i64)?;
            Some(DVec2::new(q.x, q.y))
        };
        let gap = |es: &[Entity], c: &Value| Some(at(es, &c["e1"], &c["p1"])?.distance(at(es, &c["e2"], &c["p2"])?));
        let before = &self.solved.entities;
        let changes = |e: &Value| e.as_str().is_some_and(|id| changed.contains(&id));
        self.constraints.retain(|c| {
            let cut = changes(&c["e1"]) && changes(&c["e2"]) && c["e1"] != c["e2"];
            if c["type"] != "coincident" || c["snap"] != true && !cut {
                return true;
            }
            !matches!((gap(before, c), gap(&after, c)), (Some(g0), Some(g1)) if g0 <= APART && g1 > APART)
        });
    }

    fn cutters(&self, skip: &str) -> Vec<Cutter> {
        modify::cutters(&self.solved.entities, &self.polygons(), skip)
    }

    fn done(&mut self) -> Option<String> {
        self.resolve(true);
        Some(self.tool.label())
    }

    /// A click with a modify tool on `hit`, the shape under the cursor.
    pub(super) fn modify_click(&mut self, at: DVec2, hit: Option<String>, tol: f64) -> Option<String> {
        let hit = hit.map(|h| base(&h).to_string());
        match self.tool {
            Tool::Trim => {
                let id = hit?;
                if self.guard(&id) {
                    return None;
                }
                let oval = self.solved_of(&id).and_then(super::oval::Oval::of);
                if oval.is_some_and(|o| self.cutters(&id).iter().any(|c| o.crosses(c))) {
                    self.notice = Some(t("sketch.trim.noEllipse"));
                    return None;
                }
                let pieces = self.solved_of(&id).map(|e| modify::trim(e, &self.cutters(&id), at)).unwrap_or_default();
                self.replace(&id, pieces);
                self.done()
            }
            Tool::Extend => {
                let id = hit?;
                if self.guard(&id) {
                    return None;
                }
                let Some(grown) = self.solved_of(&id).and_then(|e| modify::extend(e, &self.cutters(&id), at)) else {
                    self.notice = Some(t("sketch.extend.nothing"));
                    return None;
                };
                self.set_shape(&id, &grown);
                self.drop_separated_joins(&[&id]);
                self.done()
            }
            Tool::Break => {
                let id = hit?;
                if self.guard(&id) {
                    return None;
                }
                let pieces = self.solved_of(&id).map(|e| modify::break_at(e, at)).unwrap_or_default();
                if pieces.is_empty() {
                    self.notice = Some(t("sketch.break.unsupported"));
                    return None;
                }
                self.replace(&id, pieces);
                self.done()
            }
            Tool::Fillet | Tool::Chamfer => {
                let id = hit?;
                if self.guard(&id) || !matches!(self.solved_of(&id), Some(Entity::Line { .. })) || self.fillet.is_some()
                {
                    return None;
                }
                match self.first.take() {
                    None => self.first = Some(id),
                    Some(a) if a == id => self.first = Some(a),
                    Some(a) => {
                        self.fillet = Some((a, id));
                        self.entry = Some(String::new());
                    }
                }
                None
            }
            Tool::Offset => {
                if self.offset.is_some() {
                    return self.commit_offset();
                }
                let Some(id) = hit else {
                    let chain = self.plane_edge_pick(at, tol);
                    if !chain.is_empty() {
                        self.edge_ask = Some(chain);
                    }
                    return None;
                };
                match self.shape(&id).as_ref().and_then(|s| s.get("type")).and_then(Value::as_str) {
                    Some("point") => self.notice = Some(t("sketch.offset.noPoint")),
                    Some("text") => self.notice = Some(t("sketch.offset.noText")),
                    Some("ellipse") => self.notice = Some(t("sketch.offset.noEllipse")),
                    Some(_) => {
                        self.offset = Some(OffsetPick { id, side: 1.0, mag: 0.0, added: Vec::new() });
                        self.entry = Some(String::new());
                        self.offset_follow(at);
                    }
                    None => {}
                }
                None
            }
            Tool::Mirror => {
                self.mirror_click(at, hit, tol);
                None
            }
            Tool::Rotate | Tool::Scale => {
                let what = if self.tool == Tool::Rotate { "rotate" } else { "scale" };
                if self.selected.is_empty() {
                    self.notice = Some(tr!("sketch.modify.selectFirst", tool = what));
                    return None;
                }
                if self.clicks.is_empty() {
                    let p = self.cursor.as_ref().map_or(at, |c| c.p);
                    self.clicks.push(snap::Snap::free(p));
                    self.entry = Some(String::new());
                    return None;
                }
                self.commit_transform()
            }
            Tool::Move | Tool::Copy => {
                if self.selected.is_empty() {
                    self.notice = Some(tr!("sketch.modify.selectFirst", tool = "move"));
                    return None;
                }
                let p = self.cursor.as_ref().map_or(at, |c| c.p);
                let Some(from) = self.clicks.first().map(|c| c.p) else {
                    self.clicks.push(snap::Snap::free(p));
                    return None;
                };
                self.clicks.clear();
                let ids = self.movable();
                if ids.is_empty() {
                    return None;
                }
                if self.tool == Tool::Copy {
                    let mut copies = Vec::new();
                    for id in &ids {
                        let Some(s) = self.shape(id) else { continue };
                        let c = self.doc_construction(id);
                        copies.push(self.push_shape(modify::translate(&s, p - from), c));
                    }
                    self.selected = copies;
                    return self.done();
                }
                for id in &ids {
                    let Some(s) = self.shape(id) else { continue };
                    self.set_shape(id, &only_keys(&modify::translate(&s, p - from), &[]));
                }
                self.drop_separated_joins(&ids.iter().map(String::as_str).collect::<Vec<_>>());
                self.done()
            }
            _ => None,
        }
    }

    /// What the number being typed stands for, shown before it.
    pub fn entry_tag(&self) -> String {
        match self.tool {
            _ if self.offset.is_some() => t("tool.offset"),
            Tool::Rotate => t("tool.rotate"),
            Tool::Scale => t("tool.scale"),
            Tool::Chamfer => t("field.distance"),
            _ => t("field.radius"),
        }
    }

    /// The number being typed, in mm, degrees or as a factor, or why it is none. None while nothing is typed.
    pub(super) fn typed(&self) -> Option<Result<f64, String>> {
        use crate::inspector::{parse_in, Kind};
        let text = self.entry.as_deref().map(str::trim).filter(|s| !s.is_empty())?;
        let (kind, bare) = match self.tool {
            Tool::Rotate => (Kind::Angle, 1.0),
            Tool::Scale => (Kind::Count, 1.0),
            _ => (Kind::Length, crate::prefs::units::current().to_mm(1.0)),
        };
        // A comma still waiting for its digits counts as the point it stands for.
        Some(parse_in(kind, text.strip_suffix(',').unwrap_or(text), bare))
    }

    /// The Rotate angle in degrees or the Scale factor: the typed value, else for Rotate the cursor's bearing from
    /// the centre. None while nothing usable is there.
    fn transform_value(&self) -> Option<f64> {
        let c = self.clicks.first()?.p;
        let typed = self.typed().and_then(Result::ok);
        match self.tool {
            Tool::Rotate => typed.or_else(|| {
                let d = self.cursor.as_ref()?.p - c;
                (d.length() > 1e-9).then(|| d.y.atan2(d.x).to_degrees())
            }),
            Tool::Scale => typed.filter(|f| *f > 0.0),
            _ => None,
        }
    }

    fn transformed(&self, s: &Value) -> Option<Value> {
        let c = self.clicks.first()?.p;
        let v = self.transform_value()?;
        Some(if self.tool == Tool::Rotate { modify::rotate(s, c, v) } else { modify::scale(s, c, v) })
    }

    /// Rotate or Scale applied to the selection, writing only its geometry keys so parameter links elsewhere survive.
    fn commit_transform(&mut self) -> Option<String> {
        let refused = match self.typed() {
            Some(Err(why)) => Some(why),
            Some(Ok(f)) if self.tool == Tool::Scale && f <= 0.0 => Some(t("sketch.keys.needSize")),
            _ => None,
        };
        if refused.is_some() {
            self.notice = refused;
            return None;
        }
        self.transform_value()?;
        let ids = self.movable();
        let keys: &[&str] = if self.tool == Tool::Rotate { &["angle"] } else { &modify::SIZE_KEYS };
        let out: Vec<(String, Value)> = ids
            .iter()
            .filter_map(|id| Some((id.clone(), only_keys(&self.transformed(&self.shape(id)?)?, keys))))
            .collect();
        self.clicks.clear();
        self.entry = None;
        if out.is_empty() {
            return None;
        }
        for (id, shape) in &out {
            self.set_shape(id, shape);
        }
        self.drop_separated_joins(&ids.iter().map(String::as_str).collect::<Vec<_>>());
        self.done()
    }

    /// The selected shapes a transform moves: projected ones stay, a fixed reference, with FundaCAD 1's notice.
    fn movable(&mut self) -> Vec<String> {
        let ids = self.movable_ids();
        if ids.len() < self.selected_bases().len() {
            self.notice = Some(t("sketch.projectedFixed"));
        }
        ids
    }

    /// FundaCAD 1 puts its gizmo on the selection when Move, Rotate or Scale is armed, before a click flow starts.
    pub fn gizmo_shows(&self) -> bool {
        matches!(self.tool, Tool::Move | Tool::Rotate | Tool::Scale)
            && self.clicks.is_empty()
            && self.entry.is_none()
            && self.drag.is_none()
            && !self.movable_ids().is_empty()
    }

    /// The box round the shapes the gizmo moves, its centre the gizmo's pivot.
    pub fn movable_box(&self) -> Option<(DVec2, DVec2)> {
        let ids = self.movable_ids();
        let pts: Vec<DVec2> = self
            .solved
            .entities
            .iter()
            .filter(|e| ids.iter().any(|id| id == base(e.id())))
            .filter_map(crate::sketch::loose::polyline)
            .chain(
                self.polygons().into_iter().chain(self.text_outlines()).filter(|(id, _)| ids.contains(id)).map(|p| p.1),
            )
            .flatten()
            .collect();
        let first = *pts.first()?;
        Some(pts.iter().fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p))))
    }

    /// The gizmo's drag let go: one undo step, or none when it left everything where it was. With `copy` the moved
    /// shapes are new ones beside the originals and end up selected, FundaCAD 1's applyTransform.
    pub fn gizmo_apply(&mut self, s: modify::Similarity, copy: bool) -> Option<String> {
        self.gizmo = None;
        if s.is_identity() {
            return None;
        }
        let ids = self.movable();
        if copy {
            let mut copies = Vec::new();
            for id in &ids {
                let Some(shape) = self.shape(id) else { continue };
                let c = self.doc_construction(id);
                copies.push(self.push_shape(s.apply(&shape), c));
            }
            if copies.is_empty() {
                return None;
            }
            self.selected = copies;
            self.resolve(true);
            return Some(Tool::Copy.label());
        }
        let keys = s.keys();
        let out: Vec<(String, Value)> =
            ids.iter().filter_map(|id| Some((id.clone(), only_keys(&s.apply(&self.shape(id)?), &keys)))).collect();
        if out.is_empty() {
            return None;
        }
        for (id, shape) in &out {
            self.set_shape(id, shape);
        }
        self.drop_separated_joins(&ids.iter().map(String::as_str).collect::<Vec<_>>());
        self.done()
    }

    /// The selected shapes a transform moves or previews, without the projected ones.
    pub fn movable_ids(&self) -> Vec<String> {
        self.selected_bases()
            .into_iter()
            .filter(|id| !matches!(self.solved_of(id), Some(Entity::Projected { .. })))
            .collect()
    }

    /// The live offset side and distance under the cursor, unless a typed value owns them.
    pub(super) fn offset_follow(&mut self, p: DVec2) {
        let typed = self.typed().and_then(Result::ok);
        let Some(src) = self.offset.as_ref().and_then(|o| self.offset_shape(&o.id)) else { return };
        let signed = modify::signed_offset_at(&src, p);
        let Some(o) = &mut self.offset else { return };
        if let Some(v) = typed {
            o.mag = v.abs();
            if v != 0.0 {
                o.side = v.signum();
            }
        } else if let Some(s) = signed {
            if s.abs() > 1e-6 {
                o.side = s.signum();
            }
            o.mag = s.abs();
        }
    }

    fn offset_shape(&self, id: &str) -> Option<Value> {
        if let Some(e @ Entity::Bspline { .. }) = self.solved_of(id) {
            let samples = super::curves::pick_path(e)?;
            let points: Vec<Value> = samples.iter().map(|p| json!({"x":p.x,"y":p.y})).collect();
            return Some(json!({"type":"spline","points":points}));
        }
        self.shape(id)
    }

    /// Every shape in document order with its id, as the chain walk reads them.
    fn all_shapes(&self) -> (Vec<String>, Vec<Value>) {
        self.entities
            .iter()
            .filter_map(|e| e.get("id").and_then(Value::as_str))
            .filter_map(|id| Some((id.to_string(), self.offset_shape(id)?)))
            .unzip()
    }

    /// The offset copies of `id` with each one's source and flip, and whether the offset constraint can link them:
    /// the whole chain under Chain Selection, falling back to the one curve for a lone curve or a junction.
    pub(super) fn offset_copies(&self, id: &str, dist: f64) -> Option<(Vec<OffsetCopy>, bool)> {
        if dist.abs() < 1e-6 {
            return None;
        }
        if self.offset_chain {
            let (ids, shapes) = self.all_shapes();
            let k = ids.iter().position(|i| i == id)?;
            if let Some(pieces) = modify::offset_chain(&shapes, k, dist) {
                let linked = pieces.iter().all(|p| p.shape["type"] != "spline");
                return Some((pieces.into_iter().map(|p| (ids[p.src].clone(), p.shape, p.flip)).collect(), linked));
            }
            // Never replace a failed spline chain with just the picked edge.
            let members = modify::chain_members(&shapes, k);
            if members.len() > 1 && members.iter().any(|&i| shapes[i]["type"] == "spline") {
                return None;
            }
        }
        let (copy, linked) = modify::offset(&self.offset_shape(id)?, dist)?;
        Some((vec![(id.to_string(), copy, false)], linked))
    }

    /// The curves an offset of `id` takes, the chain through it under Chain Selection.
    fn offset_sources(&self, id: &str) -> Vec<String> {
        if !self.offset_chain {
            return vec![id.to_string()];
        }
        let (ids, shapes) = self.all_shapes();
        ids.iter().position(|i| i == id).map_or_else(
            || vec![id.to_string()],
            |k| modify::chain_members(&shapes, k).into_iter().map(|j| ids[j].clone()).collect(),
        )
    }

    /// Flips Chain Selection, FundaCAD 1's toggle in the Offset menu.
    pub fn toggle_offset_chain(&mut self) {
        self.offset_chain = !self.offset_chain;
        self.notice = Some(t(if self.offset_chain { "sketch.offset.chainOn" } else { "sketch.offset.chainOff" }));
    }

    pub(super) fn commit_offset(&mut self) -> Option<String> {
        if let Some(typed) = self.typed() {
            let v = match typed {
                Ok(v) => v,
                Err(why) => {
                    self.notice = Some(why);
                    return None;
                }
            };
            let o = self.offset.as_mut()?;
            o.mag = v.abs();
            if v != 0.0 {
                o.side = v.signum();
            }
        }
        let o = self.offset.clone()?;
        if o.mag < 1e-6 {
            self.notice = Some(t("sketch.offset.typeDistance"));
            return None;
        }
        let dist = o.side * o.mag;
        let Some((copies, linked)) = self.offset_copies(&o.id, dist) else {
            self.notice = Some(t("sketch.offset.collapse"));
            self.cancel_modify();
            return None;
        };
        // The projected sources stay with their copies, the offset pairs name them, the rest go with the gesture.
        if let Some(o) = self.offset.as_mut() {
            o.added.retain(|a| !copies.iter().any(|(src, _, _)| src == a));
        }
        self.cancel_modify();
        let mut pairs: Vec<Value> = Vec::new();
        for (src, copy, flip) in copies {
            let ty = copy["type"].as_str().unwrap_or_default().to_string();
            let construction = self.doc_construction(&src);
            let id = self.push_shape(copy, construction);
            if ty == "rectangle" {
                pairs.extend((0..4).map(|k| json!({"src": format!("{src}~{k}"), "cpy": format!("{id}~{k}")})));
            } else if flip {
                pairs.push(json!({"src": src, "cpy": id, "flip": true}));
            } else {
                pairs.push(json!({"src": src, "cpy": id}));
            }
        }
        if linked {
            let cid = fresh_id("d", &self.taken());
            self.constraints.push(json!({"type": "offset", "pairs": pairs, "value": dist, "id": cid}));
        } else {
            self.notice = Some(t("sketch.offset.unlinked"));
        }
        self.done()
    }

    #[allow(clippy::type_complexity)]
    fn corner_of(&self, a: &str, b: &str) -> Option<((DVec2, DVec2), (DVec2, DVec2))> {
        let seg = |id: &str| {
            self.solved_of(id).and_then(Entity::as_line_seg).map(|(p, q)| (DVec2::new(p.x, p.y), DVec2::new(q.x, q.y)))
        };
        Some((seg(a)?, seg(b)?))
    }

    /// A size can be retyped, two lines without a corner can only be picked again.
    fn refuse_corner(&mut self, a: &str, b: &str) {
        let corner = self.corner_of(a, b).is_some_and(|(p, q)| modify::chamfer(p, q, 0.0).is_some());
        if !corner {
            self.close_corner();
        }
        self.notice = Some(t(if corner { "sketch.keys.tooLarge" } else { "sketch.keys.noCorner" }));
    }

    /// Ends the two picks and their number field once the corner is taken.
    fn close_corner(&mut self) {
        self.fillet = None;
        self.first = None;
        self.entry = None;
    }

    fn apply_fillet(&mut self, r: f64) -> Option<String> {
        let (a, b) = self.fillet.clone()?;
        let Some(f) = self.corner_of(&a, &b).and_then(|(p, q)| modify::fillet(p, q, r)) else {
            self.refuse_corner(&a, &b);
            return None;
        };
        self.close_corner();
        let line = |(p, q): (DVec2, DVec2)| json!({"x1": p.x, "y1": p.y, "x2": q.x, "y2": q.y});
        self.set_shape(&a, &line(f.a));
        self.set_shape(&b, &line(f.b));
        self.drop_separated_joins(&[&a, &b]);
        let arc = self.push_shape(f.arc, false);
        self.constraints.push(json!({"type": "tangent2", "a": a, "b": arc}));
        self.constraints.push(json!({"type": "tangent2", "a": b, "b": arc}));
        self.done()
    }

    fn apply_chamfer(&mut self, d: f64) -> Option<String> {
        let (a, b) = self.fillet.clone()?;
        let Some((na, nb, bevel)) = self.corner_of(&a, &b).and_then(|(p, q)| modify::chamfer(p, q, d)) else {
            self.refuse_corner(&a, &b);
            return None;
        };
        self.close_corner();
        let line = |(p, q): (DVec2, DVec2)| json!({"x1": p.x, "y1": p.y, "x2": q.x, "y2": q.y});
        self.set_shape(&a, &line(na));
        self.set_shape(&b, &line(nb));
        self.drop_separated_joins(&[&a, &b]);
        self.push_shape(bevel, false);
        self.done()
    }

    fn mirror_click(&mut self, at: DVec2, hit: Option<String>, tol: f64) {
        let Some(m) = self.mirror.clone() else { return };
        if m.picking_line {
            let axis = hit.as_ref().and_then(|h| self.solved_of(h)).and_then(Entity::as_line_seg);
            let line = match (&hit, axis) {
                (Some(h), Some((a, b))) => Some((Some(h.clone()), DVec2::new(a.x, a.y), DVec2::new(b.x, b.y))),
                (None, _) if at.y.abs() <= tol => Some((None, DVec2::ZERO, DVec2::X)),
                (None, _) if at.x.abs() <= tol => Some((None, DVec2::ZERO, DVec2::Y)),
                (Some(_), None) => {
                    self.notice = Some(t("sketch.mirror.lineRefused"));
                    None
                }
                _ => None,
            };
            let Some(line) = line else { return };
            let mut objects = m.objects;
            if let Some(id) = &line.0 {
                if objects.contains(id) {
                    objects.retain(|o| o != id);
                    self.notice = Some(t("sketch.mirror.lineLeftObjects"));
                }
            }
            self.mirror = Some(Mirror { objects, line: Some(line), picking_line: false, ..m });
            return;
        }
        let Some(id) = hit else { return };
        if self.guard(&id) {
            return;
        }
        let mut m = m;
        if m.objects.contains(&id) {
            m.objects.retain(|o| *o != id);
        } else {
            if m.line.as_ref().is_some_and(|l| l.0.as_deref() == Some(id.as_str())) {
                m.line = None;
            }
            m.objects.push(id);
        }
        self.mirror = Some(m);
    }

    pub fn mirror_view(&self) -> Option<MirrorView> {
        let m = self.mirror.as_ref().filter(|_| self.tool == Tool::Mirror)?;
        let objects = m.objects.iter().map(|id| super::dims::shape_name(&self.entities, id)).collect();
        let line = m.line.as_ref().map(|(id, _, b)| {
            let kind = match id {
                None if b.y.abs() < 0.5 => "x",
                None => "y",
                Some(id) if matches!(self.solved_of(id), Some(Entity::Projected { .. })) => "projected",
                Some(id) if self.is_construction(id) => "construction",
                Some(_) => "line",
            };
            tr!("sketch.mirror.axis", kind = kind)
        });
        Some(MirrorView { objects, line, picking_line: m.picking_line })
    }

    /// A click on a Mirror panel field: it takes the next picks.
    pub fn mirror_activate(&mut self, line: bool) {
        if let Some(m) = &mut self.mirror {
            m.picking_line = line;
        }
    }

    /// Clear all on a field, which then takes the next picks as in FundaCAD 1.
    pub fn mirror_clear(&mut self, line: bool) {
        if let Some(m) = &mut self.mirror {
            match line {
                true => m.line = None,
                false => m.objects.clear(),
            }
            m.picking_line = line;
        }
    }

    /// Cancel or Esc: drops the run unapplied, arms Select and gives back the selection from before it.
    pub fn mirror_cancel(&mut self) {
        let pre = self.mirror.as_mut().map(|m| std::mem::take(&mut m.pre)).unwrap_or_default();
        self.set_tool(Tool::Select);
        self.selected = pre;
    }

    pub fn mirror_remove(&mut self, line: bool, i: usize) {
        let Some(m) = &mut self.mirror else { return };
        if line {
            m.line = None;
        } else if i < m.objects.len() {
            m.objects.remove(i);
        }
    }

    /// Enter in Mirror: on to the empty field, or the mirror applied once both hold something. Tab switches field.
    pub fn mirror_key(&mut self, key: &str) -> Option<String> {
        let m = self.mirror.as_mut()?;
        if key == "tab" {
            m.picking_line = !m.picking_line;
            return None;
        }
        if m.objects.is_empty() || m.line.is_none() {
            m.picking_line = !m.objects.is_empty();
            return None;
        }
        let m = self.mirror.take()?;
        let (line_id, a, b) = m.line?;
        let order: Vec<String> =
            self.entities.iter().filter_map(|e| e.get("id").and_then(Value::as_str).map(String::from)).collect();
        for id in order.iter().filter(|id| m.objects.contains(id) && Some(*id) != line_id.as_ref()) {
            if let Some(s) = self.shape(id) {
                let c = self.doc_construction(id);
                self.push_shape(modify::reflect(&s, a, b), c);
            }
        }
        let label = self.done();
        self.set_tool(Tool::Select);
        label
    }

    /// A key while a number is being typed, the undo label when Enter applied it.
    pub fn entry_key(&mut self, key: &str, ch: Option<&str>) -> Option<String> {
        self.entry.as_ref()?;
        match key {
            "enter" => {
                if self.offset.is_some() {
                    return self.commit_offset();
                }
                if matches!(self.tool, Tool::Rotate | Tool::Scale) {
                    return self.commit_transform();
                }
                let chamfer = self.tool == Tool::Chamfer;
                let size = match self.typed() {
                    None => Ok(if chamfer { CHAMFER_DISTANCE } else { FILLET_RADIUS }),
                    Some(Ok(r)) if r <= 0.0 => Err(t("sketch.keys.needSize")),
                    Some(typed) => typed,
                };
                let size = match size {
                    Ok(size) => size,
                    Err(why) => {
                        self.notice = Some(why);
                        return None;
                    }
                };
                return if chamfer { self.apply_chamfer(size) } else { self.apply_fillet(size) };
            }
            "escape" => {
                self.cancel_modify();
                if matches!(self.tool, Tool::Rotate | Tool::Scale) {
                    self.clicks.clear();
                }
            }
            "backspace" => drop(self.entry.as_mut().and_then(String::pop)),
            "c" if self.offset.is_some() => self.toggle_offset_chain(),
            _ => {
                if let (Some(c), Some(text)) = (ch, self.entry.as_mut()) {
                    text.push_str(&number_typed(c, crate::i18n::decimal_mark()));
                }
            }
        }
        if let Some(p) = self.cursor.as_ref().map(|c| c.p) {
            self.offset_follow(p);
        }
        None
    }

    /// Drops every half finished modify gesture.
    pub fn cancel_modify(&mut self) {
        self.entry = None;
        self.point_box = None;
        if let Some(o) = self.offset.take().filter(|o| !o.added.is_empty()) {
            self.entities
                .retain(|e| !e.get("id").and_then(Value::as_str).is_some_and(|id| o.added.iter().any(|a| a == id)));
            self.resolve(false);
        }
        self.fillet = None;
        if let Some(m) = &mut self.mirror {
            *m = Mirror::default();
        }
    }

    /// What the modify tool would add or change, as document JSON.
    pub fn modify_preview(&self) -> Vec<Value> {
        self.previews().into_iter().map(|(_, s)| s).collect()
    }

    /// `modify_preview` with the shape each one comes from.
    pub(super) fn previews(&self) -> Vec<(String, Value)> {
        let each = |ids: Vec<String>, f: &dyn Fn(&Value) -> Option<Value>| -> Vec<(String, Value)> {
            ids.into_iter().filter_map(|id| self.shape(&id).and_then(|s| f(&s)).map(|s| (id, s))).collect()
        };
        if let Some(g) = &self.gizmo {
            return each(self.movable_ids(), &|s| Some(g.apply(s)));
        }
        if let Some(o) = &self.offset {
            return self
                .offset_copies(&o.id, o.side * o.mag)
                .map_or_else(Vec::new, |(c, _)| c.into_iter().map(|c| (o.id.clone(), c.1)).collect());
        }
        if let Some(m) = &self.mirror {
            let Some((line_id, a, b)) = &m.line else { return Vec::new() };
            let ids = m.objects.iter().filter(|id| Some(*id) != line_id.as_ref()).cloned().collect();
            return each(ids, &|s| Some(modify::reflect(s, *a, *b)));
        }
        if matches!(self.tool, Tool::Rotate | Tool::Scale) {
            return each(self.movable_ids(), &|s| self.transformed(s));
        }
        if matches!(self.tool, Tool::Move | Tool::Copy) {
            let (Some(from), Some(to)) = (self.clicks.first(), self.cursor.as_ref()) else {
                return Vec::new();
            };
            let d = to.p - from.p;
            return each(self.movable_ids(), &|s| Some(modify::translate(s, d)));
        }
        Vec::new()
    }
}

/// FundaCAD 1's mirrorFlow prompt: the next pick, the objects so far and Esc.
fn mirror_prompt(m: &Mirror) -> String {
    let state = match (m.picking_line, m.objects.is_empty(), m.line.is_some()) {
        (true, _, _) => "line",
        (false, false, true) => "ready",
        (false, false, false) => "some",
        (false, true, _) => "other",
    };
    let next = tr!("mirror.pick", state = state, what = "line");
    let objects = tr!("mirror.count", n = m.objects.len(), what = "object");
    format!("{next} · {objects} · {}", t("mirror.escCancel"))
}

/// `shape`'s point keys and `keys`, what a transform writes back so parameter links on other keys survive.
fn only_keys(shape: &Value, keys: &[&str]) -> Value {
    let o = shape.as_object().map(|o| {
        o.iter()
            .filter(|(k, _)| POINT_KEYS.contains(&k.as_str()) || keys.contains(&k.as_str()))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    });
    Value::Object(o.unwrap_or_default())
}

#[cfg(test)]
#[path = "tools_tests.rs"]
mod tests;
