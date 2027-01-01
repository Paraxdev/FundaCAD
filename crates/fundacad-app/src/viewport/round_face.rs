//! A cylinder or sphere fitted to a face's mesh, and the radial drag that resizes it, from FundaCAD 1's
//! radialDrag.ts. The app gets no exact surfaces, but the mesh's vertices and normals lie on the true one.

#[cfg(test)]
#[path = "round_face_tests.rs"]
mod tests;

use glam::DVec3;

/// The gesture's floor as a share of the original radius, so a drag never closes a round to nothing.
pub const COLLAPSE_FRACTION: f64 = 0.1;
/// A tessellated full round has gaps of 360 / N with N >= 8, a half round slot end has 180.
pub const FULL_GAP_DEG: f64 = 60.0;
const MIN_VERTICES: usize = 6;
const SQUARE: f64 = 1e-3;
const OPPOSITE: f64 = 0.05;
/// How far inside a round its mesh may lie, as a share of the radius: a flat over 45 degrees.
const CHORD: f64 = 0.08;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Round {
    /// `axis` is a unit vector, `point` the axis point nearest the face's vertices' centroid.
    Cylinder {
        point: DVec3,
        axis: DVec3,
        radius: f64,
    },
    Sphere {
        centre: DVec3,
        radius: f64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// Radius always positive here, the side is in `solid_inside`.
    pub round: Round,
    /// Normals point away from the axis or centre: a shaft or a ball, not a bore.
    pub solid_inside: bool,
    pub full: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resize {
    pub radius: f64,
    pub diameter: f64,
    /// The press-pull's `distance`: growing a shaft is +, growing a hole is -.
    pub distance: f64,
}

/// Solves the small square system `a x = b` by elimination with partial pivots, None when it is near singular.
fn solve<const N: usize>(mut a: [[f64; N]; N], mut b: [f64; N]) -> Option<[f64; N]> {
    let scale = (0..N).map(|i| a[i][i].abs()).fold(0.0, f64::max).max(1e-300);
    for c in 0..N {
        let p = (c..N).max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))?;
        if a[p][c].abs() < scale * 1e-10 {
            return None;
        }
        a.swap(c, p);
        b.swap(c, p);
        for r in c + 1..N {
            let k = a[r][c] / a[c][c];
            for j in c..N {
                a[r][j] -= k * a[c][j];
            }
            b[r] -= k * b[c];
        }
    }
    let mut x = [0.0; N];
    for c in (0..N).rev() {
        let s: f64 = (c + 1..N).map(|j| a[c][j] * x[j]).sum();
        x[c] = (b[c] - s) / a[c][c];
    }
    Some(x)
}

/// Least squares for `p = c + r n` over every row, the unknowns being c's N - 1 parts and r.
fn centre_and_radius<const N: usize>(points: &[Vec<f64>], normals: &[Vec<f64>]) -> Option<([f64; N], f64)> {
    let (mut ata, mut atb) = ([[0.0; N]; N], [0.0; N]);
    for (p, n) in points.iter().zip(normals) {
        for k in 0..N - 1 {
            let mut row = [0.0; N];
            row[k] = 1.0;
            row[N - 1] = n[k];
            for i in 0..N {
                atb[i] += row[i] * p[k];
                for j in 0..N {
                    ata[i][j] += row[i] * row[j];
                }
            }
        }
    }
    let x = solve(ata, atb)?;
    let r = x[N - 1];
    let rms = (points
        .iter()
        .zip(normals)
        .map(|(p, n)| (0..N - 1).map(|k| (p[k] - x[k] - r * n[k]).powi(2)).sum::<f64>())
        .sum::<f64>()
        / points.len() as f64)
        .sqrt();
    (rms < 1e-3 * r.abs() + 1e-4 && r.abs() > 1e-9).then_some((x, r))
}

fn largest_gap_deg(mut angles: Vec<f64>) -> f64 {
    angles.sort_by(f64::total_cmp);
    let wrap = angles.first().zip(angles.last()).map_or(360.0, |(a, b)| a + 360.0 - b);
    angles.windows(2).map(|w| w[1] - w[0]).fold(wrap, f64::max)
}

/// Deterministic sign: the largest component positive.
fn canonical(axis: DVec3) -> DVec3 {
    let a = axis.abs();
    let big = if a.x >= a.y && a.x >= a.z {
        axis.x
    } else if a.y >= a.z {
        axis.y
    } else {
        axis.z
    };
    if big < 0.0 {
        -axis
    } else {
        axis
    }
}

