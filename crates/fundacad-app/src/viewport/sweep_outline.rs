//! sweepOutline.ts and toolOutline.ts regionRings: the outline of the volume an extrude or a Press/Pull sweeps, the
//! profile at each station and a side line at every corner.

#[cfg(test)]
#[path = "sweep_outline_tests.rs"]
mod tests;

use glam::{DVec2, DVec3, Vec3};
use serde_json::Value;

use crate::sketch::Plane;

pub const CORNER_DEG: f64 = 20.0;
const ANGLE_EPS: f64 = 1e-9;
const FLIP_EPS: f64 = 1e-9;
/// extrudeTool.ts TAPER_EPS, a smaller taper sweeps straight walls.
const TAPER_EPS: f64 = 0.05;
/// pushOutline.ts PARALLEL_COS, cos 1 degree.
const PARALLEL_COS: f32 = 0.999_847_7;
/// pushOutline.ts CHAIN_TOL: edge ends of one model meet exactly, this only absorbs float noise.
const CHAIN_TOL: f64 = 0.01;
/// pressPullTool.ts MIN_PUSH, a shorter push sits on the face.
const MIN_PUSH: f64 = 1e-3;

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

/// sweepOutline.ts chainLoops: model edges joined end to end into closed rings, either way round. An open chain gives
/// its edges back for another start.
pub fn chain_loops(edges: &[Vec<DVec3>], tol: f64) -> Vec<Ring> {
    let near = |a: DVec3, b: DVec3| a.distance(b) <= tol;
    let mut used: Vec<bool> = edges.iter().map(|e| e.len() < 2).collect();
    let mut rings = Vec::new();
    for s in 0..edges.len() {
        if used[s] {
            continue;
        }
        used[s] = true;
        let mut taken = vec![s];
        let mut chain: Vec<Vec<DVec3>> = vec![edges[s].clone()];
        let start = edges[s][0];
        let mut end = edges[s][edges[s].len() - 1];
        let mut closed_loop = near(end, start);
        while !closed_loop {
            let next = (0..edges.len()).filter(|&j| !used[j]).find_map(|j| {
                let e = &edges[j];
                if near(e[0], end) {
                    Some((j, false))
                } else {
                    near(e[e.len() - 1], end).then_some((j, true))
                }
            });
            let Some((j, flip)) = next else { break };
            used[j] = true;
            taken.push(j);
            let mut e = edges[j].clone();
            if flip {
                e.reverse();
            }
            end = e[e.len() - 1];
            chain.push(e);
            closed_loop = near(end, start);
        }
        if !closed_loop {
            for &t in &taken[1..] {
                used[t] = false;
            }
            continue;
        }
        let many = chain.len() > 1;
        let (mut points, mut joints) = (Vec::new(), Vec::new());
        for e in &chain {
            for (i, q) in e[..e.len() - 1].iter().enumerate() {
                points.push(*q);
                joints.push(i == 0 && many);
            }
        }
        rings.push(Ring { points, joints });
    }
    rings
}

/// pushOutline.ts planarPushFaces for one face: its closed edge rings when it is flat and faces `push` either way
/// within a degree, else None, as a curved or slanted face has no rigid outline. `normals` are the face's vertex
/// normals, `on` how far off the face an edge may lie.
pub fn flat_face_rings(
    tris: &[[Vec3; 3]],
    normals: &[Vec3],
    lines: &[Vec<Vec3>],
    push: Vec3,
    on: f32,
) -> Option<Vec<Ring>> {
    let own = normals.first()?.try_normalize()?;
    let flat = normals.iter().all(|n| n.normalize_or_zero().dot(own) >= PARALLEL_COS);
    if !flat || own.dot(push.try_normalize()?).abs() < PARALLEL_COS {
        return None;
    }
    let edges: Vec<Vec<DVec3>> = super::blend_faces::face_border(tris, lines, on)
        .into_iter()
        .map(|i| lines[i].iter().map(|p| p.as_dvec3()).collect())
        .collect();
    let rings = chain_loops(&edges, CHAIN_TOL);
    (!rings.is_empty()).then_some(rings)
}

/// pressPullTool.ts refreshOutline: a rigid push of flat faces sweeps their rings along the normal, nothing while the
/// push sits on the face, tapers, stops up to a target or runs along a hole's axis.
pub fn push_polylines(f: &Value, rings: &[Ring], normal: DVec3) -> Vec<Vec<DVec3>> {
    let num = |k: &str| f.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let d = num("distance");
    let up_to = ["upTo", "upToPlane", "upToPoint"].iter().any(|k| f.get(*k).is_some_and(|v| !v.is_null()));
    let along_axis = f.get("direction").and_then(Value::as_str) == Some("axis");
    if d.abs() < MIN_PUSH || num("taper").abs() >= TAPER_EPS || up_to || along_axis {
        return Vec::new();
    }
    let stations = [Station { along: 0.0, inset: 0.0 }, Station { along: d.abs(), inset: 0.0 }];
    sweep_polylines(rings, normal, normal * d.signum(), &stations)
}

/// extrudeTool.ts drawsAsCut and pressPullTool.ts refreshOutline: a chosen operation decides, else the sign does. An
/// Extrude's operation counts as chosen only once `pinned`, a Press/Pull's `mode` is chosen unless it is auto.
pub fn draws_as_cut(f: &Value, pinned: bool) -> bool {
    let s = |k: &str| f.get(k).and_then(Value::as_str);
    let under = f.get("distance").and_then(Value::as_f64).is_some_and(|d| d < 0.0);
    match s("type") {
        Some("press-pull") => match s("mode").unwrap_or("auto") {
            "auto" => under,
            m => m == "cut",
        },
        _ if pinned => s("operation") == Some("cut"),
        _ => under,
    }
}
