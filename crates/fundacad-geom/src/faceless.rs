//! A body the kernel hands back with no faces, as it does for a sketch 1e8 mm out: nothing of it draws, so the step that
//! made it has failed, though no call reported it.

#[cfg(test)]
#[path = "faceless_tests.rs"]
mod tests;

use serde_json::Value;

use crate::builder::{strip_key_suffix, FeatureError, Rebuild};
use crate::mesh::FACELESS;

/// The furthest a point of a sketch may be typed, in mm.
const FAR: f64 = 1e6;
const COORDS: [&str; 8] = ["x", "y", "x1", "y1", "x2", "y2", "mx", "my"];

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

/// Whether the sketch the step `id` is drawn from, or is, reaches past `FAR`.
fn sketch_too_far(id: &str, doc: &Value) -> bool {
    let steps = list(&doc["features"]);
    let step = |id: &Value| steps.iter().find(|f| f["id"] == *id);
    let Some(maker) = step(&id.into()) else { return false };
    let Some(sketch) = [Some(maker), step(&maker["sketch"])].into_iter().flatten().find(|f| f["type"] == "sketch")
    else {
        return false;
    };
    let far = |v: &Value| {
        let n = v.as_f64().or_else(|| doc["parameters"][v.as_str()?].as_f64());
        n.is_some_and(|n| n.abs() > FAR)
    };
    let points = |e: &Value| [list(&e["points"]), list(&e["poles"])].concat();
    list(&sketch["plane"]["origin"]).iter().chain(list(&sketch["at"])).any(far)
        || list(&sketch["entities"])
            .iter()
            .any(|e| COORDS.iter().any(|k| far(&e[*k])) || points(e).iter().any(|p| far(&p["x"]) || far(&p["y"])))
}

/// The newest step the id map credits with the body.
fn maker_of(body: &str, r: &Rebuild, doc: &Value) -> Option<String> {
    let steps = list(&doc["features"]);
    let at = |id: &str| steps.iter().position(|f| f["id"] == id);
    let made = r.body_ids.iter().filter(|(_, id)| *id == body).map(|(key, _)| strip_key_suffix(key));
    made.filter_map(|id| Some((at(id)?, id))).max().map(|(_, id)| id.to_owned())
}

/// The failures of the steps behind the bodies marked `FACELESS` in `failed`, one a step and none where it already has
/// one.
pub(crate) fn errors(failed: &[Value], r: &Rebuild, doc: &Value) -> Vec<FeatureError> {
    let mut out: Vec<FeatureError> = Vec::new();
    for body in failed.iter().filter_map(|f| f.get(FACELESS)?.as_str()) {
        let feature_id = maker_of(body, r, doc);
        if r.errors.iter().chain(&out).any(|e| e.feature_id == feature_id) {
            continue;
        }
        let mut message = "The body came out with no faces, so there is nothing to show.".to_owned();
        if feature_id.as_deref().is_some_and(|id| sketch_too_far(id, doc)) {
            message.push_str(" Move the sketch within 1 km of the origin.");
        }
        out.push(FeatureError { feature_id, message, code: None, detail: None, searching: false });
    }
    out
}
