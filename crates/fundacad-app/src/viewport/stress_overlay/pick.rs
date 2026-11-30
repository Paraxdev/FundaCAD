//! Rays against the stress surface as drawn, bent by its scale, and the readings at a point of it, from FundaCAD 1's
//! stressSurface.ts and stress.ts `probeValues`. A point is a triangle and barycentric weights, so it rides the bent
//! shape and reads the engine's own values.

use glam::Vec3;

use super::StressMesh;

/// A point on the surface: triangle `tri`, weights of its three corners summing to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfacePoint {
    pub tri: u32,
    pub weights: [f32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    /// MPa.
    pub von_mises: f64,
    /// mm, None when the reply had no displacement.
    pub deflection: Option<f64>,
}

fn corners(mesh: &StressMesh, tri: u32) -> Option<[usize; 3]> {
    let i = tri as usize * 3;
    let c = mesh.indices.get(i..i + 3)?;
    let c = [c[0] as usize, c[1] as usize, c[2] as usize];
    c.iter().all(|&v| v < mesh.positions.len()).then_some(c)
}

fn vertex(mesh: &StressMesh, v: usize, scale: f32) -> Vec3 {
    Vec3::from(mesh.positions[v]) + Vec3::from(mesh.displacement[v]) * scale
}

/// Where `p` is with the surface bent `scale` times its displacement.
pub fn point_at(mesh: &StressMesh, scale: f32, p: SurfacePoint) -> Option<Vec3> {
    let c = corners(mesh, p.tri)?;
    Some((0..3).map(|k| vertex(mesh, c[k], scale) * p.weights[k]).sum())
}

/// The nearest triangle the ray crosses, from either side, on the surface bent `scale` times.
pub fn pick_surface(mesh: &StressMesh, scale: f32, origin: Vec3, dir: Vec3) -> Option<(f32, SurfacePoint)> {
    pick_surface_kept(mesh, scale, origin, dir, |_| true)
}

/// As [`pick_surface`], over only the points `keep` passes, so a ray goes on through what a section cuts away.
pub fn pick_surface_kept(
    mesh: &StressMesh,
    scale: f32,
    origin: Vec3,
    dir: Vec3,
    keep: impl Fn(Vec3) -> bool,
) -> Option<(f32, SurfacePoint)> {
    let mut best: Option<(f32, SurfacePoint)> = None;
    for tri in 0..(mesh.indices.len() / 3) as u32 {
        let Some(c) = corners(mesh, tri) else { continue };
        let [a, b, d] = c.map(|v| vertex(mesh, v, scale));
        let Some((t, u, v)) = intersect(origin, dir, a, b, d) else { continue };
        if best.is_none_or(|(near, _)| t < near) && keep(origin + dir * t) {
            best = Some((t, SurfacePoint { tri, weights: [1. - u - v, u, v] }));
        }
    }
    best
}

/// Möller and Trumbore: ray distance and barycentrics.
fn intersect(o: Vec3, d: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<(f32, f32, f32)> {
    let (e1, e2) = (b - a, c - a);
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1. / det;
    let s = o - a;
    let u = s.dot(p) * inv;
    if !(0. ..=1.).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = d.dot(q) * inv;
    if v < 0. || u + v > 1. {
        return None;
    }
    let t = e2.dot(q) * inv;
    (t > 0.).then_some((t, u, v))
}

/// The engine triangle and weights a point of the drawn surface lies on, FundaCAD 1's `engineHit`.
pub fn engine_point(mesh: &StressMesh, p: SurfacePoint) -> Option<SurfacePoint> {
    let i = p.tri as usize;
    let (tri, l) = (*mesh.parent.get(i)?, mesh.local.get(i)?);
    let (mut u, mut v) = (0., 0.);
    for k in 0..3 {
        u += p.weights[k] * l[k * 2];
        v += p.weights[k] * l[k * 2 + 1];
    }
    Some(SurfacePoint { tri, weights: [1. - u - v, u, v] })
}

/// The engine's values at `p`, weighted between the corners of the engine triangle it lies in.
pub fn reading(mesh: &StressMesh, p: SurfacePoint) -> Option<Reading> {
    let e = &mesh.engine;
    let at = engine_point(mesh, p)?;
    let i = at.tri as usize * 3;
    let c = e.indices.get(i..i + 3)?;
    let w = at.weights.map(f64::from);
    let von_mises = (0..3).map(|k| w[k] * e.values.get(c[k] as usize).copied().unwrap_or(0.)).sum();
    let deflection = mesh.moves.then(|| {
        let d: [f64; 3] = std::array::from_fn(|j| {
            (0..3).map(|k| w[k] * e.displacement.get(c[k] as usize).map_or(0., |d| f64::from(d[j]))).sum::<f64>()
        });
        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
    });
    Some(Reading { von_mises, deflection })
}

/// The engine vertex nearest `at`, None when there is none. The drawn surface keeps the engine's vertices first, so
/// it is a drawn vertex too.
pub fn nearest_vertex(mesh: &StressMesh, at: [f64; 3]) -> Option<usize> {
    let at = Vec3::new(at[0] as f32, at[1] as f32, at[2] as f32);
    let p = &mesh.engine.positions;
    (0..p.len()).min_by(|&a, &b| {
        let d = |v: usize| Vec3::from(p[v]).distance_squared(at);
        d(a).total_cmp(&d(b))
    })
}

/// A triangle using `vertex`, with all its weight there.
pub fn corner(mesh: &StressMesh, vertex: usize) -> Option<SurfacePoint> {
    let i = mesh.indices.iter().position(|&v| v as usize == vertex)?;
    let mut weights = [0.; 3];
    weights[i % 3] = 1.;
    Some(SurfacePoint { tri: (i / 3) as u32, weights })
}

#[cfg(test)]
#[path = "pick_tests.rs"]
mod tests;
