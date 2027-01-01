//! FundaCAD 1's 3D MirrorTool on a running mirror feature: the Objects list is its bodies, the Mirror plane list its
//! plane once a click, a plane button or a preselected plane set it, the armed field the list that takes the clicks.

#[cfg(test)]
#[path = "mirror_tests.rs"]
mod tests;

use gpui::*;
use serde_json::{json, Value};

use super::datums::draw;
use super::datums::geom::Mark;
use super::renderer::DatumVertex;
use super::Viewport;
use crate::i18n::{self, tr};
use crate::items;
use crate::selection::Pick;
use crate::sketch::Plane;
use crate::tools::{self, Doc, Target, MIRROR_BODIES, PLANE_PICK};

pub const BASE_PLANES: [&str; 3] = ["XY", "XZ", "YZ"];

/// What the Mirror panel shows.
#[derive(Clone, Debug, PartialEq)]
pub struct MirrorView {
    pub objects: Vec<String>,
    pub plane: Option<String>,
    /// The world plane the plane holds, lit among the plane buttons.
    pub base: Option<String>,
    pub on_plane: bool,
    pub ready: bool,
    /// A saved mirror naming no bodies, which mirrors the active body, as the Objects list then says.
    pub active_body: bool,
}

/// What Enter does, FundaCAD 1's enterStep: apply once both lists hold something, else move to the list still empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Apply,
    Objects,
    Plane,
}

/// Enter on the panel: apply when ready, else the list still empty, where a saved mirror naming no bodies has its
/// objects in the active body.
pub fn enter_on(view: &MirrorView) -> Step {
    match view.ready {
        true => Step::Apply,
        false => enter_step(view.objects.len().max(usize::from(view.active_body)), view.plane.is_some()),
    }
}

/// What the cursor lights while mirroring, as FundaCAD 1's MirrorTool.onMove.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lit {
    Body,
    Face,
    Plane,
    Nothing,
}

/// Shift, Ctrl or Cmd held keeps the clicks on bodies while the plane list is armed.
pub fn hover_lit(on_plane: bool, keep: bool, plane_nearer: bool, flat_face: bool) -> Lit {
    match (on_plane && !keep, plane_nearer, flat_face) {
        (false, ..) => Lit::Body,
        (true, true, _) => Lit::Plane,
        (true, false, true) => Lit::Face,
        (true, false, false) => Lit::Nothing,
    }
}

pub fn enter_step(objects: usize, plane_set: bool) -> Step {
    match (objects > 0, plane_set) {
        (true, true) => Step::Apply,
        (true, false) => Step::Plane,
        (false, _) => Step::Objects,
    }
}

/// The plane's name, which a mirror naming bodies writes as `{name}`.
pub fn plane_name(f: &Value) -> Option<&str> {
    let p = f.get("plane")?;
    p.as_str().or_else(|| p.get("name").and_then(Value::as_str))
}

/// A plane was set when this run picked one, when the feature holds other than the starter's XY, or when the run
/// edits a mirror the document already had, whose XY was chosen.
pub fn plane_set(f: &Value, picked: &[&str], fresh: bool) -> bool {
    !fresh || picked.contains(&"plane") || plane_name(f).is_some_and(|n| n != "XY")
}

/// Mirror can apply: both lists hold something, or the run edits a saved mirror, which without bodies still mirrors
/// the active body.
pub fn ready(f: &Value, picked: &[&str], fresh: bool) -> bool {
    let objects = f.get("bodies").and_then(Value::as_array).is_some_and(|b| !b.is_empty());
    plane_set(f, picked, fresh) && (objects || !fresh)
}

/// Whether the plane `name` is there to mirror about: a world plane, or a datum the document still has.
pub fn plane_exists(doc: &Doc, name: &str) -> bool {
    BASE_PLANES.contains(&name) || tools::feature(doc, name).is_some()
}

