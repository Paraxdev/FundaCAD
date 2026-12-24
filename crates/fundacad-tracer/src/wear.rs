//! A body's sharp edges and small rounds as graph.wgsl reads them, so wear starts at an exact distance in mm in both
//! renderers. A round is kept as its center line and radius: a point beside it is as far as the tangent line, a
//! point on it is at 0.

use std::collections::{HashMap, HashSet};

use glam::{IVec3, Vec3};

use crate::scene::Mesh;

#[cfg(test)]
#[path = "wear_tests.rs"]
mod tests;

#[path = "wear_cells.rs"]
pub mod cells;

/// graph.wgsl's Edge and Occlusion instructions, k.x the reach in mm; an Edge's k.z is 1 for inner corners.
pub const OP_EDGE: f32 = 40.0;
pub const OP_OCCLUSION: f32 = 41.0;

/// Two faces turning less than this are one smooth surface.
const CREASE_DEG: f32 = 25.0;
const TANGENT_DEG: f32 = 8.0;
const LEAF: usize = 3;

/// How far the program looks for outer and inner edges, 0 for not at all.
pub fn reach(program: &[[f32; 4]]) -> [f32; 2] {
    let count = program.first().map_or(0, |h| h[0].max(0.0) as usize);
    let mut out = [0.0f32; 2];
    for i in 0..count {
        let (Some(h), Some(k)) = (program.get(1 + 2 * i), program.get(2 + 2 * i)) else { break };
        let side = usize::from(h[0] == OP_OCCLUSION || k[2] > 0.5);
        if h[0] == OP_EDGE || h[0] == OP_OCCLUSION {
            out[side] = out[side].max(k[0]);
        }
    }
    out
}

/// A stretch of edge, or of a round's center line with the round's radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch {
    pub a: Vec3,
    pub b: Vec3,
    pub radius: f32,
}

struct Side {
    face: u32,
    /// The corner normals averaged along the mesh edge.
    normal: Vec3,
    inside: Vec3,
}

fn at(v: &[[f32; 3]], i: u32) -> Vec3 {
    v.get(i as usize).copied().map_or(Vec3::ZERO, Vec3::from)
}

/// The outer and the inner stretches of `m`.
pub fn stretches(m: &Mesh) -> [Vec<Stretch>; 2] {
    let Some(first) = m.positions.first() else { return Default::default() };
    let first = Vec3::from(*first);
    let (lo, hi) = m.positions.iter().map(|p| Vec3::from(*p)).fold((first, first), |(l, h), p| (l.min(p), h.max(p)));
    let size = (hi - lo).length();
    let cell = (size * 1e-5).max(1e-9);
    let key = |p: Vec3| ((p - lo) / cell).round().as_ivec3();
    let faces = m.face_ids();
    let mut sides: HashMap<[IVec3; 2], (Vec3, Vec3, Vec<Side>)> = HashMap::new();
    let mut tris: HashMap<u32, Vec<[(Vec3, Vec3); 3]>> = HashMap::new();
    for (t, tri) in m.indices.chunks_exact(3).enumerate() {
        let c = [0, 1, 2].map(|k| (at(&m.positions, tri[k]), at(&m.normals, tri[k])));
        let inside = (c[0].0 + c[1].0 + c[2].0) / 3.0;
        let face = faces.get(t).copied().unwrap_or(t as u32);
        tris.entry(face).or_default().push(c);
        for k in 0..3 {
            let (p, q) = (c[k], c[(k + 1) % 3]);
            let (a, b) = (key(p.0), key(q.0));
            if a == b {
                continue;
            }
            let id = if a.to_array() < b.to_array() { [a, b] } else { [b, a] };
            let side = Side { face, normal: (p.1 + q.1).normalize_or_zero(), inside };
            sides.entry(id).or_insert_with(|| (p.0, q.0, Vec::with_capacity(2))).2.push(side);
        }
    }
    let mut out: [Vec<Stretch>; 2] = Default::default();
    let mut tangent = HashSet::new();
    let (crease, flat) = (CREASE_DEG.to_radians().cos(), TANGENT_DEG.to_radians().cos());
    for (a, b, s) in sides.values() {
        let [s, o] = &s[..] else { continue };
        let turn = s.normal.dot(o.normal);
        if turn > flat && s.face != o.face {
            tangent.insert(s.face);
            tangent.insert(o.face);
        }
        if turn > crease {
            continue;
        }
        let outer = s.normal.dot(o.inside - *a) + o.normal.dot(s.inside - *a) < 0.0;
        out[usize::from(!outer)].push(Stretch { a: *a, b: *b, radius: 0.0 });
    }
    for f in &tangent {
        if let Some((outer, round)) = tris.get(f).and_then(|t| round(t, cell)) {
            out[usize::from(!outer)].extend(round);
        }
    }
    let order = |s: &Stretch| [s.a, s.b].map(|v| v.to_array().map(f32::to_bits));
    out.iter_mut().for_each(|l| l.sort_by_key(order));
    out
}

