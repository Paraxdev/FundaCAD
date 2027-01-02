//! The feature tools, featureStarters.ts: each makes its feature from what is selected and names the target field a
//! click picks into when the selection did not fill it. The viewport runs the session, the shell shows the card.

pub mod along;
#[cfg(test)]
#[path = "bodies_tests.rs"]
mod bodies_tests;
pub mod build;
pub mod carry;
#[cfg(test)]
#[path = "carry_tests.rs"]
mod carry_tests;
pub mod curve;
pub mod cutters;
pub mod datum;
pub mod freeform;
pub mod joint;
pub mod mechanism;
pub mod pipe;
pub mod rib;
pub mod run;
pub mod sketch_move;
mod sketch_walls;
mod starters;
#[cfg(test)]
#[path = "feature_starters_tests.rs"]
mod tests;
pub mod treatment;

use serde_json::{json, Map, Value};

pub use starters::face_x;
pub use starters::thread;
pub use starters::tool;
pub use starters::whole;
pub use starters::TOOLS;
pub use starters::{edge_at, from_points, points_held, points_needed, points_plane, Spot};
pub use starters::{fit, sources_extent, Fitted};
pub use starters::{offer, place, places, MIRROR_BODIES, PLANE_PICK};
pub use starters::{press, pull_axis, replace};

use crate::selection::{Pick, PickKind, Selection};

pub type Doc = Map<String, Value>;

/// A tool's feature before it is added, and the targets it cannot build without, in the order they are picked.
#[derive(Clone, Debug, PartialEq)]
pub struct Start {
    pub feature: Value,
    pub need: Vec<Target>,
}

impl Start {
    /// The first needed field the selection left short of picks.
    pub fn arm(&self) -> Option<Target> {
        self.need.iter().copied().find(|t| wanting(&self.feature, t.field))
    }
}

/// Tools kept off the command list until the view can show what they make.
pub const HELD: &[&str] = &[];

/// What a feature's field holds, `through.edge` being the `edge` inside `through`.
pub fn at<'a>(feature: &'a Value, field: &str) -> Option<&'a Value> {
    field.split('.').try_fold(feature, |v, key| v.get(key))
}

/// Writes a field `at` reads, or drops it for null.
fn put(feature: &mut Value, field: &str, value: Value) {
    let (inside, key) = field.rsplit_once('.').map_or((None, field), |(a, b)| (Some(a), b));
    let held = match inside {
        Some(k) => feature.get_mut(k),
        None => Some(feature),
    };
    let Some(f) = held.and_then(Value::as_object_mut) else { return };
    match value.is_null() {
        true => f.remove(key),
        false => f.insert(key.into(), value),
    };
}

/// Whether a feature's field holds nothing.
pub fn empty(feature: &Value, field: &str) -> bool {
    match at(feature, field) {
        None | Some(Value::Null) => true,
        Some(Value::Array(a)) => a.is_empty(),
        Some(Value::String(s)) => s.is_empty(),
        Some(_) => false,
    }
}

/// Whether a feature's field still needs a pick, a plugin's tool often more than one.
pub fn wanting(feature: &Value, field: &str) -> bool {
    empty(feature, field) || feature.as_object().is_some_and(|f| crate::plugins::lacks(f, field))
}

/// What a field holds, a single value as a list of one.
pub fn entries(doc: &Doc, id: &str, field: &str) -> Vec<Value> {
    match feature(doc, id).and_then(|f| at(f, field)) {
        Some(Value::Array(a)) => a.clone(),
        None | Some(Value::Null) => Vec::new(),
        Some(one) => vec![one.clone()],
    }
}

pub fn feature<'a>(doc: &'a Doc, id: &str) -> Option<&'a Value> {
    features(doc).iter().find(|f| f.get("id").and_then(Value::as_str) == Some(id))
}

pub fn index_of(doc: &Doc, id: &str) -> Option<usize> {
    features(doc).iter().position(|f| f.get("id").and_then(Value::as_str) == Some(id))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub field: &'static str,
    pub kind: PickKind,
    pub many: bool,
}

pub struct Tool {
    /// The command id, as the key table and the ribbon name it.
    pub id: &'static str,
    /// The catalog key of its name.
    pub label: &'static str,
    pub start: fn(&Doc, &Selection) -> Result<Start, String>,
}

/// The ids a new step may not take. A deleted step stays in the parameter targets, the tables of what is shown and the
/// map of the bodies it made, and a new step must not inherit any of them.
pub fn taken_ids(doc: &Doc) -> Vec<&str> {
    let defs = doc.get("paramDefs").and_then(Value::as_object).into_iter().flat_map(|d| d.values());
    let targets = defs.filter_map(|def| {
        let target = def.get("target")?;
        target.get("feature").or_else(|| target.get("sketch"))?.as_str()
    });
    let table = |key: &str| doc.get(key).and_then(Value::as_object).into_iter().flat_map(|t| t.keys());
    let shown = ["sketchVisibility", "planeVisibility"].into_iter().flat_map(table).map(String::as_str);
    let makers = table("bodyIds").filter_map(|k| fundacad_core::body_ids::maker(k));
    let own = features(doc).iter().filter_map(|f| f.get("id").and_then(Value::as_str));
    own.chain(targets).chain(shown).chain(makers).collect()
}

/// `f1`, `f2`, as FundaCAD 1's store.nextId: the count plus one, then up past any taken.
pub fn next_id(doc: &Doc) -> String {
    let ids = taken_ids(doc);
    let mut n = features(doc).len() + 1;
    while ids.contains(&format!("f{n}").as_str()) {
        n += 1;
    }
    format!("f{n}")
}

