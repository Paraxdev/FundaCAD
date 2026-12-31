//! The path a Path Pattern or a Pipe follows: a sketch's curves, or the model edges that join into one chain.

#[cfg(test)]
#[path = "along_tests.rs"]
mod tests;

use serde_json::{json, Map, Value};

use super::run::Run;
use super::{build, empty, feature, feature_mut, Doc, Start, Target};
use crate::selection::{Pick, PickKind, Selection};

/// Takes the edges. A click on a sketch's curve goes to `follow`, one path is never both.
pub const ALONG: Target = Target { field: "edges", kind: PickKind::Edge, many: true };

pub fn is(f: &Value) -> bool {
    matches!(f.get("type").and_then(Value::as_str), Some("patternPath" | "pipe"))
}

/// Whether the tool still has nothing to follow.
pub fn unset(f: &Value) -> bool {
    is(f) && empty(f, "path") && empty(f, "edges")
}

/// Whether the copies stand a fixed distance apart, as the engine reads a pattern that only has a spacing.
pub fn stepped(f: &Map<String, Value>) -> bool {
    match f.get("spread").and_then(Value::as_str) {
        Some(s) => s == "distance",
        None => f.get("spacing").is_some_and(|v| !v.is_null()),
    }
}

/// The bodies come from body and face picks alone, an edge is the path.
pub fn start(doc: &Doc, s: &Selection) -> Result<Start, String> {
    let mut f = json!({"type": "patternPath", "count": 4});
    let mut bodies: Vec<&str> = Vec::new();
    for body in s.picks.iter().filter(|p| matches!(p, Pick::Body { .. } | Pick::Face { .. })).filter_map(Pick::body) {
        if !bodies.contains(&body) {
            bodies.push(body);
        }
    }
    if !bodies.is_empty() {
        f["bodies"] = json!(bodies);
    }
    lay(&mut f, doc, s);
    Ok(Start { feature: f, need: Vec::new() })
}

/// Follows the picked edges, else the picked sketch, else the only sketch in view, else it is picked once it runs.
pub fn lay(f: &mut Value, doc: &Doc, s: &Selection) {
    let edges: Vec<Value> = s.of(PickKind::Edge).into_iter().filter_map(Pick::selector).collect();
    let picked = s.picks.iter().find_map(|p| match p {
        Pick::Sketch { feature: sketch } | Pick::Area { sketch, .. } => Some(sketch.clone()),
        _ => None,
    });
    if !edges.is_empty() {
        f["edges"] = json!(edges);
    } else if let Some(sketch) = picked {
        f["path"] = json!(sketch);
    } else if let [only] = build::path_candidates(doc, false, None).as_slice() {
        f["path"] = json!(only);
    }
}

/// A click on a curve of `sketch`: it becomes the path in place of any edges, and the pick ends.
pub fn follow(run: &mut Run, doc: &mut Doc, sketch: &str) -> Result<(), String> {
    let f = feature_mut(doc, &run.feature)?;
    f.remove("edges");
    f.insert("path".into(), json!(sketch));
    run.set_arm(doc, None);
    Ok(())
}

/// The sketch the running tool follows.
pub fn path(run: &Run, doc: &Doc) -> Option<Value> {
    feature(doc, &run.feature).filter(|f| is(f) && !empty(f, "path")).map(|f| f["path"].clone())
}

/// Whether a waiting pick is over, as the panel's Path row named another sketch meanwhile.
pub fn answered(run: &mut Run, doc: &Doc) -> bool {
    let now = path(run, doc);
    let was = std::mem::replace(&mut run.followed, now.clone());
    run.arm == Some(ALONG) && now.is_some() && now != was
}
