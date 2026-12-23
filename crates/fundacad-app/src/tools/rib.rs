//! Rib and Web: a wall from the open lines of a sketch up to the part, the engine's `rib` feature.

use glam::{DVec2, Vec3};
use serde_json::{json, Value};

use super::{Doc, Start, Target};
use crate::i18n::t;
use crate::selection::{Pick, PickKind, Selection};
use crate::sketch::loose::{loose_ends, polyline, Touch};
use crate::sketch::Editor;

pub const LINE: Target = Target { field: "sketch", kind: PickKind::Sketch, many: false };
const TOUCH_MM: f64 = 1e-3;

/// The ids of the curves with a free end, which is what makes a chain open.
fn open_curves(e: &Editor) -> Vec<String> {
    let ends = loose_ends(&e.solved.entities, &|id| e.is_construction(id), &[], TOUCH_MM);
    let on_curve = ends.untied.into_iter().filter(|u| matches!(u.touches, Touch::Curve { .. })).map(|u| u.end);
    ends.open.into_iter().chain(on_curve).map(|end| end.entity).collect()
}

/// Why `sketch` cannot carry a rib or a web, None when it has an open line.
pub fn refusal(doc: &Doc, sketch: &str) -> Option<String> {
    let e = Editor::open(doc, sketch)?;
    let closed = !e.regions().is_empty();
    open_curves(&e).is_empty().then(|| t(if closed { "tool.rib.onlyAreas" } else { "tool.rib.needLine" }))
}

fn start(kind: &str, doc: &Doc, s: &Selection) -> Result<Start, String> {
    let mut f = json!({"type": "rib", "kind": kind, "thickness": 2, "side": "center"});
    let picked = s.picks.iter().find_map(|p| match p {
        Pick::Sketch { feature } | Pick::Area { sketch: feature, .. } => Some(feature),
        _ => None,
    });
    match picked {
        Some(sketch) => {
            if let Some(why) = refusal(doc, sketch) {
                return Err(why);
            }
            f["sketch"] = json!(sketch);
        }
        None if crate::sketch::areas::shown_editors(doc, true, None).all(|e| open_curves(&e).is_empty()) => {
            return Err(t("tool.rib.needLine"));
        }
        None => {}
    }
    Ok(Start { feature: f, need: vec![LINE] })
}

pub fn rib(doc: &Doc, s: &Selection) -> Result<Start, String> {
    start("rib", doc, s)
}

pub fn web(doc: &Doc, s: &Selection) -> Result<Start, String> {
    start("web", doc, s)
}

pub fn centred(f: &Value) -> bool {
    !matches!(f.get("side").and_then(Value::as_str), Some("inside" | "outside"))
}

/// The middle of the wall's first open line, and the way its thickness grows off it: along the sketch normal for a
/// rib, to the left of the line for a web, the other way on the outside.
pub fn frame(doc: &Doc, f: &Value) -> Option<(Vec3, Vec3)> {
    let e = Editor::open(doc, f.get("sketch")?.as_str()?)?;
    let open = open_curves(&e);
    let named = f.get("curves").and_then(Value::as_array).filter(|a| !a.is_empty());
    let id = open.iter().find(|id| named.is_none_or(|a| a.iter().any(|c| c.as_str() == Some(id))))?;
    let line = polyline(e.solved.entities.iter().find(|x| x.id() == id)?)?;
    let (at, along) = middle(&line)?;
    let web = f.get("kind").and_then(Value::as_str) == Some("web");
    let n = if web { e.plane.to_3d(at + along.perp()) - e.plane.to_3d(at) } else { e.plane.n };
    let n = n.as_vec3().try_normalize()?;
    let outside = f.get("side").and_then(Value::as_str) == Some("outside");
    Some((e.plane.to_3d(at).as_vec3(), if outside { -n } else { n }))
}

fn middle(line: &[DVec2]) -> Option<(DVec2, DVec2)> {
    let mut left = line.windows(2).map(|w| w[0].distance(w[1])).sum::<f64>() / 2.0;
    for w in line.windows(2) {
        let long = w[0].distance(w[1]);
        if long > 0.0 && left <= long {
            let along = (w[1] - w[0]) / long;
            return Some((w[0] + along * left, along));
        }
        left -= long;
    }
    None
}

#[cfg(test)]
#[path = "rib_tests.rs"]
mod tests;
