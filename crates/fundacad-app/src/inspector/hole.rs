//! The dimensions a hole's type, size and fit write into it, from the engine's own tables.

pub use fundacad_core::hole_standards::SIZES as HOLE_SIZES;
use fundacad_core::hole_standards::{self, INSERT_LEAD_IN};
use serde_json::{Map, Value};

use super::options::Patch;

/// Hole dimensions by field, in the order the standard defines them.
type Dims = Vec<(&'static str, f64)>;

fn get(d: &Dims, key: &str) -> Option<f64> {
    d.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

fn set(d: &mut Dims, key: &'static str, v: f64) {
    match d.iter_mut().find(|(k, _)| *k == key) {
        Some(slot) => slot.1 = v,
        None => d.push((key, v)),
    }
}

/// What the standard says for these choices, as the engine reads them. A dimension it does not define (an M8 insert,
/// any custom hole) is absent.
fn standard_dims(hole_type: &str, standard: Option<&str>, size: Option<&str>, fit: Option<&str>) -> Dims {
    let d = hole_standards::standard_dims(hole_type, standard, size, fit);
    let named = [
        ("diameter", d.diameter),
        ("depth", d.depth),
        ("leadIn", d.lead_in),
        ("cbDiameter", d.cb_diameter),
        ("cbDepth", d.cb_depth),
        ("csDiameter", d.cs_diameter),
        ("csAngle", d.cs_angle),
    ];
    named.into_iter().filter_map(|(k, v)| Some((k, v?))).collect()
}

/// The bore a hole is made with: its own diameter, else what its standard says.
pub fn diameter(f: &Value) -> f64 {
    let s = |k: &str| f.get(k).and_then(Value::as_str);
    let own = f.get("diameter").and_then(Value::as_f64).filter(|d| *d > 0.);
    let std = || get(&standard_dims(s("holeType").unwrap_or("simple"), s("standard"), s("size"), s("fit")), "diameter");
    own.or_else(std).unwrap_or(3.)
}

fn round2(v: f64) -> f64 {
    (v * 100.).round() / 100.
}

/// Stand-ins for a hole with no standard behind it, scaled off its diameter, so switching a custom hole to a
/// counterbore never leaves a row empty.
fn custom_dims(hole_type: &str, d: f64) -> Dims {
    match hole_type {
        "counterbore" => vec![("cbDiameter", round2(d * 1.9)), ("cbDepth", round2(d))],
        "countersink" => vec![("csDiameter", round2(d * 2.)), ("csAngle", 90.)],
        "insert" => vec![("leadIn", INSERT_LEAD_IN)],
        _ => vec![],
    }
}

/// A size, type or standard rewrites every dimension its standard defines, a fit only the diameter. A stand-in fills
/// only absent dimensions, and one a parameter drives (`bound`) is never touched.
pub fn choice_patch(f: &Map<String, Value>, field: &str, value: &Value, bound: impl Fn(&str) -> bool) -> Patch {
    let mut patch = Map::new();
    patch.insert(field.to_string(), value.clone());
    if !["holeType", "standard", "size", "fit", "extent"].contains(&field) {
        return into_patch(patch);
    }
    let mut next = f.clone();
    next.insert(field.to_string(), value.clone());
    let s = |m: &Map<String, Value>, k: &str| m.get(k).and_then(Value::as_str).map(str::to_string);
    let hole_type = s(&next, "holeType").unwrap_or_else(|| "simple".into());
    if hole_type == "insert" && s(&next, "extent").as_deref() == Some("through") {
        next.insert("extent".into(), "blind".into());
        patch.insert("extent".into(), "blind".into());
    }
    let standard = s(&next, "standard");
    let std = if hole_type == "insert" || standard.as_deref() != Some("custom") {
        standard_dims(&hole_type, standard.as_deref(), s(&next, "size").as_deref(), s(&next, "fit").as_deref())
    } else {
        Dims::new()
    };
    let d = get(&std, "diameter").or(next.get("diameter").and_then(Value::as_f64)).unwrap_or(3.);
    let overwrite: Vec<&str> = match field {
        "fit" => vec!["diameter"],
        "extent" => vec![],
        _ => std.iter().map(|(k, _)| *k).collect(),
    };
    let mut fill = custom_dims(&hole_type, d);
    if s(&next, "extent").as_deref() != Some("through") {
        set(&mut fill, "depth", get(&std, "depth").unwrap_or(round2(2. * d)));
    }
    for k in overwrite {
        if let Some(v) = get(&std, k).filter(|_| !bound(k)) {
            patch.insert(k.into(), crate::document::number(v));
        }
    }
    for (k, v) in fill {
        if !next.contains_key(k) && !patch.contains_key(k) && !bound(k) {
            patch.insert(k.into(), crate::document::number(v));
        }
    }
    into_patch(patch)
}

fn into_patch(m: Map<String, Value>) -> Patch {
    m.into_iter().map(|(k, v)| (k, Some(v))).collect()
}

/// Whether a hole row means anything given the hole's other fields.
pub fn field_applies(field: &str, v: &Map<String, Value>) -> bool {
    let s = |k: &str| v.get(k).and_then(Value::as_str);
    let hole_type = s("holeType").unwrap_or("simple");
    let insert = hole_type == "insert";
    let blind = insert || s("extent") != Some("through");
    match field {
        "standard" | "extent" => !insert,
        "size" => insert || s("standard") != Some("custom"),
        "fit" => !insert && s("standard").unwrap_or("clearance") == "clearance",
        "depth" => blind,
        "drillPoint" => blind && !insert,
        "tapped" => !insert && s("standard") == Some("tap"),
        "cbDiameter" | "cbDepth" => hole_type == "counterbore",
        "csDiameter" | "csAngle" => hole_type == "countersink",
        "leadIn" => insert,
        _ => true,
    }
}