fn fit_cylinder(points: &[DVec3], normals: &[DVec3]) -> Option<Fit> {
    let n0 = normals[0];
    let far = normals.iter().min_by(|a, b| a.dot(n0).abs().total_cmp(&b.dot(n0).abs()))?;
    let axis = canonical(n0.cross(*far).try_normalize()?);
    if normals.iter().any(|n| n.dot(axis).abs() > SQUARE) {
        return None;
    }
    let u = axis.any_orthonormal_vector();
    let v = axis.cross(u);
    let flat = |p: DVec3| vec![p.dot(u), p.dot(v)];
    let pts: Vec<Vec<f64>> = points.iter().map(|p| flat(*p)).collect();
    let ns: Vec<Vec<f64>> = normals.iter().map(|n| flat(*n)).collect();
    let (c, r) = centre_and_radius::<3>(&pts, &ns)?;
    let along = points.iter().map(|p| p.dot(axis)).sum::<f64>() / points.len() as f64;
    let point = u * c[0] + v * c[1] + axis * along;
    let angles = pts.iter().map(|p| (p[1] - c[1]).atan2(p[0] - c[0]).to_degrees()).collect();
    // Float noise must not tip a gap of exactly FULL_GAP_DEG into full.
    let full = largest_gap_deg(angles) < FULL_GAP_DEG - 1e-6;
    Some(Fit { round: Round::Cylinder { point, axis, radius: r.abs() }, solid_inside: r > 0.0, full })
}

fn fit_sphere(points: &[DVec3], normals: &[DVec3]) -> Option<Fit> {
    let pts: Vec<Vec<f64>> = points.iter().map(|p| p.to_array().to_vec()).collect();
    let ns: Vec<Vec<f64>> = normals.iter().map(|n| n.to_array().to_vec()).collect();
    let (c, r) = centre_and_radius::<4>(&pts, &ns)?;
    let full = normals.iter().enumerate().any(|(i, a)| normals[i + 1..].iter().any(|b| (*a + *b).length() < OPPOSITE));
    Some(Fit {
        round: Round::Sphere { centre: DVec3::new(c[0], c[1], c[2]), radius: r.abs() },
        solid_inside: r > 0.0,
        full,
    })
}

/// A cylinder or a sphere through the face's vertices, None for a plane, a cone, a torus or too few vertices.
pub fn fit(points: &[DVec3], normals: &[DVec3]) -> Option<Fit> {
    if points.len() < MIN_VERTICES || points.len() != normals.len() {
        return None;
    }
    let normals: Vec<DVec3> = normals.iter().map(|n| n.try_normalize()).collect::<Option<_>>()?;
    if normals.iter().all(|n| n.dot(normals[0]) > 1.0 - 1e-9) {
        return None;
    }
    fit_cylinder(points, &normals).or_else(|| fit_sphere(points, &normals))
}

/// The unit way out from the axis or centre at `p`, None on it.
pub fn radial_at(round: Round, p: DVec3) -> Option<DVec3> {
    match round {
        Round::Cylinder { point, axis, .. } => {
            let rel = p - point;
            (rel - axis * rel.dot(axis)).try_normalize()
        }
        Round::Sphere { centre, .. } => (p - centre).try_normalize(),
    }
}

/// The foot of `p` on the axis, or the centre.
pub fn hub(round: Round, p: DVec3) -> DVec3 {
    match round {
        Round::Cylinder { point, axis, .. } => point + axis * (p - point).dot(axis),
        Round::Sphere { centre, .. } => centre,
    }
}

pub fn base_radius(round: Round, point: DVec3) -> f64 {
    hub(round, point).distance(point)
}

/// The radius `fit` had before it grew by `delta`. `point` was picked on the mesh, whose flats lie inside the true
/// round, so it only bounds the answer: a fit further off belongs to another size of the face.
pub fn exact_base(fit: Fit, point: DVec3, delta: f64) -> Option<f64> {
    let (Round::Cylinder { radius, .. } | Round::Sphere { radius, .. }) = fit.round;
    let near = base_radius(fit.round, point);
    // The mesh holds single floats, five decimals are what a fit over them gives back.
    let base = ((radius - delta) * 1e5).round() / 1e5;
    ((base - near).abs() <= CHORD * near).then_some(base)
}

/// `delta` is signed mm along the outward radial, so pulling out is always bigger. The new radius stops at the
/// collapse floor.
pub fn radial_resize(r0: f64, delta: f64, solid_inside: bool) -> Resize {
    let delta = delta.max(r0 * COLLAPSE_FRACTION - r0);
    let radius = r0 + delta;
    Resize { radius, diameter: 2.0 * radius, distance: if solid_inside { delta } else { -delta } }
}

pub fn delta_for_diameter(r0: f64, diameter: f64) -> f64 {
    diameter / 2.0 - r0
}

/// The drag from `from` to `delta` as it is kept, by the diameter of a full round or the radius of a partial arc.
pub fn follow_size(r0: f64, from: f64, delta: f64, per_px: f64, fine: bool, full: bool) -> f64 {
    let follow = |k: f64| crate::edgedrag::follow::follow(k * (r0 + delta), k * (r0 + from), k * per_px, fine);
    if full {
        delta_for_diameter(r0, follow(2.0))
    } else {
        follow(1.0) - r0
    }
}
