//! The Joint step's document side: the two face picks that make it, and the values its handles place.

#[cfg(test)]
#[path = "joint_tests.rs"]
mod tests;

use serde_json::{json, Map, Value};

use super::{feature, feature_mut, Doc, Start, Target};
use crate::i18n;
use crate::selection::{PickKind, Selection};

pub const MATE: Target = Target { field: "mate", kind: PickKind::Face, many: false };
pub const TO: Target = Target { field: "to", kind: PickKind::Face, many: false };
pub const VALUES: [&str; 2] = ["offset", "angle"];

/// Nothing is taken from the selection, as which of two selected faces moves cannot be told.
pub fn start(_: &Doc, _: &Selection) -> Result<Start, String> {
    Ok(Start { feature: json!({"type": "joint", "mode": "rigid"}), need: vec![MATE, TO] })
}

pub fn is(f: &Value) -> bool {
    f.get("type").and_then(Value::as_str) == Some("joint")
}

fn body_of(side: Option<&Value>) -> Option<&str> {
    side?.get("body")?.as_str().filter(|b| !b.is_empty())
}

/// The `{body, face}` a clicked face fills one side with. The mating side names the moving body too.
pub(super) fn side(doc: &mut Doc, id: &str, field: &str, face: Value) -> Result<Value, String> {
    let body = body_of(Some(&face)).ok_or_else(|| i18n::t("tool.joint.noBody"))?.to_string();
    let other = if field == MATE.field { TO.field } else { MATE.field };
    if feature(doc, id).and_then(|f| body_of(f.get(other))) == Some(body.as_str()) {
        return Err(i18n::t("tool.joint.sameBody"));
    }
    if field == MATE.field {
        feature_mut(doc, id)?.insert("moving".into(), json!(body));
    }
    Ok(json!({"body": body, "face": face}))
}

/// The face a joint's side holds or the edge a bridge joins, any other entry as it is.
pub fn face_of(entry: &Value) -> &Value {
    entry.get("face").or_else(|| entry.get("edge")).filter(|f| f.is_object()).unwrap_or(entry)
}

/// The placed offset and angle, None when either follows a parameter or an expression, which a drag cannot write.
pub fn values(doc: &Doc, id: &str) -> Option<[f64; 2]> {
    let f = feature(doc, id).filter(|f| is(f))?;
    let read = |field: &str| match f.get(field) {
        _ if crate::inspector::bound(doc, id, field) => None,
        None | Some(Value::Null) => Some(0.0),
        Some(v) => v.as_f64().filter(|v| v.is_finite()),
    };
    Some([read(VALUES[0])?, read(VALUES[1])?])
}

/// A value of 0 is not kept.
pub(super) fn drop_zeros(doc: &mut Doc, id: &str) {
    let Some(f) = feature(doc, id).filter(|f| is(f)) else { return };
    let zero = VALUES.map(|v| f.get(v).and_then(Value::as_f64) == Some(0.0));
    let Ok(f) = feature_mut(doc, id) else { return };
    for (field, _) in VALUES.iter().zip(zero).filter(|(_, zero)| *zero) {
        f.remove(*field);
    }
}

/// The joint's axis from a build's result, as origin and unit direction.
pub fn axis(result: &Map<String, Value>, id: &str) -> Option<(glam::DVec3, glam::DVec3)> {
    let mark = result.get("datumMarks")?.get(id)?;
    let at = |field: &str| {
        let a = mark.get(field)?.as_array()?;
        let v = glam::DVec3::new(a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?);
        v.is_finite().then_some(v)
    };
    Some((at("origin")?, at("dir")?.try_normalize()?))
}
