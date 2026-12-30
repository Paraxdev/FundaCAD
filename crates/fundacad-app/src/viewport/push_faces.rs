//! The face tools' Ctrl-click, as pressPullTool.ts and faceOffsetTool.ts: another face joins at the one value.

#[cfg(test)]
#[path = "push_faces_tests.rs"]
mod tests;

use std::collections::HashSet;
use std::sync::Arc;

use fundacad_client::Body;
use glam::Vec3;
use gpui::Context;
use serde_json::{json, Value};

use super::face_runs::run_in;
use super::gizmo::{draft_delta, draft_lever, push_key};
use super::resolve::closest_on_triangle;
use super::Viewport;
use crate::i18n;
use crate::selection::{Pick, PickKind};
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

const FACE_TOOLS: [&str; 4] = ["shell", "draft", "offsetFace", "thicken"];

/// How far off a face of the model before the preview, in mm, a click still counts as on it, past the difference
/// between two meshes of one curved face.
const ON_MODEL: f32 = 0.02;

fn face_tool(f: &Value) -> Option<&str> {
    f.get("type").and_then(Value::as_str).filter(|t| FACE_TOOLS.contains(t))
}

/// Whether the armed pick is a face tool's first.
pub(super) fn awaits_first(r: &tools::run::Run, d: &tools::Doc) -> bool {
    r.arm.is_some_and(|a| a.field == "faces" && a.kind == PickKind::Face)
        && tools::feature(d, &r.feature).is_some_and(|f| face_tool(f).is_some() && tools::empty(f, "faces"))
}

/// As faceOffsetTool.ts takeFaces, the first face ends the pick, so the preview and its arrow show. The feature takes
/// the body and the pull axis its starter would read off a face picked before it.
pub(super) fn first_face_picked(r: &mut tools::run::Run, d: &mut tools::Doc, face: &Pick) {
    let Some(mut f) = tools::feature(d, &r.feature).filter(|f| !tools::empty(f, "faces")).cloned() else { return };
    if let Pick::Face { body, normal, .. } = face {
        match face_tool(&f) {
            Some("offsetFace" | "thicken") => f["body"] = json!(body),
            Some("draft") => f["axis"] = json!(tools::pull_axis(*normal)),
            _ => {}
        }
    }
    // The feature is there, it was just read.
    let _ = tools::replace(d, &r.feature, f);
    r.set_arm(d, None);
}

struct Tri {
    face: u32,
    corners: [Vec3; 3],
    normal: Vec3,
}

fn triangles(b: &Body) -> impl Iterator<Item = Tri> + '_ {
    let at = |i: u32| b.positions.get(i as usize * 3..i as usize * 3 + 3).map(Vec3::from_slice);
    b.indices.chunks_exact(3).zip(&b.face_ids).filter_map(move |(t, face)| {
        let [p, q, r] = [at(t[0])?, at(t[1])?, at(t[2])?];
        Some(Tri { face: *face, corners: [p, q, r], normal: (q - p).cross(r - p).try_normalize()? })
    })
}

fn nearest(b: &Body, p: Vec3) -> Option<(Tri, f32)> {
    let off = |t: &Tri| closest_on_triangle(p, t.corners[0], t.corners[1], t.corners[2]).distance(p);
    triangles(b).map(|t| (off(&t), t)).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(d, t)| (t, d))
}

/// The middle of the largest triangle of `face`.
fn centre(b: &Body, face: u32) -> Option<Vec3> {
    let area = |t: &Tri| (t.corners[1] - t.corners[0]).cross(t.corners[2] - t.corners[0]).length();
    let largest = triangles(b).filter(|t| t.face == face).max_by(|x, y| area(x).total_cmp(&area(y)))?;
    Some(largest.corners.iter().sum::<Vec3>() / 3.0)
}

fn point_of(s: &Value) -> Option<Vec3> {
    let a: Vec<f32> = s.get("point")?.as_array()?.iter().filter_map(Value::as_f64).map(|c| c as f32).collect();
    (a.len() == 3).then(|| Vec3::from_slice(&a))
}

/// The outward normal the face `selector` means has on `model`.
pub(super) fn normal_before(model: &[Arc<Body>], selector: &Value) -> Option<Vec3> {
    let id = selector.get("body")?.as_str()?;
    nearest(model.iter().find(|b| b.id == id)?, point_of(selector)?).map(|(t, _)| t.normal)
}

/// How far the preview of `f` moved a picked face of `b` along its normal, at the height of `p`.
fn moved(f: &Value, b: &Body, p: Vec3) -> f32 {
    let num = |k: &str| f.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    match face_tool(f) {
        Some("shell") | None => 0.0,
        Some("draft") => {
            let low = b.positions.chunks_exact(3).map(Vec3::from_slice).reduce(Vec3::min).unwrap_or_default();
            let axis = f.get("axis").and_then(Value::as_str).unwrap_or("Z");
            draft_delta(num("angle"), draft_lever(p, low, axis)) as f32
        }
        // Grown both ways, the outer side is the one in sight.
        Some("thicken") if f.get("symmetric").and_then(Value::as_bool) == Some(true) => num("thickness").abs() as f32,
        _ => num(push_key(f)) as f32,
    }
}

