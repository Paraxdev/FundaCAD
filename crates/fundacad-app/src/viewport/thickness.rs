//! The material behind a flat face, as FundaCAD 1's viewport.thicknessBehind reads it for Offset Face's Total.

#[cfg(test)]
#[path = "thickness_tests.rs"]
mod tests;

use std::cell::RefCell;

use glam::Vec3;
use serde_json::Value;

use super::pick::intersect;
use super::scene::SceneBody;
use super::Viewport;
use crate::tools;

const EPS: f32 = 1e-3;
/// How far a vertex normal may lean off the face normal and still count as flat.
const FLAT: f32 = 1e-3;

/// The wall or floor thickness behind `at` against its outward `normal`: the first triangle of `body` the inward ray
/// leaves the solid through, past `EPS`. None with no hit.
pub fn thickness_behind(body: &SceneBody, at: Vec3, normal: Vec3) -> Option<f32> {
    let into = -normal.try_normalize()?;
    let from = at + into * EPS;
    body.indices
        .chunks_exact(3)
        .filter_map(|t| {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| &body.vertices[i as usize]);
            let (d, ..) = intersect(from, into, a.position(), b.position(), c.position())?;
            // Note: the running offset's preview can show the face itself moved inward ahead of the ray, it faces
            // back at the ray, so only a triangle the ray exits through counts.
            ((a.normal() + b.normal() + c.normal()).dot(into) > 0.0).then_some(d)
        })
        .min_by(f32::total_cmp)
        .map(|d| d + EPS)
}

/// Whether the face of `body` that a ray down `normal` onto `at` lands on first is flat and faces along `normal`.
pub fn flat_at(body: &SceneBody, at: Vec3, normal: Vec3, reach: f32) -> bool {
    let Some(n) = normal.try_normalize() else { return false };
    let from = at + n * reach;
    let hit = body
        .indices
        .chunks_exact(3)
        .filter_map(|t| {
            let a = &body.vertices[t[0] as usize];
            let (b, c) = (&body.vertices[t[1] as usize], &body.vertices[t[2] as usize]);
            intersect(from, -n, a.position(), b.position(), c.position()).map(|(d, ..)| (d, a.face))
        })
        .min_by(|x, y| x.0.total_cmp(&y.0));
    let Some((_, face)) = hit else { return false };
    body.vertices.iter().filter(|v| v.face == face).all(|v| v.normal().dot(n) >= 1.0 - FLAT)
}

thread_local! {
    /// The last measure, by the face's selector and the shown mesh it was read from, so a frame does not walk the
    /// mesh again.
    static LAST: RefCell<Option<(String, usize, Option<f32>)>> = const { RefCell::new(None) };
}

pub(super) fn forget() {
    LAST.set(None);
}

impl Viewport {
    /// The thickness behind the running Offset Face's one flat face, None for a round face, several faces, another
    /// tool or no hit.
    pub fn offset_thickness(&self) -> Option<f64> {
        let run = self.running()?;
        let f = tools::feature(self.doc()?, &run.feature)?;
        if f.get("type").and_then(Value::as_str) != Some("offsetFace") || run.missing(self.doc()?).is_some() {
            return None;
        }
        let faces = f.get("faces")?;
        let face = match faces.as_array() {
            Some(a) if a.len() == 1 => &a[0],
            Some(_) => return None,
            None => faces,
        };
        let id = face.get("body").and_then(Value::as_str)?;
        let body = self.scene.bodies.iter().find(|b| b.source.id == id)?;
        let mesh = std::sync::Arc::as_ptr(&body.source) as usize;
        let key = format!("{} {face}", run.feature);
        if let Some(hit) = LAST.with_borrow(|l| l.as_ref().filter(|l| l.0 == key && l.1 == mesh).map(|l| l.2)) {
            return hit.map(rounded);
        }
        let (at, normal) = self.push_frame(&run.feature)?;
        let distance = f.get("distance").and_then(Value::as_f64).unwrap_or(0.0) as f32;
        // Just past where the face stands with or without the preview, so a lip of the body above it is not read.
        let reach = distance.abs() + 10.0 * EPS;
        let measured = flat_at(body, at, normal, reach).then(|| thickness_behind(body, at, normal)).flatten();
        LAST.set(Some((key, mesh, measured)));
        measured.map(rounded)
    }
}

/// To a ten thousandth, so an f32 mesh's 4.9999 reads back as 5.
fn rounded(t: f32) -> f64 {
    (f64::from(t) * 1e4).round() / 1e4
}