/// Takes out the "Mirror plane" datums this run put in for a face that the mirror no longer names, as FundaCAD 1 only
/// added the datum with the mirror itself, so a face picked and then replaced leaves none behind.
pub fn prune_datums(run: &tools::run::Run, doc: &mut Doc) {
    let Some(f) = tools::feature(doc, &run.feature) else { return };
    if f.get("type").and_then(Value::as_str) != Some("mirror") {
        return;
    }
    let keep = plane_name(f);
    let Some(list) = doc.get("features").and_then(Value::as_array) else { return };
    let mut stray: Vec<String> = list
        .iter()
        .filter(|d| d.get("type").and_then(Value::as_str) == Some("datumPlane") && d.get("face").is_some())
        .filter_map(|d| d.get("id").and_then(Value::as_str))
        .filter(|&id| Some(id) != keep && tools::feature(&run.before, id).is_none())
        .map(str::to_string)
        .collect();
    if stray.is_empty() {
        return;
    }
    let users = crate::timeline::deps::uses(doc);
    stray.retain(|id| !users.iter().any(|u| u.contains(id)));
    let Some(list) = doc.get_mut("features").and_then(Value::as_array_mut) else { return };
    list.retain(|d| d.get("id").and_then(Value::as_str).is_none_or(|id| !stray.iter().any(|s| s == id)));
}

/// The run added its mirror, it is not one the document had before.
pub fn fresh(run: &tools::run::Run) -> bool {
    tools::feature(&run.before, &run.feature).is_none()
}

/// FundaCAD 1's ghost preview: once Mirror can apply and the clicks go to Objects, the build runs past the mirror.
/// The plane list rolls it back again, so a face click lands on the model the mirror reflects.
pub fn preview(run: &mut tools::run::Run, doc: &mut Doc) {
    let Some(f) = tools::feature(doc, &run.feature) else { return };
    if f.get("type").and_then(Value::as_str) != Some("mirror") {
        return;
    }
    let on = run.arm.is_some_and(|a| a.field == "bodies")
        && ready(f, &run.picked, fresh(run))
        && plane_name(f).is_some_and(|n| plane_exists(doc, n));
    prune_datums(run, doc);
    run.show_through(doc, on);
}

/// FundaCAD 1's showAllPlanes: the three Origin planes join the marks while the plane list takes the clicks or a
/// world plane is picked, whatever their eye says.
pub fn with_origin_planes(mut marks: Vec<Mark>) -> Vec<Mark> {
    for (i, id) in BASE_PLANES.into_iter().enumerate() {
        if !marks.iter().any(|m| m.id() == id) {
            let Some(plane) = Plane::named(id) else { continue };
            marks.insert(i.min(marks.len()), Mark::Plane { id: id.into(), plane });
        }
    }
    marks
}

/// FundaCAD 1's planeLabel: "XY plane", "Flat face" for a datum a face click made, else the datum's name.
pub fn plane_label(doc: &Doc, name: &str) -> String {
    if BASE_PLANES.contains(&name) {
        return tr!("items.origin.plane", plane = name);
    }
    match tools::feature(doc, name) {
        Some(d) if d.get("face").is_some() => i18n::t("tool.mirror.flatFace"),
        Some(_) => crate::timeline::labels::name_of(doc, name),
        None => name.to_string(),
    }
}

/// The face a "Mirror plane" datum follows, which FundaCAD 1 marks in place of a datum it only added on commit.
pub fn face_of<'a>(doc: &'a Doc, name: &str) -> Option<&'a Value> {
    tools::feature(doc, name).filter(|d| d.get("type").and_then(Value::as_str) == Some("datumPlane"))?.get("face")
}

/// FundaCAD 1's mirrorLineColor face mark: the face's triangles at its buildFaceMarkMesh opacity.
pub fn face_mark(tris: &[[glam::Vec3; 3]], pick_line: u32) -> Vec<DatumVertex> {
    let mut out = Vec::new();
    let color = draw::linear(pick_line, 0.6);
    for t in tris {
        draw::tri(&mut out, *t, color);
    }
    out
}

/// The plane value a plane button writes.
pub fn plane_value(f: &Value, name: &str) -> Value {
    match f.get("bodies").and_then(Value::as_array).is_some_and(|b| !b.is_empty()) {
        true => json!({"name": name}),
        false => json!(name),
    }
}

impl Viewport {
    fn mirror_feature(&self) -> Option<(&tools::run::Run, &Value)> {
        let (run, doc) = (self.tool.as_ref()?, self.doc()?);
        let f = tools::feature(doc, &run.feature)?;
        (f.get("type").and_then(Value::as_str) == Some("mirror")).then_some((run, f))
    }

    pub fn mirroring(&self) -> bool {
        self.mirror_feature().is_some()
    }

