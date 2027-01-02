//! A running tool as edits to the document: arming a target rolls the build back to just before the feature, as
//! FundaCAD 1's beginEditPreview, so a click lands on the model it applies to and the user's suppression is left alone.
//! OK hands back the one undo step it made, Cancel puts the document back.

#[cfg(test)]
#[path = "tool_run_tests.rs"]
mod tests;

use std::sync::Arc;

use fundacad_core::body_ids::same_but_map;
use serde_json::{json, Value};

use super::sketch_move::{self, Moved};
use super::{empty, feature, index_of, set_target, wanting, Doc, Target};
use crate::i18n;
use crate::selection::{Pick, PickKind};

pub struct Run {
    pub before: Doc,
    /// The card's heading, "Fillet".
    pub title: String,
    /// The undo step OK records, "Add Fillet 3".
    pub label: String,
    pub feature: String,
    /// The targets OK waits for, in the order a click fills them.
    pub need: Vec<Target>,
    pub arm: Option<Target>,
    /// The fields a click or a panel filled during this run, as a mirror's plane that its default does not count for.
    pub picked: Vec<&'static str>,
    /// What a Tab flip of a fillet or chamfer set aside, see `treatment::flip`.
    pub aside: Option<Value>,
    /// Alt+O chose the extrude's operation, so the prompt names it.
    pub pinned: bool,
    /// Begun from the selection gizmo, so an OK that moved nothing writes nothing. Runtime only, never saved.
    pub ambient: bool,
    /// The step did not build before this run, so an OK that leaves it broken is taken. Runtime only, never saved.
    pub broken: bool,
    /// The steps that failed before this run, None when no build had answered. Runtime only, never saved.
    pub failing: Option<Vec<String>>,
    /// The revision of the last edit made beside this run and what failed before it, until that is built. Runtime only,
    /// never saved.
    pub beside: Option<(u64, Vec<String>)>,
    /// What a Move that carries sketches writes on them. Runtime only, never saved.
    pub moved: Option<Arc<Moved>>,
    /// The reference the next click replaces. Runtime only, never saved.
    pub repick: Option<crate::viewport::repick::Lost>,
    /// A plugin that holds the view was told of this run.
    pub told: std::cell::Cell<bool>,
    /// The selection the tool was started on, which Cancel puts back. Runtime only, never saved.
    pub lent: Vec<Pick>,
    /// A drag or OK left the depth at zero, so the step's error is no longer held back.
    pub let_go: bool,
    /// The error held back while the step had no depth yet, and the build it came from.
    pub hushed: Option<(u64, String)>,
    /// The user's rollback marker while arming rolls the build back, put back when it disarms.
    held: Option<Option<Value>>,
    /// The user's rollback marker while the blend handle sits on the origin and the build stops before the blend.
    origin: Option<Option<Value>>,
    /// The path a Path Pattern had when its edges were armed or last looked at. Runtime only, never saved.
    pub followed: Option<Value>,
    /// The feature as it stood when `offer` armed a pick it does not need, any other edit to it ends the pick.
    offered: Option<Value>,
}

/// An edit made while a tool runs that is not the tool's: the documents with it in, and the user's rollback marker.
pub struct Beside {
    pub now: Doc,
    before: Doc,
    marker: Option<Value>,
}

/// "edge" or "edges", the word a prompt uses for what a field takes.
pub fn noun(kind: PickKind, many: bool) -> &'static str {
    match (kind, many) {
        (PickKind::Edge, false) => "edge",
        (PickKind::Edge, true) => "edges",
        (PickKind::Face, false) => "face",
        (PickKind::Face, true) => "faces",
        (PickKind::Body, false) => "body",
        (PickKind::Body, true) => "bodies",
        (PickKind::Sketch, false) => "sketch",
        (PickKind::Sketch, true) => "sketches",
        (PickKind::Plane, false) => "plane",
        (PickKind::Plane, true) => "planes",
        (PickKind::Area, false) => "profile",
        (PickKind::Area, true) => "profiles",
        (PickKind::Point, false) => "point",
        (PickKind::Point, true) => "points",
    }
}