pub fn features(doc: &Doc) -> &[Value] {
    doc.get("features").and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// Adds `feature` at the rollback marker, which moves past it, as FundaCAD 1's addFeature.
pub fn insert(doc: &mut Doc, feature: Value) -> Result<(), String> {
    let list = doc.entry("features").or_insert_with(|| json!([]));
    let list = list.as_array_mut().ok_or("the document's features are not a list")?;
    let len = list.len();
    let rollback = doc.get("rollback").and_then(Value::as_u64).map(|r| r as usize);
    let at = rollback.map_or(len, |r| r.min(len));
    doc.get_mut("features").and_then(Value::as_array_mut).expect("made above").insert(at, feature);
    if let Some(r) = rollback.filter(|r| at <= *r) {
        doc.insert("rollback".into(), json!(r + 1));
    }
    Ok(())
}

/// FundaCAD 1's deleteSelectedFace for every face in `picks`, a step for each body, as a step's faces are all looked up on
/// its one body.
pub fn delete_faces(doc: &mut Doc, picks: &[Pick]) -> Result<(), String> {
    let mut bodies: Vec<(&str, Vec<Value>)> = Vec::new();
    for pick in picks {
        let (Pick::Face { body, .. }, Some(face)) = (pick, pick.selector()) else { continue };
        match bodies.iter_mut().find(|(b, _)| b == body) {
            Some((_, faces)) => faces.push(face),
            None => bodies.push((body, vec![face])),
        }
    }
    if bodies.is_empty() {
        return Err(crate::i18n::t("tool.deleteFace.needFace"));
    }
    for (body, mut faces) in bodies {
        let face = if faces.len() == 1 { faces.remove(0) } else { Value::Array(faces) };
        let id = next_id(doc);
        insert(doc, json!({"id": id, "type": "deleteFace", "face": face, "body": body}))?;
    }
    Ok(())
}

/// FundaCAD 1's duplicateBody, shifted in X so the copy is not hidden inside the original.
pub fn duplicate_body(doc: &mut Doc, body: &str) -> Result<String, String> {
    let id = next_id(doc);
    let copy =
        json!({"id": id, "type": "duplicate", "dx": 20, "dy": 0, "dz": 0, "rx": 0, "ry": 0, "rz": 0, "bodies": [body]});
    insert(doc, copy)?;
    Ok(id)
}

/// Replaces the entry at `index` of a feature's list `field`.
pub fn put_entry(doc: &mut Doc, id: &str, field: &str, index: usize, value: Value) -> Result<(), String> {
    if let Some(slot) = feature_mut(doc, id)?.get_mut(field).and_then(|l| l.get_mut(index)) {
        *slot = value;
    }
    Ok(())
}

pub(crate) fn value_mut<'a>(doc: &'a mut Doc, id: &str) -> Result<&'a mut Value, String> {
    doc.get_mut("features")
        .and_then(Value::as_array_mut)
        .and_then(|fs| fs.iter_mut().find(|f| f.get("id").and_then(Value::as_str) == Some(id)))
        .ok_or_else(|| format!("the document has no feature {id}"))
}

pub(crate) fn feature_mut<'a>(doc: &'a mut Doc, id: &str) -> Result<&'a mut Map<String, Value>, String> {
    value_mut(doc, id)?.as_object_mut().ok_or_else(|| format!("the document has no feature {id}"))
}

/// What a pick stores in a target field: a selector for a face or an edge, the id of a body.
pub fn entry(pick: &Pick) -> Option<Value> {
    match pick {
        Pick::Body { body } => Some(json!(body)),
        Pick::Area { sketch, point } => Some(json!({"sketch": sketch, "point": point})),
        Pick::Plane { id } => Some(json!({"plane": id})),
        Pick::Sketch { feature } => Some(json!(feature)),
        _ => pick.selector(),
    }
}

/// Adds `value` to a list field or sets a single one, or takes it out again when `drop`.
pub fn set_target(doc: &mut Doc, id: &str, field: &str, value: Value, many: bool, drop: bool) -> Result<(), String> {
    if field.contains('.') {
        put(value_mut(doc, id)?, field, if drop { Value::Null } else { value });
        return Ok(());
    }
    let f = feature_mut(doc, id)?;
    if !many {
        if drop && field == "profile" && f["type"] == "sweep" {
            f.remove("region");
        }
        match drop {
            true => f.remove(field),
            false => f.insert(field.into(), value),
        };
        return Ok(());
    }
    let mut list = match f.get(field) {
        Some(Value::Array(a)) => a.clone(),
        None | Some(Value::Null) => Vec::new(),
        Some(one) => vec![one.clone()],
    };
    match drop {
        true => list.retain(|v| v != &value),
        false if !list.contains(&value) => list.push(value),
        false => {}
    }
    f.insert(field.into(), Value::Array(list));
    Ok(())
}

/// The bodies the selection reaches, in the order first picked.
pub fn bodies(sel: &Selection) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    sel.picks.iter().filter_map(Pick::body).filter(|b| seen.insert(*b)).map(str::to_string).collect()
}

/// The feature `start` makes, given its id, and the field to pick into.
pub fn started(tool: &Tool, doc: &Doc, sel: &Selection) -> Result<(String, Start), String> {
    let start = match crate::plugins::forms::form(tool.id) {
        Some(f) => f.start(sel),
        None => (tool.start)(doc, sel)?,
    };
    Ok(stamped(doc, start))
}

/// `start` with the next free id on its feature.
pub fn stamped(doc: &Doc, mut start: Start) -> (String, Start) {
    let id = next_id(doc);
    let mut f = Map::new();
    f.insert("id".into(), json!(id));
    f.extend(start.feature.as_object().cloned().unwrap_or_default());
    start.feature = Value::Object(f);
    (id, start)
}