    pub fn mirror_view(&self) -> Option<MirrorView> {
        let (run, f) = self.mirror_feature()?;
        let doc = self.doc()?;
        let refs: Vec<items::BodyRef> = self.built.iter().map(|b| items::BodyRef::of(b)).collect();
        let names = items::body_labels(&refs, |id| items::user_body_name(doc, id));
        let objects: Vec<String> = tools::entries(doc, &run.feature, "bodies")
            .iter()
            .filter_map(Value::as_str)
            .map(|id| names.get(id).cloned().unwrap_or_else(|| id.to_string()))
            .collect();
        let fresh = fresh(run);
        // A datum deleted since the mirror was saved reads as no plane, so Mirror waits for one.
        let name = plane_name(f).filter(|n| plane_set(f, &run.picked, fresh) && plane_exists(doc, n));
        Some(MirrorView {
            plane: name.map(|n| plane_label(doc, n)),
            base: name.filter(|n| BASE_PLANES.contains(n)).map(str::to_string),
            on_plane: run.arm.is_some_and(|a| a.field == "plane"),
            ready: name.is_some() && ready(f, &run.picked, fresh),
            active_body: objects.is_empty() && !fresh,
            objects,
        })
    }

    /// A click on a list takes the next clicks into it.
    pub fn mirror_activate(&mut self, plane: bool, cx: &mut Context<Self>) {
        self.set_arm(Some(if plane { PLANE_PICK } else { MIRROR_BODIES }), cx);
    }

    /// Clear all: Objects loses its bodies, the plane goes back to unset, and the list takes the next clicks.
    pub fn mirror_clear(&mut self, plane: bool, cx: &mut Context<Self>) {
        self.mirror_activate(plane, cx);
        match plane {
            true => self.mirror_unset(cx),
            false => self.clear_target(cx),
        }
    }

    /// The plane goes back to the starter's XY, which reads as unset.
    pub fn mirror_unset(&mut self, cx: &mut Context<Self>) {
        let edit = |r: &mut tools::run::Run, d: &mut Doc| {
            r.picked.retain(|f| *f != "plane");
            let f = tools::feature(d, &r.feature).ok_or("the mirror is gone")?;
            let xy = plane_value(f, "XY");
            tools::set_target(d, &r.feature, "plane", xy, false, false)
        };
        if let Some(Err(why)) = self.run_edit(edit, cx) {
            self.say(why, cx);
        }
    }

    pub fn mirror_remove(&mut self, i: usize, cx: &mut Context<Self>) {
        let edit = |r: &mut tools::run::Run, d: &mut Doc| {
            let Some(entry) = tools::entries(d, &r.feature, "bodies").into_iter().nth(i) else { return Ok(()) };
            tools::set_target(d, &r.feature, "bodies", entry, true, true)
        };
        if let Some(Err(why)) = self.run_edit(edit, cx) {
            self.say(why, cx);
        }
    }

    /// A plane button: the world plane, and the clicks go back to Objects.
    pub fn mirror_plane(&mut self, name: &'static str, cx: &mut Context<Self>) {
        let edit = |r: &mut tools::run::Run, d: &mut Doc| {
            let f = tools::feature(d, &r.feature).ok_or("the mirror is gone")?;
            let value = plane_value(f, name);
            r.set_arm(d, Some(PLANE_PICK));
            r.pick(d, value, None)
        };
        if let Some(Err(why)) = self.run_edit(edit, cx) {
            self.say(why, cx);
        }
    }

    /// Shift or Ctrl with the plane list taking clicks adds the body to Objects, or takes it out again.
    pub(super) fn mirror_add(&mut self, body: Pick, cx: &mut Context<Self>) {
        let Some(value) = tools::entry(&body) else { return };
        let edit = |r: &mut tools::run::Run, d: &mut Doc| {
            let id = r.feature.clone();
            let had = tools::entries(d, &id, "bodies").contains(&value).then(|| value.clone());
            let keep = r.arm;
            r.set_arm(d, Some(MIRROR_BODIES));
            let done = r.pick(d, value.clone(), had.clone());
            if had.is_none() {
                tools::build::after_pick(d, &id, "bodies", &body);
            }
            r.set_arm(d, keep);
            done
        };
        if let Some(Err(why)) = self.run_edit(edit, cx) {
            self.say(why, cx);
        }
    }

