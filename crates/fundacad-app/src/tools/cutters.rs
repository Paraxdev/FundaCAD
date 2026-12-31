//! What a split cuts with besides its plane: bodies, faces, planes and whole sketches, each entry naming its own kind.

#[cfg(test)]
#[path = "cutters_tests.rs"]
mod tests;

use serde_json::{json, Map, Value};

use super::run::Run;
use super::{Doc, Target, PLANE_PICK};
use crate::selection::{Pick, PickKind};

pub const CUTTERS: Target = Target { field: "cutters", kind: PickKind::Face, many: true };

/// What a pick stores, None for an edge, which cuts nothing.
pub fn entry(pick: &Pick) -> Option<Value> {
    match pick {
        Pick::Body { body } => Some(json!({"body": body})),
        Pick::Plane { id } => Some(json!({"plane": id})),
        Pick::Sketch { feature: id } | Pick::Area { sketch: id, .. } => Some(json!({"sketch": id})),
        Pick::Face { .. } => Some(json!({"face": pick.selector()?})),
        Pick::Edge { .. } => None,
    }
}

pub fn kind(entry: &Value) -> Option<PickKind> {
    match entry.as_object()?.keys().next()?.as_str() {
        "body" => Some(PickKind::Body),
        "plane" => Some(PickKind::Plane),
        "sketch" => Some(PickKind::Sketch),
        "face" => Some(PickKind::Face),
        _ => None,
    }
}

/// The plane or sketch an entry names, which the build has no shape for.
pub fn drawn(entry: &Value) -> Option<Pick> {
    let id = |k: &str| entry[k].as_str().map(str::to_string);
    match kind(entry)? {
        PickKind::Plane => Some(Pick::Plane { id: id("plane")? }),
        PickKind::Sketch => Some(Pick::Sketch { feature: id("sketch")? }),
        _ => None,
    }
}

/// Whether a split has cutters and no plane, so there is nothing to offset.
pub fn only(f: &Map<String, Value>) -> bool {
    let set = |k: &str| f.get(k).is_some_and(|v| !v.is_null() && v.as_str() != Some(""));
    f.get("type").and_then(Value::as_str) == Some("split") && set("cutters") && !set("plane") && !set("planeId")
}

/// A new split starts on XY. The first cutter takes the place of that plane unless the user chose it.
pub fn first_picked(run: &Run, doc: &mut Doc) {
    let added = super::feature(&run.before, &run.feature).is_none();
    let chosen = run.picked.contains(&PLANE_PICK.field) || run.lent.iter().any(|p| matches!(p, Pick::Plane { .. }));
    let first = super::entries(doc, &run.feature, CUTTERS.field).len() == 1;
    if let Some(f) = super::feature_mut(doc, &run.feature).ok().filter(|_| added && first && !chosen) {
        if f["plane"] == "XY" && f.get("offset").is_none() {
            f.remove("plane");
        }
    }
}
