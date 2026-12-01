//! FundaCAD 1's pinned support axes from panels.ts `glyphModel` and stress.ts `pinAxisSegment`: a line along the axis
//! of each cylindrical face a Pinned support holds, a little past both ends, fitted as planeMath.ts
//! `cylinderFromFace` fits it.

use fundacad_client::Body;
use glam::DVec3;

use super::arrows::{face_shapes, faces_named, triangles_of};
use super::model::{Setup, SupportKind};
use crate::viewport::stress_overlay::pins::PinAxis;

/// A fraction of the radius: a cone, sphere, torus or spline misses it and gets no axis.
const FIT_TOLERANCE: f64 = 0.02;
const AXIS_SAMPLES: usize = 24;
/// sin(1°): normals closer than this are one direction with noise on it, a flat face.
const MIN_SPREAD: f64 = 0.017;

fn unit(v: DVec3) -> Option<DVec3> {
    let n = v.length();
    (n > 1e-12 && n.is_finite()).then(|| v / n)
}

/// `k` spread over the whole list, as a cylinder's first triangles are neighbours whose normals barely differ.
fn sample(items: &[DVec3], k: usize) -> Vec<DVec3> {
    if items.len() <= k {
        return items.to_vec();
    }
    let stride = items.len() as f64 / k as f64;
    (0..k).filter_map(|i| items.get((i as f64 * stride).floor() as usize).copied()).collect()
}

/// planeMath.ts `axisFromNormals`: the widest pair seeds the axis and every other pair is flipped onto its side before
/// adding in, or a sweep over 180° cancels out.
pub fn axis_from_normals(normals: &[DVec3]) -> Option<DVec3> {
    let ns: Vec<DVec3> = sample(normals, AXIS_SAMPLES).into_iter().filter_map(unit).collect();
    let pairs = || (0..ns.len()).flat_map(|i| (i + 1..ns.len()).map(move |j| (i, j)));
    let (mut seed, mut best) = (DVec3::ZERO, 0.);
    for (i, j) in pairs() {
        let c = ns[i].cross(ns[j]);
        if c.length() > best {
            (seed, best) = (c, c.length());
        }
    }
    let axis = if best > MIN_SPREAD { unit(seed)? } else { return None };
    let mut acc = DVec3::ZERO;
    for (i, j) in pairs() {
        let c = ns[i].cross(ns[j]);
        if c.length() >= MIN_SPREAD {
            acc += if c.dot(axis) < 0. { -c } else { c };
        }
    }
    unit(acc).or(Some(axis))
}

/// planeMath.ts `planeXDir`: world +Z laid into the plane, +X when the plane is nearly level.
fn plane_x_dir(normal: DVec3) -> Option<DVec3> {
    let n = unit(normal)?;
    let r = if n.z.abs() < 0.9 { DVec3::Z } else { DVec3::X };
    unit(r - n * r.dot(n))
}

/// Kåsa's least squares circle, `(cx, cy, r, rms)`.
pub fn fit_circle(pts: &[(f64, f64)]) -> Option<(f64, f64, f64, f64)> {
    if pts.len() < 3 {
        return None;
    }
    let n = pts.len() as f64;
    let (mut sx, mut sy, mut sxx, mut syy, mut sxy, mut sz, mut sxz, mut syz) = (0., 0., 0., 0., 0., 0., 0., 0.);
    for &(x, y) in pts {
        let z = x * x + y * y;
        (sx, sy, sz) = (sx + x, sy + y, sz + z);
        (sxx, syy, sxy) = (sxx + x * x, syy + y * y, sxy + x * y);
        (sxz, syz) = (sxz + x * z, syz + y * z);
    }
    let a11 = 2. * (sxx - sx * sx / n);
    let a12 = 2. * (sxy - sx * sy / n);
    let a22 = 2. * (syy - sy * sy / n);
    let b1 = sxz - sx * sz / n;
    let b2 = syz - sy * sz / n;
    let det = a11 * a22 - a12 * a12;
    if !det.is_finite() || det.abs() < 1e-12 {
        return None;
    }
    let cx = (b1 * a22 - b2 * a12) / det;
    let cy = (a11 * b2 - a12 * b1) / det;
    let r = pts.iter().map(|&(x, y)| (x - cx).hypot(y - cy)).sum::<f64>() / n;
    if !(r > 1e-9) {
        return None;
    }
    let acc: f64 = pts.iter().map(|&(x, y)| ((x - cx).hypot(y - cy) - r).powi(2)).sum();
    Some((cx, cy, r, (acc / n).sqrt()))
}

/// planeMath.ts `cylinderFromFace` from the face's triangle corners and one normal a triangle: `(axis, point, radius)`.
pub fn cylinder_from_face(points: &[DVec3], normals: &[DVec3]) -> Option<(DVec3, DVec3, f64)> {
    let axis = axis_from_normals(normals)?;
    let p0 = *points.first()?;
    if points.len() < 3 {
        return None;
    }
    let u = plane_x_dir(axis)?;
    let v = axis.cross(u);
    let flat: Vec<(f64, f64)> = points.iter().map(|p| ((*p - p0).dot(u), (*p - p0).dot(v))).collect();
    let (cx, cy, r, rms) = fit_circle(&flat)?;
    if rms > FIT_TOLERANCE * r {
        return None;
    }
    Some((axis, p0 + u * cx + v * cy, r))
}

/// stress.ts `pinAxisSegment`: the axis through the face and past both its ends by a quarter of its length or the
/// radius, whichever is more. None when the face is not a cylinder.
pub fn pin_axis_segment(points: &[DVec3], normals: &[DVec3]) -> Option<(DVec3, DVec3)> {
    let (axis, point, radius) = cylinder_from_face(points, normals)?;
    let (lo, hi) = points
        .iter()
        .map(|p| (*p - point).dot(axis))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), t| (lo.min(t), hi.max(t)));
    if !(hi >= lo) {
        return None;
    }
    let margin = (0.25 * (hi - lo)).max(radius);
    Some((point + axis * (lo - margin), point + axis * (hi + margin)))
}

/// One axis a face for every Pinned support on `body`, as two holes pinned by one support turn about two axes.
pub fn pin_axes(s: &Setup, body: Option<&Body>) -> Vec<PinAxis> {
    let Some(b) = body else { return Vec::new() };
    let shapes = face_shapes(b);
    let mut out = Vec::new();
    for x in s.supports.iter().filter(|x| x.kind == SupportKind::Pinned) {
        for f in faces_named(b, &shapes, &x.faces.selectors) {
            let tris = triangles_of(b, &[f]);
            let points: Vec<DVec3> = tris.iter().flatten().copied().collect();
            let normals: Vec<DVec3> = tris.iter().map(|[p, q, r]| (*q - *p).cross(*r - *p)).collect();
            if let Some((from, to)) = pin_axis_segment(&points, &normals) {
                out.push(PinAxis { from: from.to_array(), to: to.to_array(), color: SupportKind::Pinned.color() });
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "pins_tests.rs"]
mod tests;