/// The center line of a face that keeps one radius across it, as a rolling ball leaves it, and whether it is an
/// outer round; None for any other face.
fn round(tris: &[[(Vec3, Vec3); 3]], cell: f32) -> Option<(bool, Vec<Stretch>)> {
    let pairs = || tris.iter().flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]);
    // The tightest turn is the one across the round; along a rim's round the turn follows the rim.
    let r = pairs()
        .filter_map(|((p, n), (q, m))| {
            let (dp, dn) = (q - p, m - n);
            let r = dp.dot(dn) / dn.length_squared();
            (dn.length() > 0.02 && (dp - dn * r).length() < 0.03 * dp.length()).then_some(r)
        })
        .min_by(|a, b| a.abs().total_cmp(&b.abs()))?;
    let size = r.abs();
    if size <= cell {
        return None;
    }
    let center = |(p, n): (Vec3, Vec3)| p - n * r;
    let tol = 0.05 * size + cell;
    for t in tris {
        let [a, b, c] = t.map(center);
        let long = a.distance(b).max(b.distance(c)).max(c.distance(a));
        if long > tol && (b - a).cross(c - a).length() / long > tol {
            return None;
        }
    }
    let first = center(tris[0][0]);
    let all = || tris.iter().flatten().map(|c| center(*c));
    let far = |from: Vec3| all().max_by(|a, b| from.distance_squared(*a).total_cmp(&from.distance_squared(*b)));
    let a = far(first)?;
    let b = far(a)?;
    let along = (b - a).normalize_or_zero();
    if all().all(|c| (c - a).reject_from(if along == Vec3::ZERO { Vec3::X } else { along }).length() <= tol) {
        return Some((r > 0.0, vec![Stretch { a, b, radius: size }]));
    }
    let key = |p: Vec3| (p / (0.02 * size)).round().as_ivec3().to_array();
    let mut seen = HashSet::new();
    let line = pairs()
        .map(|(p, q)| (center(p), center(q)))
        .filter(|(a, b)| a.distance(*b) > tol)
        .filter(|(a, b)| {
            let (i, j) = (key(*a), key(*b));
            seen.insert(if i < j { [i, j] } else { [j, i] })
        })
        .map(|(a, b)| Stretch { a, b, radius: size })
        .collect();
    Some((r > 0.0, line))
}

/// The two trees graph.wgsl's graph_wear walks, places counted from the first row: a header with where the outer and
/// the inner one start and end, two rows [`cells::add`] fills, then pairs of rows, a box with the row past it in the first w and its largest radius
/// in the second, or a stretch with 0 and its radius.
pub fn field(m: &Mesh) -> Vec<[f32; 4]> {
    let mut rows = vec![[0.0; 4]; 3];
    for (k, mut list) in stretches(m).into_iter().enumerate() {
        rows[0][2 * k] = rows.len() as f32;
        tree(&mut rows, &mut list);
        rows[0][2 * k + 1] = rows.len() as f32;
    }
    rows
}

fn row(v: Vec3, w: f32) -> [f32; 4] {
    [v.x, v.y, v.z, w]
}

/// Sorts `list` so that cutting it at the place returned leaves the two smallest boxes for what they hold.
fn split(list: &mut [Stretch]) -> usize {
    let sort = |list: &mut [Stretch], axis: usize| {
        list.sort_by(|s, o| (s.a[axis] + s.b[axis]).total_cmp(&(o.a[axis] + o.b[axis])));
    };
    // The length of the box around the first i + 1, times how many they are.
    let sizes = |list: &mut dyn Iterator<Item = &Stretch>| -> Vec<f32> {
        list.scan((Vec3::MAX, Vec3::MIN, 0.0), |(lo, hi, n), s| {
            (*lo, *hi, *n) = (lo.min(s.a).min(s.b), hi.max(s.a).max(s.b), *n + 1.0);
            Some((*hi - *lo).element_sum() * *n)
        })
        .collect()
    };
    let mut best = (f32::INFINITY, 0, list.len() / 2);
    for axis in 0..3 {
        sort(list, axis);
        let (left, right) = (sizes(&mut list.iter()), sizes(&mut list.iter().rev()));
        // Neither side under an eighth keeps the tree from growing deep.
        let n = list.len();
        for cut in (n / 8).max(1)..=n - (n / 8).max(1) {
            let cost = left[cut - 1] + right[n - cut - 1];
            if cost < best.0 {
                best = (cost, axis, cut);
            }
        }
    }
    sort(list, best.1);
    best.2
}

fn tree(rows: &mut Vec<[f32; 4]>, list: &mut [Stretch]) {
    let Some(s) = list.first() else { return };
    let (lo, hi, r) = list
        .iter()
        .fold((s.a, s.a, 0.0f32), |(lo, hi, r), s| (lo.min(s.a).min(s.b), hi.max(s.a).max(s.b), r.max(s.radius)));
    let head = rows.len();
    rows.extend([row(lo, 0.0), row(hi, r)]);
    if list.len() <= LEAF {
        rows.extend(list.iter().flat_map(|s| [row(s.a, 0.0), row(s.b, s.radius)]));
    } else {
        let mid = split(list);
        let (left, right) = list.split_at_mut(mid);
        tree(rows, left);
        tree(rows, right);
    }
    rows[head][3] = rows.len() as f32;
}
