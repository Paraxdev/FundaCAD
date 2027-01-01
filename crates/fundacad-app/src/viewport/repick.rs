//! Re-pick face and edge: the one selector of a step the engine could not place, swapped for the next click.

use gpui::Context;
use serde_json::{json, Map, Value};

use super::{ToolRun, Viewport};
use crate::i18n::{t, tr};
use crate::selection::{Pick, PickKind};
use crate::tools::{self, Target};

/// A selector the last build could not place, named by its own stored point.
#[derive(Clone, Debug, PartialEq)]
pub struct Lost {
    pub feature: String,
    pub at: [f64; 3],
    pub edge: bool,
}

/// The engine rounds `at` to 6 decimals, the document keeps full precision.
const NEAR: f64 = 1e-4;

/// No feature has this field, so a pick into it meets none of the rules of the field it repairs.
const REPICK: &str = "repick";

/// `planeTilted` is left out: a sketch keeps the normal of its cached plane, so the same face gives it again.
/// A pick refused between two equally close ones has the code on the step's error, its own entry only says 0 resolved.
pub(super) fn lost(result: &Map<String, Value>) -> Vec<Lost> {
    let diagnostics = result.get("diagnostics").and_then(Value::as_array).into_iter().flatten();
    diagnostics
        .filter(|d| match d["code"].as_str() {
            Some(code) => matches!(code, "ambiguousReference" | "referenceNotFound"),
            None => d["resolved"] == 0,
        })
        .filter_map(|d| {
            Some(Lost { feature: d["feature_id"].as_str()?.into(), at: point(&d["at"])?, edge: d["kind"] == "edge" })
        })
        .collect()
}

fn point(v: &Value) -> Option<[f64; 3]> {
    let p: Vec<f64> = v.as_array()?.iter().filter_map(Value::as_f64).collect();
    p.try_into().ok()
}

fn is_lost(selector: &Value, lost: &Lost) -> bool {
    let at = match selector["by"].as_str() {
        Some("nearest" | "tracked") => point(&selector["point"]),
        Some("match") => point(&selector["fp"]["mid"]),
        _ => None,
    };
    (selector["kind"] == "edge") == lost.edge
        && at.is_some_and(|p| p.iter().zip(lost.at).all(|(a, b)| (a - b).abs() <= NEAR))
}

fn find<'a>(v: &'a mut Value, lost: &Lost) -> Option<&'a mut Value> {
    if v.is_object() && is_lost(v, lost) {
        return Some(v);
    }
    match v {
        Value::Array(list) => list.iter_mut().find_map(|v| find(v, lost)),
        Value::Object(map) => map.values_mut().find_map(|v| find(v, lost)),
        _ => None,
    }
}

/// Whether the step still holds the selector.
pub(super) fn held(doc: &tools::Doc, lost: &Lost) -> bool {
    tools::feature(doc, &lost.feature).is_some_and(|f| find(&mut f.clone(), lost).is_some())
}

/// A tracked face follows its normal, so what takes its place keeps one.
fn replacement(old: &Value, pick: &Pick, flat: bool) -> Option<Value> {
    let mut new = pick.selector()?;
    if let (Some("tracked"), Pick::Face { normal, .. }, true) = (old["by"].as_str(), pick, flat) {
        new["by"] = json!("tracked");
        new["normal"] = json!(normal);
    }
    Some(new)
}

/// The click the run waits for, or None once the card armed one of the step's own fields.
pub fn waits(run: &ToolRun) -> Option<&Lost> {
    run.repick.as_ref().filter(|_| run.arm.is_some_and(|a| a.field == REPICK))
}

pub fn prompt(run: &ToolRun) -> Option<String> {
    waits(run).map(|l| t(if l.edge { "tool.repick.edge" } else { "tool.repick.face" }))
}

impl Viewport {
    /// What a re-pick of the step `id` would repair, None while all its references hold.
    pub fn lost_reference(&self, id: &str) -> Option<&Lost> {
        self.lost.iter().find(|l| l.feature == id && self.doc().is_some_and(|d| held(d, l)))
    }

    /// Rolls the build back to before the step and takes the next face or edge clicked as its lost reference.
    pub fn repick(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(lost) = self.lost_reference(id).cloned() else { return self.say(t("tool.repick.changed"), cx) };
        let Some(doc) = self.doc() else { return };
        let title = tr!("rebuild.repick", kind = if lost.edge { "edge" } else { "face" });
        let label = tr!("step.label.editStep", step = crate::timeline::labels::name_of(doc, id));
        if let Err(why) = self.begin_tool(title, label, id.to_owned(), Vec::new(), |_| Ok(()), cx) {
            return self.say(why, cx);
        }
        self.lend_selection(cx);
        let kind = if lost.edge { PickKind::Edge } else { PickKind::Face };
        if let Some(run) = self.tool.as_mut() {
            run.repick = Some(lost);
        }
        self.set_arm(Some(Target { field: REPICK, kind, many: false }), cx);
    }

    pub(super) fn repick_with(&mut self, lost: &Lost, pick: &Pick, cx: &mut Context<Self>) {
        let flat = self.flat_face(pick);
        let done = self.run_edit(
            |r, d| {
                let old = tools::feature_mut(d, &r.feature).ok()?.values_mut().find_map(|v| find(v, lost))?;
                *old = replacement(old, pick, flat)?;
                let f = tools::value_mut(d, &r.feature).ok()?;
                if f["tangent"] == true {
                    f.as_object_mut()?.remove("tangent");
                    tools::build::after_pick(d, &r.feature, "face", pick);
                    tools::datum::touch(tools::value_mut(d, &r.feature).ok()?, !flat);
                }
                Some(())
            },
            cx,
        );
        match done.flatten() {
            Some(()) => self.finish(true, cx),
            None => {
                self.finish(false, cx);
                self.say(t("tool.repick.changed"), cx);
            }
        }
    }
}

#[cfg(test)]
#[path = "repick_tests.rs"]
mod tests;
