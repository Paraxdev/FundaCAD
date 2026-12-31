use glam::Vec3;

use super::scene::Scene;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub body: usize,
    pub face: u32,
    pub point: Vec3,
    /// The surface normal at the hit, as the mesh gives it (outward for engine bodies).
    pub normal: Vec3,
}

/// The nearest triangle the ray crosses, from either side.
pub fn pick(scene: &Scene, origin: Vec3, dir: Vec3) -> Option<Hit> {
    pick_kept(scene, origin, dir, |_| true)
}

/// The nearest hit at a point `keep` allows, so a click goes through what a Section cuts away.
pub fn pick_kept(scene: &Scene, origin: Vec3, dir: Vec3, keep: impl Fn(Vec3) -> bool) -> Option<Hit> {
    pick_where(scene, origin, dir, |_| true, keep)
}

/// `pick_kept` with body `i` standing `at[i]` from its place, which the hit's point and `keep` include.
pub fn pick_apart(scene: &Scene, origin: Vec3, dir: Vec3, at: &[Vec3], keep: impl Fn(Vec3) -> bool) -> Option<Hit> {
    nearest(scene, origin, dir, |_| true, |i| at.get(i).copied().unwrap_or_default(), keep)
}

/// `pick_kept` over the bodies `allow` takes.
pub fn pick_where(
    scene: &Scene,
    origin: Vec3,
    dir: Vec3,
    allow: impl Fn(usize) -> bool,
    keep: impl Fn(Vec3) -> bool,
) -> Option<Hit> {
    nearest(scene, origin, dir, allow, |_| Vec3::ZERO, keep)
}

fn nearest(
    scene: &Scene,
    origin: Vec3,
    dir: Vec3,
    allow: impl Fn(usize) -> bool,
    at: impl Fn(usize) -> Vec3,
    keep: impl Fn(Vec3) -> bool,
) -> Option<Hit> {
    let inv = dir.recip();
    let mut best: Option<(f32, Hit)> = None;
    for (bi, body) in scene.bodies.iter().enumerate().filter(|(i, _)| allow(*i)) {
        let limit = best.as_ref().map_or(f32::INFINITY, |(d, _)| *d);
        let Some((lo, hi)) = body.reach else { continue };
        let at = at(bi);
        let from = origin - at;
        let keep = |p: Vec3| keep(p + at);
        if super::bvh::slab(from, dir, inv, lo, hi).is_none_or(|entry| entry > limit) {
            continue;
        }
        let (vs, is) = (&body.vertices, &body.indices);
        let found = match body.ready_tree() {
            Some(tree) => tree.nearest(vs, is, from, dir, limit, &keep),
            None => super::bvh::nearest_brute(vs, is, from, dir, limit, &keep),
        };
        let Some(h) = found else { continue };
        let i = h.tri as usize * 3;
        let [a, b, c] = [i, i + 1, i + 2].map(|k| &body.vertices[body.indices[k] as usize]);
        let normal = (a.normal() * (1.0 - h.u - h.v) + b.normal() * h.u + c.normal() * h.v).normalize_or_zero();
        best = Some((h.t, Hit { body: bi, face: a.face, point: origin + dir * h.t, normal }));
    }
    best.map(|(_, hit)| hit)
}

/// The loop the tree replaced, kept as the reference the tree is checked against.
#[cfg(test)]
pub fn pick_where_brute(
    scene: &Scene,
    origin: Vec3,
    dir: Vec3,
    allow: impl Fn(usize) -> bool,
    keep: impl Fn(Vec3) -> bool,
) -> Option<Hit> {
    let mut best: Option<(f32, Hit)> = None;
    for (bi, body) in scene.bodies.iter().enumerate().filter(|(i, _)| allow(*i)) {
        for tri in body.indices.chunks_exact(3) {
            let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| &body.vertices[i as usize]);
            let Some((t, u, v)) = intersect(origin, dir, a.position(), b.position(), c.position()) else {
                continue;
            };
            if best.as_ref().is_some_and(|(d, _)| *d <= t) || !keep(origin + dir * t) {
                continue;
            }
            let normal = (a.normal() * (1.0 - u - v) + b.normal() * u + c.normal() * v).normalize_or_zero();
            best = Some((t, Hit { body: bi, face: a.face, point: origin + dir * t, normal }));
        }
    }
    best.map(|(_, hit)| hit)
}

/// Möller and Trumbore: ray distance and barycentrics. The guard is relative to the edges, since a sliver at a
/// sphere pole has a det of f32 noise around 1e-7 of them and gave a hit far off the mesh.
pub(super) fn intersect(o: Vec3, d: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<(f32, f32, f32)> {
    let (e1, e2) = (b - a, c - a);
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() <= (e1.length() * e2.length() * d.length() * 1e-6).max(1e-12) {
        return None;
    }
    let inv = 1.0 / det;
    let s = o - a;
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = d.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv;
    (t > 0.0).then_some((t, u, v))
}

#[cfg(test)]
#[path = "pick_tests.rs"]
mod tests;