    /// Enter and Tab, which the panel answers before the key table. Shift is held off by the caller.
    pub fn mirror_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let Some(view) = self.mirror_view() else { return false };
        match key {
            "enter" => match enter_on(&view) {
                Step::Apply => self.finish(true, cx),
                Step::Objects => self.mirror_activate(false, cx),
                Step::Plane => self.mirror_activate(true, cx),
            },
            "tab" => self.mirror_activate(!view.on_plane, cx),
            _ => return false,
        }
        true
    }

    pub(super) fn mirror_shows_all_planes(&self) -> bool {
        let Some((run, _)) = self.mirror_feature() else { return false };
        run.arm.is_some_and(|a| a.field == "plane")
            || self.mirror_picked_plane().is_some_and(|n| BASE_PLANES.contains(&n))
    }

    /// The plane the Mirror plane list holds, lit as FundaCAD 1's hoverPlane and highlightDatum light it.
    pub(super) fn mirror_picked_plane(&self) -> Option<&str> {
        let (run, f) = self.mirror_feature()?;
        let doc = self.doc()?;
        plane_name(f).filter(|n| plane_set(f, &run.picked, fresh(run)) && plane_exists(doc, n))
    }

    /// The picked flat face marked in the theme's pick-line colour, and the datum it made left undrawn.
    pub(super) fn mirror_face_mark(&self, pick_line: u32) -> Vec<DatumVertex> {
        let (Some(name), Some(doc)) = (self.mirror_picked_plane(), self.doc()) else { return Vec::new() };
        let Some(sel) = face_of(doc, name) else { return Vec::new() };
        let Some(Pick::Face { body, face, .. }) = super::resolve::resolve(&self.scene, self.picking.lines(), sel)
        else {
            return Vec::new();
        };
        let Some(b) = self.scene.body_index(&body).and_then(|i| self.scene.bodies.get(i)) else { return Vec::new() };
        face_mark(&crate::inspect::measure::face_triangles(b, face), pick_line)
    }

    pub(super) fn mirror_face_datum(&self) -> Option<&str> {
        let name = self.mirror_picked_plane()?;
        face_of(self.doc()?, name).map(|_| name)
    }

    /// The datum or Origin plane under the cursor while the plane list takes plain clicks, and whether a keep
    /// modifier is held, both for the hover the next paint draws.
    pub(super) fn mirror_hover(&mut self, position: Point<Pixels>, keep: bool, cx: &mut Context<Self>) {
        let on_plane = self.datum_asks_plane()
            || self.mirror_feature().is_some_and(|(run, _)| run.arm.is_some_and(|a| a.field == "plane"));
        let plane = match on_plane && !keep {
            true => self.plane_pick(position).and_then(|p| match p {
                Pick::Plane { id } => Some(id),
                _ => None,
            }),
            false => None,
        };
        if plane != self.picking.hover_plane || keep != self.picking.mirror_keep {
            self.picking.hover_plane = plane;
            self.picking.mirror_keep = keep;
            cx.notify();
        }
    }

    pub(super) fn mirror_hover_plane(&self) -> Option<&str> {
        self.picking.hover_plane.as_deref().filter(|_| self.mirroring() || self.datum_asks_plane())
    }

    /// The hover over `hit` while mirroring, None when no mirror runs.
    pub(super) fn mirror_lit_under(
        &self,
        hit: &super::pick::Hit,
        pushable: bool,
    ) -> Option<Option<(usize, u32, bool)>> {
        let (run, _) = self.mirror_feature()?;
        let on_plane = run.arm.is_some_and(|a| a.field == "plane");
        let flat = super::drag::flat(&self.scene.bodies[hit.body], hit.face, hit.normal);
        Some(match hover_lit(on_plane, self.picking.mirror_keep, self.mirror_hover_plane().is_some(), flat) {
            Lit::Body => Some((hit.body, super::renderer::WHOLE, false)),
            Lit::Face => Some((hit.body, hit.face, pushable)),
            Lit::Plane | Lit::Nothing => None,
        })
    }

    /// Whether a click with Shift or Ctrl held goes to Objects while the plane list takes the clicks.
    pub(super) fn mirror_keeps(&self, arm: Target) -> bool {
        arm.field == "plane" && self.mirroring()
    }
}
