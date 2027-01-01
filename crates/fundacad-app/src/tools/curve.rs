//! 3D Curve: a line in space through points picked on the model or typed, the engine's `curve` feature.

use glam::DVec3;
use serde_json::{json, Value};

use super::{build, feature_mut, Doc, Spot, Start, Target};
use crate::selection::Selection;

/// A click goes through `add`, a point is kept as its place and what it follows, not as a selector.
pub const POINTS: Target = build::HOLE_POINTS;

/// How far beside the last point a typed one starts.
const STEP: f64 = 10.0;

pub fn start(_: &Doc, _: &Selection) -> Result<Start, String> {
    Ok(Start { feature: json!({"type": "curve", "points": []}), need: vec![POINTS] })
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
    is(f) && points(f).len() >= least(f)
}

/// Whether what the point sits on moves it, a typed one moves by its numbers.
pub fn follows(p: &Value) -> bool {
    p.get("on").is_some_and(|v| !v.is_null())
}

pub fn add(doc: &mut Doc, id: &str, spot: &Spot) -> Result<(), String> {
    let f = feature_mut(doc, id)?;
    let list = f.entry("points").or_insert_with(|| json!([]));
    let list = list.as_array_mut().ok_or("points is no list")?;
    let last = list.iter().filter_map(|p| p.get("id")?.as_str()?.strip_prefix('p')?.parse::<u32>().ok()).max();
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