fn restore(doc: &mut Doc, was: Option<Value>) {
    match was {
        Some(v) => {
            doc.insert("rollback".into(), v);
        }
        None => {
            doc.remove("rollback");
        }
    }
}

fn shift_marker(doc: &mut Doc, to: impl Fn(usize) -> usize) {
    if let Some(r) = doc.get("rollback").and_then(Value::as_u64) {
        doc.insert("rollback".into(), json!(to(r as usize)));
    }
}

fn has(steps: &[(usize, Value)], id: &Value) -> bool {
    steps.iter().any(|(_, f)| f["id"] == *id)
}

/// The parameter `def` sets a field of one of `steps`.
fn reads_for(def: &Value, steps: &[(usize, Value)]) -> bool {
    has(steps, &def["target"]["feature"])
}

/// Takes the steps `Run::lend` added out again. False when the edit made another parameter read one of theirs.
fn take_back(doc: &mut Doc, mine: &[(usize, Value)]) -> bool {
    while let Some(at) = super::features(doc).iter().position(|f| has(mine, &f["id"])) {
        doc.get_mut("features").and_then(Value::as_array_mut).expect("found above").remove(at);
        shift_marker(doc, |r| if at < r { r - 1 } else { r });
    }
    let held = |doc: &Doc| {
        let defs = doc.get("paramDefs").and_then(Value::as_object);
        defs.map_or(0, |defs| defs.values().filter(|d| reads_for(d, mine)).count())
    };
    // One that another of them reads only goes once that one is gone.
    let mut left = held(doc);
    while left > 0 {
        fundacad_core::params::edit::recompute(doc);
        let was = std::mem::replace(&mut left, held(doc));
        if left == was {
            return false;
        }
    }
    true
}

impl Run {
    pub fn new(before: Doc, title: String, label: String, feature: String, need: Vec<Target>) -> Self {
        Run {
            before,
            title,
            label,
            feature,
            need,
            arm: None,
            picked: Vec::new(),
            aside: None,
            pinned: false,
            ambient: false,
            broken: false,
            failing: None,
            beside: None,
            moved: None,
            repick: None,
            told: Default::default(),
            lent: Vec::new(),
            let_go: false,
            hushed: None,
            held: None,
            origin: None,
            followed: None,
            offered: None,
        }
    }

    pub fn set_arm(&mut self, doc: &mut Doc, arm: Option<Target>) {
        if self.arm == arm {
            return;
        }
        self.offered = None;
        self.followed = super::along::path(self, doc);
        self.arm = arm;
        match (arm.is_some(), self.held.is_some()) {
            (true, false) => {
                let was = self.user_marker(doc);
                self.roll_back(doc, &was);
                self.held = Some(was);
            }
            (false, true) => {
                let was = self.held.take().flatten();
                match self.origin.is_some() {
                    true => self.roll_back(doc, &was),
                    false => restore(doc, was),
                }
            }
            _ => {}
        }
    }

    /// The rollback marker the user set, whichever of arming or the origin stands in for it now.
    fn user_marker(&self, doc: &Doc) -> Option<Value> {
        match (&self.held, &self.origin) {
            (Some(was), _) | (None, Some(was)) => was.clone(),
            (None, None) => doc.get("rollback").cloned(),
        }
    }

    /// The blend handle on the origin: the build stops just before the feature until `leave_origin`.
    pub fn enter_origin(&mut self, doc: &mut Doc) {
        if self.origin.is_some() {
            return;
        }
        let was = self.user_marker(doc);
        self.roll_back(doc, &was);
        self.origin = Some(was);
    }

