//! FundaCAD 1's maybeDivideFace: a sketch on a body face whose curves close no area but cross the face divides it, so
//! the pieces can be picked and pushed apart.

use serde_json::{json, Map, Value};

use super::{arrange, feature, fresh_id, Editor};

#[cfg(test)]
#[path = "divide_tests.rs"]
mod tests;

impl Editor {
    /// Whether the curves drawn here cut the face the sketch lies on.
    pub fn divides_face(&self, doc: &Map<String, Value>) -> bool {
        let Some(face) = feature(doc, &self.feature).and_then(|f| f.get("face")).filter(|f| !f.is_null()) else {
            return false;
        };
        let text = self.entities.iter().any(|e| e["type"] == "text" && e["construction"] != true);
        let drawn = self.arrangement();
        if text || drawn.groups.is_empty() || !drawn.regions.is_empty() {
            return false;
        }
        let body = face["body"].as_str();
        let of_face = self.plane_edges.iter().filter(|e| body.is_none_or(|b| e.body == b));
        let outline: Vec<arrange::Group> = of_face
            .map(|e| if e.poly.len() > 2 { arrange::Group::curved(&e.poly) } else { arrange::Group::of(&e.poly) })
            .collect();
        arrange::divides(&drawn.groups, &outline)
    }
}

/// Whether finishing the sketch `id` may divide its face: nothing was built after it yet, and nothing the rollback
/// marker holds back uses it, a division neither.
pub fn is_last(doc: &Map<String, Value>, id: &str) -> bool {
    let all = crate::tools::features(doc);
    let at = doc.get("rollback").and_then(Value::as_u64).map_or(all.len(), |r| all.len().min(r as usize));
    let (built, later) = all.split_at(at);
    built.last().is_some_and(|f| f["id"] == id) && later.iter().all(|f| f["sketch"] != id)
}

pub fn add(doc: &mut Map<String, Value>, sketch: &str) -> Result<(), String> {
    let id = fresh_id("imprint", &crate::tools::taken_ids(doc));
    crate::tools::insert(doc, json!({"id": id, "type": "imprint", "sketch": sketch}))
}
