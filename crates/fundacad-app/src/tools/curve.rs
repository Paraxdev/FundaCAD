//! Lines in space, the engine's `curve` feature: a 3D Curve runs through points picked on the model or typed, an
//! Intersection Curve where two parts cross, and a Bridge Curve joins two ends.

use glam::DVec3;
use serde_json::{json, Value};

use super::{build, cutters, feature_mut, Doc, Spot, Start, Target};
use crate::i18n;
use crate::selection::{Pick, PickKind, Selection};

/// A click goes through `add`, a point is kept as its place and what it follows, not as a selector.
pub const POINTS: Target = build::HOLE_POINTS;

/// The two an Intersection Curve crosses, each a body, a face or a plane, stored as a split stores what it cuts with.
pub const FIRST: Target = Target { field: "first", kind: PickKind::Body, many: false };
pub const SECOND: Target = Target { field: "second", kind: PickKind::Body, many: false };

/// The two ends a Bridge Curve joins, each an edge, a sketch curve or a curve in space with the end of it.
pub const FROM: Target = Target { field: "from", kind: PickKind::Edge, many: false };
pub const TO: Target = Target { field: "to", kind: PickKind::Edge, many: false };

/// How far beside the last point a typed one starts.
const STEP: f64 = 10.0;

pub fn start(_: &Doc, _: &Selection) -> Result<Start, String> {
    Ok(Start { feature: json!({"type": "curve", "points": []}), need: vec![POINTS] })
}

/// Between what is picked, a face or an edge stands for its body.
pub fn cross(_: &Doc, s: &Selection) -> Result<Start, String> {
    let mut f = json!({"type": "curve", "kind": "cross"});
    let sides = s.picks.iter().filter_map(|p| match p {
        Pick::Plane { .. } => cutters::entry(p),
        _ => Some(json!({"body": p.body()?})),
    });
    for side in sides {
        let first = f.get(FIRST.field);
        if first.is_none() {
            f[FIRST.field] = side;
        } else if first.and_then(|first| refuses(first, &side)).is_none() {
            f[SECOND.field] = side;
            break;
        }
    }
    Ok(Start { feature: f, need: vec![FIRST, SECOND] })
}

pub fn bridge(_: &Doc, _: &Selection) -> Result<Start, String> {
    Ok(Start { feature: json!({"type": "curve", "kind": "bridge"}), need: vec![FROM, TO] })
}

/// The picks a curve of the kind of `f` cannot do without.
pub fn needs(f: &Value) -> Vec<Target> {
    match kind(f) {
        "cross" => vec![FIRST, SECOND],
        "bridge" => vec![FROM, TO],
        _ => vec![POINTS],
    }
}

/// The sketch or curve in space an end of a bridge is on, None for an edge.
pub fn step_of(end: &Value) -> Option<&str> {
    end.get("curve").or_else(|| end.get("entity").and(end.get("sketch")))?.as_str()
}

/// Whether `field` holds one of the two that cross.
pub fn crosses(field: &str) -> bool {
    [FIRST.field, SECOND.field].contains(&field)
}

/// Why `value` cannot cross `other`.
fn refuses(other: &Value, value: &Value) -> Option<String> {
    let plane = |v: &Value| cutters::kind(v) == Some(PickKind::Plane);
    match other == value {
        _ if plane(other) && plane(value) => Some(i18n::t("tool.curve.twoPlanes")),
        true => Some(i18n::t("tool.curve.sameBody")),
        false => None,
    }
}

/// Why the curve `f` cannot take `value` in `field`.
pub fn refuse(f: &Value, field: &str, value: &Value) -> Option<String> {
    let other = needs(f).into_iter().find(|t| t.field != field)?;
    let other = f.get(other.field)?;
    match crosses(field) {
        true => refuses(other, value),
        false => (other == value).then(|| i18n::t("tool.curve.sameEnd")),
    }
}

pub fn kind(f: &Value) -> &str {
    f.get("kind").and_then(Value::as_str).unwrap_or("points")
}

pub fn is(f: &Value) -> bool {
    f.get("type").and_then(Value::as_str) == Some("curve")
}

pub fn points(f: &Value) -> &[Value] {
    f.get("points").and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// How many points it takes to draw `f`.
pub fn least(f: &Value) -> usize {
    match f.get("closed") == Some(&Value::Bool(true)) {
        true => 3,
        false => 2,
    }
}

pub fn stands(f: &Value) -> bool {
    is(f)
        && match kind(f) {
            "points" => points(f).len() >= least(f),
            _ => !needs(f).iter().any(|t| super::empty(f, t.field)),
        }
}

/// Whether what the point sits on moves it, a typed one moves by its numbers.
pub fn follows(p: &Value) -> bool {
    p.get("on").is_some_and(|v| !v.is_null())
}

pub fn add(doc: &mut Doc, id: &str, spot: &Spot) -> Result<(), String> {
    // A parameter outlives the point it drove until the table is next worked out, and would drive a new one of its id.
    let defs = doc.get("paramDefs").and_then(Value::as_object).into_iter().flat_map(|d| d.values());
    let fields = defs.filter(|d| d["target"]["feature"] == id).filter_map(|d| d["target"]["field"].as_str());
    let aimed = fields.filter_map(|f| f.strip_prefix("points.p")?.split('.').next()?.parse::<u32>().ok()).max();
    let f = feature_mut(doc, id)?;
    let list = f.entry("points").or_insert_with(|| json!([]));
    let list = list.as_array_mut().ok_or("points is no list")?;
    let last = list.iter().filter_map(|p| p.get("id")?.as_str()?.strip_prefix('p')?.parse::<u32>().ok()).max();
    let last = last.max(aimed);
    let [x, y, z] = build::round(spot.at.to_array());
    let mut p = json!({"id": format!("p{}", last.unwrap_or(0) + 1), "x": x, "y": y, "z": z});
    if let Some(on) = &spot.by {
        p["on"] = on.clone();
    }
    list.push(p);
    Ok(())
}

/// Where a typed point starts, beside the `last` one.
pub fn typed_after(last: Option<DVec3>) -> Spot {
    Spot { at: last.map_or(DVec3::ZERO, |p| p + DVec3::X * STEP).as_vec3(), by: None }
}

#[cfg(test)]
#[path = "curve_tests.rs"]
mod tests;