    /// Puts back the user's marker the origin replaced, unless an armed pick still holds the build back.
    pub fn leave_origin(&mut self, doc: &mut Doc) {
        if let Some(was) = self.origin.take() {
            if self.held.is_none() {
                restore(doc, was);
            }
        }
    }

    pub fn at_origin(&self) -> bool {
        self.origin.is_some()
    }

    /// `doc` as a save writes it: the user's rollback marker in place of the one arming or the origin put there, and no
    /// step of a move that carries sketches alone.
    pub fn for_save(&self, doc: &Doc) -> Option<Doc> {
        if self.held.is_none() && self.origin.is_none() && self.moved.is_none() {
            return None;
        }
        let mut d = doc.clone();
        restore(&mut d, self.user_marker(doc));
        sketch_move::strip(&mut d, &self.before, &self.feature);
        Some(d)
    }

    fn roll_back(&self, doc: &mut Doc, was: &Option<Value>) {
        if let Some(at) = index_of(doc, &self.feature) {
            // A curve is in the way of no pick, so it shows as soon as it has the points for it.
            let at = at + usize::from(feature(doc, &self.feature).is_some_and(super::curve::stands));
            let marker = was.as_ref().and_then(Value::as_f64).map(|r| r.max(0.0) as usize);
            doc.insert("rollback".into(), json!(marker.map_or(at, |r| r.min(at))));
        }
    }

    /// While a pick waits, `on` shows the build past the feature as a preview of it, off rolls it back again.
    pub fn show_through(&mut self, doc: &mut Doc, on: bool) {
        let Some(was) = self.held.clone() else { return };
        match on && self.origin.is_none() {
            true => restore(doc, was),
            false => self.roll_back(doc, &was),
        }
    }

    /// Puts the armed marker behind a curve that has its points now, or before one that lost them.
    pub fn follow_curve(&self, doc: &mut Doc) {
        if let Some(was) = self.held.clone().filter(|_| feature(doc, &self.feature).is_some_and(super::curve::is)) {
            self.roll_back(doc, &was);
        }
    }

    /// Arms `arm` though OK does not wait for it, until a pick fills it or the feature is edited another way.
    pub fn offer(&mut self, doc: &mut Doc, arm: Target) {
        self.set_arm(doc, Some(arm));
        self.offered = feature(doc, &self.feature).cloned();
    }

    /// Ends an offered pick once the feature changed some other way, as a row or a key setting the plane.
    pub fn settle(&mut self, doc: &mut Doc) {
        if super::along::answered(self, doc) {
            return self.set_arm(doc, None);
        }
        self.leave_to_places(doc);
        let Some(was) = &self.offered else { return };
        if feature(doc, &self.feature) != Some(was) {
            let next = self.next_empty(doc);
            self.set_arm(doc, next);
        }
    }

    fn leave_to_places(&mut self, doc: &mut Doc) {
        if feature(doc, &self.feature).and_then(Value::as_object).is_some_and(crate::plugins::placing) {
            self.set_arm(doc, None);
        }
    }

    /// The first needed field other than the armed one that is still empty.
    fn next_empty(&self, doc: &Doc) -> Option<Target> {
        let f = feature(doc, &self.feature)?;
        let armed = self.arm.map(|a| a.field);
        self.need.iter().copied().find(|t| Some(t.field) != armed && wanting(f, t.field))
    }

    /// Why `value` cannot go in `field`: a boolean keeping a body and using it at once, a Press/Pull stopping at
    /// the face it pushes.
    fn refuse(&self, doc: &Doc, field: &str, value: &Value) -> Option<String> {
        let f = feature(doc, &self.feature)?;
        if field == "upTo" && super::entries(doc, &self.feature, "face").contains(value) {
            return Some(i18n::t("tool.pressPull.stopSelf"));
        }
        if super::curve::is(f) {
            return super::curve::refuse(f, field, value);
        }
        if f.get("type").and_then(Value::as_str) != Some("boolean") {
            return None;
        }
        let tools = super::entries(doc, &self.feature, "tools");
        match field {
            "tools" if f.get("target") == Some(value) => Some(i18n::t("tool.boolean.bodyKept")),
            "target" if tools.contains(value) => Some(i18n::t("tool.boolean.bodyUsed")),
            _ => None,
        }
    }