/// The face of `b`, the body before the preview of `f`, that a click at `p` on the preview means, `held` being the
/// picked ones, and a point on it. None for a spot only the preview has.
fn meant(f: &Value, b: &Body, held: &[u32], p: Vec3, n: Vec3) -> Option<(u32, Vec3)> {
    let shell = face_tool(f) == Some("shell");
    let slack = match shell {
        true => ON_MODEL.min(f.get("thickness").and_then(Value::as_f64).map_or(ON_MODEL, |t| t.abs() as f32 * 0.5)),
        false => ON_MODEL,
    };
    let by = moved(f, b, p);
    let mut best: Option<(f32, u32, Vec3)> = None;
    for t in triangles(b) {
        let held = held.contains(&t.face);
        // A drafted face leans up to 60 degrees off its old normal.
        if t.normal.dot(n) < if held { 0.45 } else { 0.9 } {
            continue;
        }
        let shifts = if held { &[0.0, by][..] } else { &[0.0][..] };
        for q in shifts.iter().map(|s| p - t.normal * *s) {
            if (q - t.corners[0]).dot(t.normal).abs() > slack {
                continue;
            }
            let on = closest_on_triangle(q, t.corners[0], t.corners[1], t.corners[2]);
            let off = on.distance(q);
            if best.is_none_or(|(d, ..)| off < d) {
                let inside = (t.corners[0] + t.corners[1] + t.corners[2]) / 3.0;
                best = Some((off, t.face, if off <= slack { q } else { inside }));
            }
        }
    }
    match best {
        Some((off, face, at)) if !shell || off <= slack => Some((face, at)),
        _ if shell => None,
        // The engine reads a pick on the model before the preview, so this is the face it would take.
        _ => nearest(b, p).map(|(t, _)| (t.face, (t.corners[0] + t.corners[1] + t.corners[2]) / 3.0)),
    }
}

/// What a Ctrl-click does to a running face tool.
#[derive(Debug, PartialEq)]
pub enum Tap {
    Set(Value),
    Say(&'static str),
    Nothing,
}

/// A Ctrl-click on `face` of the preview of `f`, `before` the bodies without it: the face joins or, when picked
/// already, leaves, never the last one. None when `f` is no Shell, Draft, Offset Face or Thicken.
pub fn tap_face(f: &Value, before: &[Arc<Body>], face: Option<&Pick>, divides: &HashSet<String>) -> Option<Tap> {
    let ty = face_tool(f)?;
    let Some(Pick::Face { body, point, normal, face: shown }) = face else { return Some(Tap::Nothing) };
    let stored: Vec<Value> = match f.get("faces") {
        Some(Value::Array(a)) => a.clone(),
        Some(Value::Null) | None => Vec::new(),
        Some(one) => vec![one.clone()],
    };
    let named = |s: &Value| s.get("body").and_then(Value::as_str).map(str::to_owned);
    let own = named(f).or_else(|| stored.first().and_then(named));
    let find = |id: &str| before.iter().find(|b| b.id == id);
    // A thickened face may stand on a body only the preview has.
    let id = match find(body) {
        None if ty != "shell" => own.clone().unwrap_or_else(|| body.clone()),
        _ => body.clone(),
    };
    if ty != "shell" && own.as_ref().is_some_and(|o| *o != id) {
        return Some(Tap::Say("tool.offsetFace.oneBody"));
    }
    let Some(b) = find(&id) else { return Some(Tap::Nothing) };
    let on = |s: &Value| {
        let here = named(s).or_else(|| own.clone()).is_none_or(|o| o == id);
        point_of(s).filter(|_| here).and_then(|p| nearest(b, p)).map(|(t, _)| t.face)
    };
    let held: Vec<u32> = stored.iter().filter_map(on).collect();
    let Some((hit, at)) = meant(f, b, &held, Vec3::from(*point), Vec3::from(*normal).normalize_or_zero()) else {
        return Some(Tap::Say("tool.offsetFace.inside"));
    };
    let mut faces = stored;
    let run = run_in(b, hit, divides);
    if held.iter().any(|h| run.contains(h)) {
        faces.retain(|s| on(s).is_none_or(|f| !run.contains(&f)));
        if faces.is_empty() {
            return Some(Tap::Nothing);
        }
    } else {
        let entry =
            |at: Vec3| Pick::Face { body: id.clone(), face: *shown, point: at.to_array(), normal: *normal }.selector();
        faces.extend(entry(at));
        if ty == "thicken" {
            faces.extend(run.iter().filter(|&&f| f != hit).filter_map(|&f| entry(centre(b, f)?)));
        }
    }
    let mut out = f.clone();
    out["faces"] = Value::Array(faces);
    Some(Tap::Set(out))
}

impl Viewport {
    pub(super) fn takes_faces(&self) -> bool {
        let f = self.running().and_then(|r| tools::feature(self.doc()?, &r.feature));
        f.is_some_and(|f| face_tool(f).is_some() || ctrl_push(f, None).is_some())
    }

    /// A Ctrl-click during a running face tool is taken whatever it hits, so it never commits.
    pub(super) fn ctrl_push_face(&mut self, face: Option<&Pick>, cx: &mut Context<Self>) -> bool {
        let Some(id) = self.running().filter(|r| r.arm.is_none()).map(|r| r.feature.clone()) else { return false };
        let Some(f) = self.doc().and_then(|d| tools::feature(d, &id)) else { return false };
        if self.takes_faces() {
            cx.emit(super::PopupPicked);
        }
        let next = match tap_face(f, self.before_model.as_deref().unwrap_or(&self.built), face, &self.scene.divides) {
            Some(Tap::Set(next)) => Some(next),
            Some(Tap::Say(key)) => {
                self.say(i18n::t(key), cx);
                return true;
            }
            Some(Tap::Nothing) => return true,
            None => match ctrl_push(f, face) {
                Some(next) => next,
                None => return false,
            },
        };
        if let Some(next) = next {
            self.push_rings_take(&next);
            if let Err(e) = self.edit(move |d| tools::replace(d, &id, next.clone()), cx) {
                self.refuse(e, cx);
            }
        }
        true
    }
}
