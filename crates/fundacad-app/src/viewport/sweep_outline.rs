//! sweepOutline.ts and toolOutline.ts regionRings: the outline of the volume an extrude or a Press/Pull sweeps, the
//! profile at each station and a side line at every corner.

#[cfg(test)]
#[path = "sweep_outline_tests.rs"]
mod tests;

use glam::{DVec2, DVec3};

use crate::sketch::Plane;

pub const CORNER_DEG: f64 = 20.0;
const ANGLE_EPS: f64 = 1e-9;
const FLIP_EPS: f64 = 1e-9;
/// extrudeTool.ts TAPER_EPS, a smaller taper sweeps straight walls.
const TAPER_EPS: f64 = 0.05;

/// A closed loop, first point not repeated. `joints[i]` marks a vertex shared by two model edges, empty when every
/// vertex may be a corner.
#[derive(Clone, Debug, PartialEq)]
pub struct Ring {
    pub points: Vec<DVec3>,
    pub joints: Vec<bool>,
}

/// `along` is mm on the axis, `inset` mm toward the material (negative leans out).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Station {
    pub along: f64,
    pub inset: f64,
}

fn area_about(points: &[DVec3], normal: DVec3) -> f64 {
    let o = points[0];
    let sum: DVec3 = points.windows(2).skip(1).map(|w| (w[0] - o).cross(w[1] - o)).sum();
    sum.dot(normal) / 2.0
}

pub fn corner_flags(ring: &Ring, corner_deg: f64) -> Vec<bool> {
    let p = &ring.points;
    let n = p.len();
    (0..n)
        .map(|i| {
            // A ring read off model edges turns only where two edges meet, its other points sample one curve.
            if ring.joints.get(i) == Some(&false) {
                return false;
            }
            let a = p[i] - p[(i + n - 1) % n];
            let b = p[(i + 1) % n] - p[i];
            if a.length() == 0.0 || b.length() == 0.0 {
                return false;
            }
            a.cross(b).length().atan2(a.dot(b)).to_degrees() > corner_deg + ANGLE_EPS
        })
        .collect()
}

/// Every vertex moved along the miter of its two edges toward the material. None when an edge flips, collapses or
/// has no length, so the caller keeps the base ring.
pub fn inset_ring(points: &[DVec3], normal: DVec3, inset: f64, hole: bool) -> Option<Vec<DVec3>> {
    let n = points.len();
    if n < 3 {
        return None;
    }
    let sign = if (area_about(points, normal) > 0.0) != hole { 1.0 } else { -1.0 };
    let dirs: Vec<DVec3> = (0..n).map(|i| (points[(i + 1) % n] - points[i]).normalize_or_zero()).collect();
    let lefts: Vec<DVec3> = dirs.iter().map(|d| normal.cross(*d)).collect();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let (l1, l2) = (lefts[(i + n - 1) % n], lefts[i]);
        let k = 1.0 + l1.dot(l2);
        if k < 1e-6 {
            return None;
        }
        out.push(points[i] + (l1 + l2) * (sign * inset / k));
    }
    let flips = (0..n).any(|i| dirs[i].length() == 0.0 || (out[(i + 1) % n] - out[i]).dot(dirs[i]) <= FLIP_EPS);
    (!flips).then_some(out)
}

fn closed(mut points: Vec<DVec3>) -> Vec<DVec3> {
    points.push(points[0]);
    points
}

/// Rings lie on the base plane, outer loops counter clockwise about `normal` and holes clockwise. Stations ascend.
pub fn sweep_polylines(rings: &[Ring], normal: DVec3, axis: DVec3, stations: &[Station]) -> Vec<Vec<DVec3>> {
    let mut out = Vec::new();
    if stations.is_empty() {
        return out;
    }
    for ring in rings.iter().filter(|r| r.points.len() >= 3) {
        let hole = area_about(&ring.points, normal) < 0.0;
        let at: Vec<Vec<DVec3>> = stations
            .iter()
            .map(|st| {
                let pts = (st.inset != 0.0)
                    .then(|| inset_ring(&ring.points, normal, st.inset, hole))
                    .flatten()
                    .unwrap_or_else(|| ring.points.clone());
                pts.into_iter().map(|q| q + axis * st.along).collect()
            })
            .collect();
        out.push(closed(at[0].clone()));
        if at.len() < 2 {
            continue;
        }
        out.push(closed(at[at.len() - 1].clone()));
        for (v, corner) in corner_flags(ring, CORNER_DEG).into_iter().enumerate() {
            if corner {
                out.push(at.iter().map(|pts| pts[v]).collect());
            }
        }
    }
    out
}

/// A sketch area's loops in world space, the outline counter clockwise about the plane normal and holes clockwise.
pub fn area_rings(plane: &Plane, outline: &[DVec2], holes: &[Vec<DVec2>]) -> Vec<Ring> {
    let ring = |loop_: &[DVec2], hole: bool| {
        let mut points: Vec<DVec3> = loop_.iter().map(|p| plane.to_3d(*p)).collect();
        if points.len() >= 3 && (area_about(&points, plane.n) < 0.0) != hole {
            points.reverse();
        }
        Ring { points, joints: Vec::new() }
    };
    std::iter::once(ring(outline, false)).chain(holes.iter().map(|h| ring(h, true))).collect()
}

/// extrudeTool.ts updateOutline's stations: the far face insets by the taper, a symmetric extrude reaches both ways.
pub fn extrude_stations(depth: f64, taper_deg: f64, symmetric: bool) -> Vec<Station> {
    if depth <= 1e-6 {
        return Vec::new();
    }
    let inset = if taper_deg.abs() >= TAPER_EPS { depth * taper_deg.to_radians().tan() } else { 0.0 };
    let base = Station { along: 0.0, inset: 0.0 };
    let far = Station { along: depth, inset };
    if symmetric {
        vec![Station { along: -depth, inset }, base, far]
    } else {
        vec![base, far]
    }
}