    /// A click on `value` for the armed field, `had` the entry already there for the same face, edge or body, which
    /// the click drops. A single field moves on to the next empty one once picked.
    pub fn pick(&mut self, doc: &mut Doc, value: Value, had: Option<Value>) -> Result<(), String> {
        let Some(arm) = self.arm else { return Ok(()) };
        let id = self.feature.clone();
        match had {
            Some(old) => set_target(doc, &id, arm.field, old, arm.many, true)?,
            None => {
                let value = super::build::placed(doc, &id, arm, value)?;
                if let Some(why) = self.refuse(doc, arm.field, &value) {
                    return Err(why);
                }
                set_target(doc, &id, arm.field, value, arm.many, false)?;
                if !self.picked.contains(&arm.field) {
                    self.picked.push(arm.field);
                }
                if !arm.many {
                    let then = super::build::then(doc, &id, arm.field);
                    let next =
                        self.next_empty(doc).or_else(|| self.need.iter().copied().find(|t| Some(t.field) == then));
                    self.set_arm(doc, next);
                }
                self.leave_to_places(doc);
            }
        }
        Ok(())
    }

    /// Empties the armed field.
    pub fn clear(&mut self, doc: &mut Doc) -> Result<(), String> {
        let Some(arm) = self.arm else { return Ok(()) };
        match arm.many {
            true => set_target(doc, &self.feature, arm.field, json!([]), false, false),
            false => set_target(doc, &self.feature, arm.field, Value::Null, false, true),
        }
    }

    /// What OK still waits for, as the words to show.
    pub fn missing(&self, doc: &Doc) -> Option<String> {
        let f = feature(doc, &self.feature)?;
        if crate::plugins::features::kind(f["type"].as_str().unwrap_or_default()).is_some() {
            return super::build::short(doc, &self.feature);
        }
        let Some(t) = self.need.iter().find(|t| empty(f, t.field)) else {
            return super::build::short(doc, &self.feature);
        };
        Some(i18n::t_with(
            "tool.target.pickFirst",
            &[("many", if t.many { "yes" } else { "no" }.into()), ("kind", noun(t.kind, false).into())],
        ))
    }

    /// The edit `f` of `doc`, when it leaves this run's step alone and so has to outlive a Cancel. None for an edit of
    /// the step itself.
    pub fn beside(&self, doc: &Doc, f: impl Fn(&mut Doc) -> Result<(), String>) -> Option<Beside> {
        let mut now = doc.clone();
        let marker = self.user_marker(doc);
        let rolled = marker.as_ref() != doc.get("rollback");
        restore(&mut now, marker);
        f(&mut now).ok()?;
        let marker = now.get("rollback").cloned();
        if rolled {
            self.roll_back(&mut now, &marker);
        }
        if !self.stands(doc, &now) {
            return None;
        }
        let mine = self.mine(doc);
        let lent = self.lend(doc, &mine);
        let mut before = lent.clone();
        f(&mut before).ok()?;
        if !self.stands(&lent, &before) || !take_back(&mut before, &mine) {
            return None;
        }
        for key in ["paramDefs", "parameters"] {
            if !self.before.contains_key(key) && before.get(key) == Some(&json!({})) {
                before.remove(key);
            }
        }
        fundacad_core::body_ids::settle_edit(&self.before, &mut before);
        (before != self.before).then_some(Beside { now, before, marker })
    }

