//! What the canvas keys need of a face: the faces round it, and the camera that shows it.

use std::collections::{BTreeMap, HashSet};

use glam::{Vec2, Vec3};
use gpui::Context;

use super::camera::{Camera, PITCH_LIMIT};
use super::scene::SceneBody;
use super::{edges, popup_spot, select_other, Viewport};

#[cfg(test)]
#[path = "face_walk_tests.rs"]
mod tests;

/// The triangles of a face tried for being in sight, the largest first.
const SPOTS: usize = 16;
/// How far inside the view a point has to lie to count as in sight, in logical pixels.
const INSET: f32 = 8.0;
/// The least cosine between a face and the line of sight the camera settles for.
const SQUARE: f32 = 0.3;

/// The faces of `body` that share a side with `face`, clockwise as seen from outside it.
fn around(body: &SceneBody, face: u32) -> Vec<u32> {
    let own: HashSet<_> =
        select_other::sides(body, &[face]).into_iter().map(|[a, b]| select_other::side(a, b)).collect();
    let mut met: BTreeMap<u32, (Vec3, f32)> = BTreeMap::new();
    for tri in body.indices.chunks_exact(3) {
        let other = body.vertices[tri[0] as usize].face;
        if other == face {
            continue;
        }
        let p = [0, 1, 2].map(|i| body.vertices[tri[i] as usize].position());
        for i in 0..3 {
            let (a, b) = (p[i], p[(i + 1) % 3]);
            if own.contains(&select_other::side(a, b)) {
                let len = a.distance(b);
                let sum = met.entry(other).or_default();
                *sum = (sum.0 + (a + b) * 0.5 * len, sum.1 + len);
            }
        }
    }
    let Some((_, normal)) = popup_spot::face_centre(body, face) else { return Vec::new() };
    let (total, len) = met.values().fold((Vec3::ZERO, 0.0), |s, m| (s.0 + m.0, s.1 + m.1));
    let middle = total / len.max(f32::MIN_POSITIVE);
    let (right, up) = normal.normalize_or(Vec3::Z).any_orthonormal_pair();
    let angle = |(sum, len): (Vec3, f32)| {
        let d = sum / len.max(f32::MIN_POSITIVE) - middle;
        -d.dot(up).atan2(d.dot(right))
    };
    let mut out: Vec<(f32, u32)> = met.into_iter().map(|(f, m)| (angle(m), f)).collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|(_, f)| f).collect()
}

/// The middles of the largest triangles of `face`, each with its normal.
fn spots(body: &SceneBody, face: u32) -> Vec<(Vec3, Vec3)> {
    let own = body.indices.chunks_exact(3).filter(|t| body.vertices[t[0] as usize].face == face);
    let mut all: Vec<(f32, Vec3, Vec3)> = own
        .map(|t| {
            let [p, q, r] = [0, 1, 2].map(|k| body.vertices[t[k] as usize].position());
            ((q - p).cross(r - p).length(), (p + q + r) / 3.0, body.vertices[t[0] as usize].normal())
        })
        .collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    all.into_iter().take(SPOTS).map(|(_, p, n)| (p, n)).collect()
}

impl Viewport {
    /// The faces that share a side with `face`, in order round it.
    pub fn face_neighbors(&self, body: &str, face: u32) -> Vec<u32> {
        self.scene.body_index(body).map(|i| around(&self.scene.bodies[i], face)).unwrap_or_default()
    }

    /// Whether some of `face` is in view with nothing in front of it, or will be once the camera lands.
    pub fn face_in_sight(&self, body: &str, face: u32) -> bool {
        let Some(bi) = self.scene.body_index(body) else { return false };
        let cam = self.heading_camera();
        let apart = self.apart_of(bi);
        spots(&self.scene.bodies[bi], face).iter().any(|(p, _)| self.shows(&cam, *p + apart))
    }

    /// Moves the camera to `face` when none of it is in sight, keeping its size, and turns only when something would
    /// still be in front of it.
    pub fn bring_into_view(&mut self, body: &str, face: u32, cx: &mut Context<Self>) {
        let Some(bi) = self.scene.body_index(body) else { return };
        let spots = spots(&self.scene.bodies[bi], face);
        let Some(&(at, normal)) = spots.first() else { return };
        let at = at + self.apart_of(bi);
        let now = self.heading_camera();
        if self.win.motion.locked() || self.face_in_sight(body, face) {
            return;
        }
        let normal = normal.normalize_or(Vec3::Z);
        let from = (now.eye() - now.target).normalize_or(Vec3::Z);
        let toward = |dir: Vec3| {
            let d = dir.normalize_or(normal);
            let flat = Vec2::new(d.x, d.y).length() < 1e-3;
            let yaw = if flat { now.yaw } else { d.y.atan2(d.x) };
            let pitch = d.z.clamp(-1.0, 1.0).asin().clamp(-PITCH_LIMIT, PITCH_LIMIT);
            Camera { target: at, yaw, pitch, ..now.clone() }
        };
        let moved = Camera { target: at, ..now.clone() };
        let dirs = [normal + from * 0.7, normal * 1.5 + Vec3::Z, normal * 1.5 - Vec3::Z, normal];
        let turned = dirs.into_iter().map(toward);
        let square = |c: &Camera| (c.eye() - at).normalize_or_zero().dot(normal) >= SQUARE;
        let to = std::iter::once(moved).chain(turned).find(|c| square(c) && self.shows(c, at));
        self.fly_to(to.unwrap_or_else(|| toward(normal)), cx);
    }

    /// Whether `p` would lie in the view of `cam` with nothing in front of it. See through hides nothing.
    fn shows(&self, cam: &Camera, p: Vec3) -> bool {
        let s = self.win.bounds.size;
        let size = Vec2::new(s.width.as_f32(), s.height.as_f32());
        let Some(at) = cam.pixel(p, size) else { return false };
        if self.clipped(p) || at.min_element() < INSET || (size - at).min_element() < INSET {
            return false;
        }
        if self.win.display.xray {
            return true;
        }
        let ndc = Vec2::new(at.x / size.x * 2.0 - 1.0, 1.0 - at.y / size.y * 2.0);
        let (origin, dir) = cam.ray(ndc, size.x / size.y);
        let surface = self.pick_ray(origin, dir).map(|h| (h.point - origin).dot(dir));
        !edges::occluded((p - origin).dot(dir), surface, self.radius * 2.0)
    }
}
