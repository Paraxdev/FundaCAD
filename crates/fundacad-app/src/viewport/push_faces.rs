//! Press/Pull's Ctrl-click, as pressPullTool.ts: another face on the same body joins the push at the one distance.

#[cfg(test)]
#[path = "push_faces_tests.rs"]
mod tests;

use glam::Vec3;
use gpui::Context;
use serde_json::Value;

use super::Viewport;
use crate::selection::Pick;
use crate::tools;

/// How far off a pushed face's plane, in mm, a click still counts as on that face.
const ON_PLANE: f32 = 1e-3;

/// The press-pull `f` with `face` added, None for a face on another body or one already pushed. The shown model is
/// the preview with the stored faces moved by the distance, so a click on a stored face lies that far along its normal.
pub fn with_face(f: &Value, face: &Pick) -> Option<Value> {
    let Pick::Face { body, point, normal, .. } = face else { return None };
    let stored: Vec<Value> = match f.get("face")? {
        Value::Array(a) => a.clone(),
        one => vec![one.clone()],
    };
    let own = f.get("body").and_then(Value::as_str).or_else(|| stored.first()?.get("body")?.as_str());
    if own != Some(body.as_str()) {
        return None;
    }
    let d = f.get("distance").and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let (p, n) = (Vec3::from(*point), Vec3::from(*normal).normalize_or_zero());
    let pushed = |s: &Value| {
        let a = s.get("point")?.as_array()?;
        let at = Vec3::new(a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32);
        Some(((p - at).dot(n) - d).abs() < ON_PLANE)
    };
    if stored.iter().any(|s| pushed(s) == Some(true)) {
        return None;
    }
    let mut out = f.clone();
    out["face"] = Value::Array(stored.into_iter().chain(face.selector()).collect());
    Some(out)
}

/// A Ctrl-click on the running feature `f`: None when it is no Press/Pull, else the push with the face added, if any.
pub fn ctrl_push(f: &Value, face: Option<&Pick>) -> Option<Option<Value>> {
    if f.get("type").and_then(Value::as_str) != Some("press-pull") {
        return None;
    }
    Some(face.and_then(|p| with_face(f, p)))
}

impl Viewport {
    /// A Ctrl-click during a running Press/Pull is taken whatever it hits, so it never commits the push.
    pub(super) fn ctrl_push_face(&mut self, face: Option<&Pick>, cx: &mut Context<Self>) -> bool {
        let Some(id) = self.running().filter(|r| r.arm.is_none()).map(|r| r.feature.clone()) else { return false };
        let Some(f) = self.doc().and_then(|d| tools::feature(d, &id)) else { return false };
        let Some(next) = ctrl_push(f, face) else { return false };
        if let Some(next) = next {
            self.push_rings_take(&next);
            if let Err(e) = self.edit(move |d| tools::replace(d, &id, next.clone()), cx) {
                self.message = Some(e);
            }
        }
        true
    }
}