    /// True when `b` left this run's step alone, or changed it only through the parameters its formulas read.
    fn stands(&self, a: &Doc, b: &Doc) -> bool {
        if feature(a, &self.feature) == feature(b, &self.feature) {
            return true;
        }
        let own = |d: &Doc| -> Vec<(String, Value)> {
            let defs = d.get("paramDefs").and_then(Value::as_object).into_iter().flatten();
            defs.filter(|(_, p)| p["target"]["feature"] == self.feature.as_str())
                .map(|(n, p)| (n.clone(), p["expr"].clone()))
                .collect()
        };
        if own(a) != own(b) {
            return false;
        }
        let Some(defs) = b.get("paramDefs") else { return false };
        let mut moved = a.clone();
        moved.insert("paramDefs".into(), defs.clone());
        fundacad_core::params::edit::recompute(&mut moved);
        feature(&moved, &self.feature) == feature(b, &self.feature)
    }

    /// The steps of `doc` this run made, with where they stand.
    fn mine(&self, doc: &Doc) -> Vec<(usize, Value)> {
        let new = |f: &Value| f["id"].as_str().is_some_and(|id| feature(&self.before, id).is_none());
        super::features(doc).iter().cloned().enumerate().filter(|(_, f)| new(f)).collect()
    }

    /// `before` with the steps in `mine` and their parameters, so an edit finds the same names taken as in `doc`.
    fn lend(&self, doc: &Doc, mine: &[(usize, Value)]) -> Doc {
        let mut out = self.before.clone();
        for (at, f) in mine {
            let Some(list) = out.entry("features").or_insert_with(|| json!([])).as_array_mut() else { break };
            let at = (*at).min(list.len());
            list.insert(at, f.clone());
            shift_marker(&mut out, |r| if at <= r { r + 1 } else { r });
        }
        let Some(defs) = doc.get("paramDefs") else { return out };
        for key in ["paramDefs", "parameters"] {
            let Some(all) = doc.get(key).and_then(Value::as_object) else { continue };
            for (n, v) in all.iter().filter(|(n, _)| reads_for(&defs[n.as_str()], mine)) {
                if let Some(t) = out.entry(key).or_insert_with(|| json!({})).as_object_mut() {
                    t.entry(n.clone()).or_insert_with(|| v.clone());
                }
            }
        }
        out
    }

    /// Takes the edit into what Cancel puts back, and hands out what was there before it.
    pub fn take_beside(&mut self, edit: Beside) -> Doc {
        for held in [&mut self.held, &mut self.origin].into_iter().flatten() {
            held.clone_from(&edit.marker);
        }
        std::mem::replace(&mut self.before, edit.before)
    }

    /// Takes the last edit made beside this run out of `doc` again, `was` what `take_beside` handed out for it.
    /// Features stay, as the running step is among them.
    pub fn drop_beside(&mut self, doc: &mut Doc, was: Doc) {
        let edited = std::mem::replace(&mut self.before, was);
        let keys: std::collections::BTreeSet<&String> = edited.keys().chain(self.before.keys()).collect();
        for k in keys {
            if matches!(k.as_str(), "features" | "rollback" | "bodyIds") || edited.get(k) == self.before.get(k) {
                continue;
            }
            match self.before.get(k) {
                Some(v) => doc.insert(k.clone(), v.clone()),
                None => doc.remove(k),
            };
        }
    }

    /// OK checks the needed targets are there and gives back the step to record, Cancel restores the document.
    pub fn finish(&mut self, doc: &mut Doc, ok: bool) -> Result<Option<(Doc, String)>, String> {
        if ok {
            if let Some(why) = self.missing(doc) {
                return Err(why);
            }
        }
        self.set_arm(doc, None);
        if !ok {
            doc.clone_from(&self.before);
            return Ok(None);
        }
        sketch_move::strip(doc, &self.before, &self.feature);
        if !same_but_map(doc, &self.before) {
            super::joint::drop_zeros(doc, &self.feature);
        }
        Ok((!same_but_map(doc, &self.before)).then(|| (self.before.clone(), self.label.clone())))
    }
}
