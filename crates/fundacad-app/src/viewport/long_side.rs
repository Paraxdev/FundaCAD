//! Which way the longest side of a body runs, whatever way the body is turned.

#[cfg(test)]
#[path = "long_side_tests.rs"]
mod tests;

use std::collections::HashMap;

use glam::{IVec3, Mat3, Vec2, Vec3};

use super::scene::Body;

const POINTS: usize = 50_000;
/// How many flat directions are tried, the largest first.
const FLATS: usize = 6;
/// Sides of a flat's outline tried, the longest first.
const SIDES: usize = 64;
/// The world's axes win while their box is no more than this much larger, so a straight part gets round numbers.
const WORLD_WINS: f32 = 1.02;
/// A second side longer than this share of the first leaves no longest one.
const ALIKE: f32 = 0.95;

/// The body's own frame: its longest side, its middle one and its thinnest as columns. None when two sides are about
/// as long.
pub fn frame(body: &Body) -> Option<Mat3> {
    let points = points(&body.positions);
    if points.len() < 2 {
        return None;
    }
    let flats = flats(body);
    let mut best = (Mat3::IDENTITY, size(&points, Mat3::IDENTITY));
    let world = room(best.1);
    let principal = spread(&points);
    let turned = flats.iter().flat_map(|n| boxes_on(&points, *n));
    for axes in std::iter::once(principal).chain(turned) {
        let s = size(&points, axes);
        if room(s) < room(best.1) {
            best = (axes, s);
        }
    }
    if world <= WORLD_WINS * room(best.1) {
        best = (Mat3::IDENTITY, size(&points, Mat3::IDENTITY));
    }
    sorted(best.0, best.1)
}

/// The three axes by size, each pointing the way its largest part is positive, the middle one as the other two leave
/// it.
fn sorted(axes: Mat3, size: Vec3) -> Option<Mat3> {
    let mut order = [0, 1, 2];
    order.sort_by(|a, b| size[*b].total_cmp(&size[*a]));
    if size[order[0]] <= 0.0 || size[order[1]] > ALIKE * size[order[0]] {
        return None;
    }
    let up = |v: Vec3| if v[v.abs().max_position()] < 0.0 { -v } else { v };
    let (long, thin) = (up(axes.col(order[0])), up(axes.col(order[2])));
    Some(Mat3::from_cols(long, thin.cross(long), thin))
}

fn points(positions: &[f32]) -> Vec<Vec3> {
    let step = (positions.len() / 3).div_ceil(POINTS).max(1);
    let all = positions.chunks_exact(3).step_by(step).map(Vec3::from_slice);
    all.filter(|p| p.is_finite()).collect()
}

fn size(points: &[Vec3], axes: Mat3) -> Vec3 {
    let back = axes.transpose();
    let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
    for p in points {
        let q = back * *p;
        (lo, hi) = (lo.min(q), hi.max(q));
    }
    hi - lo
}

/// What the box holds, a flat sheet counted as a thin one so its outline still tells the boxes apart.
fn room(size: Vec3) -> f32 {
    let size = size.max(Vec3::splat(1e-3 * size.max_element()));
    size.x * size.y * size.z
}

fn spread(points: &[Vec3]) -> Mat3 {
    let n = points.len() as f32;
    let middle = points.iter().map(|p| *p / n).sum::<Vec3>();
    let mut m = [[0.0f32; 3]; 3];
    for p in points {
        let d = *p - middle;
        for (r, row) in m.iter_mut().enumerate() {
            for (c, v) in row.iter_mut().enumerate() {
                *v += d[r] * d[c] / n;
            }
        }
    }
    Mat3::from_cols_array_2d(&super::area_lights::principal_axes(m).map(|a| a.to_array()))
}

/// The directions the largest flat areas face, one for both sides of a wall.
fn flats(body: &Body) -> Vec<Vec3> {
    let at = |i: &u32| body.positions.get(3 * *i as usize..3 * *i as usize + 3).map(Vec3::from_slice);
    let mut areas: HashMap<IVec3, Vec3> = HashMap::new();
    for t in body.indices.chunks_exact(3) {
        let [Some(a), Some(b), Some(c)] = [at(&t[0]), at(&t[1]), at(&t[2])] else { continue };
        let n = (b - a).cross(c - a);
        let Some(unit) = n.try_normalize() else { continue };
        let side = if unit[unit.abs().max_position()] < 0.0 { -1.0 } else { 1.0 };
        *areas.entry((unit * side * 100.0).round().as_ivec3()).or_default() += n * side;
    }
    let mut all: Vec<Vec3> = areas.into_values().collect();
    all.sort_by(|a, b| b.length_squared().total_cmp(&a.length_squared()));
    all.into_iter().take(FLATS).filter_map(Vec3::try_normalize).collect()
}

/// The boxes with one side on the flat that faces `n`, each against one side of the outline seen along `n`.
fn boxes_on(points: &[Vec3], n: Vec3) -> Vec<Mat3> {
    let (u, v) = n.any_orthonormal_pair();
    let outline = outline(points.iter().map(|p| Vec2::new(p.dot(u), p.dot(v))).collect());
    let next = outline.iter().cycle().skip(1);
    let mut sides: Vec<Vec2> = outline.iter().zip(next).map(|(a, b)| *b - *a).collect();
    sides.sort_by(|a, b| b.length_squared().total_cmp(&a.length_squared()));
    let sides = sides.into_iter().take(SIDES).filter_map(Vec2::try_normalize);
    sides.map(|d| u * d.x + v * d.y).map(|x| Mat3::from_cols(x, n.cross(x), n)).collect()
}

/// The corners of the smallest convex shape round `points`, in order.
fn outline(mut points: Vec<Vec2>) -> Vec<Vec2> {
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup();
    let half = |points: &mut dyn Iterator<Item = Vec2>| {
        let mut out: Vec<Vec2> = Vec::new();
        for p in points {
            while let [.., a, b] = out[..] {
                if (b - a).perp_dot(p - b) > 0.0 {
                    break;
                }
                out.pop();
            }
            out.push(p);
        }
        out.pop();
        out
    };
    let mut all = half(&mut points.iter().copied());
    all.extend(half(&mut points.iter().rev().copied()));
    all
}
