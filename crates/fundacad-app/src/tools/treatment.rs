//! FundaCAD 1's one Fillet / Chamfer tool over the document's two feature types: Tab flips a running blend between
//! them in place, the size carried over, as edgeFeatureTool.ts flipKind and edgeDragMath.ts switchTreatment.

#[cfg(test)]
#[path = "treatment_tests.rs"]
mod tests;

use serde_json::{Map, Value};

use crate::i18n::tr;

/// The fields only one treatment has, kept aside while the other shows so a Tab back finds them, as FC1's profile
/// and continuity survive a flip to chamfer and back.
const FILLET_OWN: [&str; 4] = ["radius", "profile", "continuity", "sizeType"];
const CHAMFER_OWN: [&str; 3] = ["distance", "distance2", "chamferType"];

/// The run's heading of the tools that start a fillet or a chamfer, FC1's one command.
pub fn title(tool: &str) -> Option<&'static str> {
    matches!(tool, "fillet" | "chamfer").then_some("tool.family.filletChamfer")
}

pub fn is_blend(ty: &str) -> bool {
    matches!(ty, "fillet" | "chamfer")
}

/// The size field of a blend type, treatmentField.
pub fn size_field(ty: &str) -> &'static str {
    if ty == "chamfer" {
        "distance"
    } else {
        "radius"
    }
}

/// `f` as the other treatment and the fields it set aside, `kept` those a former flip set aside. Refused when the size
/// is an expression, FC1's paramBlocked.
pub fn flip(f: &Value, kept: Option<&Value>) -> Result<(Value, Value), String> {
    let mut f = f.as_object().cloned().ok_or("the feature is not an object")?;
    let ty = f.get("type").and_then(Value::as_str).unwrap_or_default().to_string();
    if !is_blend(&ty) {
        return Err(format!("a {ty} has no treatment to flip"));
    }
    let (own, next) = if ty == "fillet" { (&FILLET_OWN[..], "chamfer") } else { (&CHAMFER_OWN[..], "fillet") };
    let from = size_field(&ty);
    let size = match f.get(from) {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_f64().ok_or_else(|| tr!("tool.fillet.paramDriven", field = from))?),
    };
    let mut aside = Map::new();
    for k in own {
        if let Some(v) = f.remove(*k) {
            aside.insert((*k).into(), v);
        }
    }
    let to = size_field(next);
    for (k, v) in kept.and_then(Value::as_object).into_iter().flatten() {
        if k != to {
            f.insert(k.clone(), v.clone());
        }
    }
    f.insert("type".into(), next.into());
    if let Some(size) = size {
        f.insert(to.into(), size.into());
    }
    Ok((Value::Object(f), Value::Object(aside)))
}

/// The edges a blend holds, a lone selector counting as one.
pub fn edge_count(f: &Value) -> usize {
    match f.get("edges") {
        Some(Value::Array(a)) => a.len(),
        None | Some(Value::Null) => 0,
        Some(_) => 1,
    }
}
