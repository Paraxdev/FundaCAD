//! A body's edges as the engine sends them, polylines in one flat array, and finding the one under the cursor.

#[cfg(test)]
#[path = "edge_pick_tests.rs"]
mod tests;

use fundacad_client::Body;
use glam::{Vec2, Vec3};

/// Each edge's points, in the order the engine listed them.
pub fn polylines(body: &Body) -> Vec<Vec<Vec3>> {
    let pts = &body.edges.points;
    let mut out = Vec::with_capacity(body.edges.counts.len());
    let mut at = 0usize;
    for &n in &body.edges.counts {
        let end = at + n as usize;
        if end * 3 > pts.len() {
            break;
        }
        out.push((at..end).map(|i| Vec3::new(pts[i * 3], pts[i * 3 + 1], pts[i * 3 + 2])).collect());
        at = end;
    }
    out
}

/// The point halfway along the polyline by length, the first point of one with no length.
/// The unit direction from the first point to the last when every point lies on that line, FundaCAD 1's
/// axisFromEdge: a straight edge tessellates to its ends, while a 90 degree arc bulges by 0.29 of its chord.
pub fn straight(line: &[Vec3]) -> Option<Vec3> {
    let (a, b) = (*line.first()?, *line.last()?);
    let chord = a.distance(b);
    let dir = (b - a).try_normalize()?;
    let tol = chord * 1e-4;
    line.iter().all(|p| (*p - a).reject_from_normalized(dir).length() <= tol).then_some(dir)
}

pub fn midpoint(line: &[Vec3]) -> Option<Vec3> {
    let first = *line.first()?;
    let total: f32 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut left = total / 2.0;
    for w in line.windows(2) {
        let d = w[0].distance(w[1]);
        if d >= left && d > 0.0 {
            return Some(w[0].lerp(w[1], left / d));
        }
        left -= d;
    }
    Some(first)
}

fn to_segment(p: Vec2, a: Vec2, b: Vec2) -> (f32, f32) {
    let ab = b - a;
    let t = if ab.length_squared() > 0.0 { ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
    (p.distance(a + ab * t), t)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Near {
    pub edge: usize,
    /// On screen, in pixels.
    pub distance: f32,
    /// The point of the edge nearest the cursor, in the world.
    pub point: Vec3,
}

/// A smooth (tangent) edge ranks as if it were this many pixels further from the cursor, FundaCAD 1's
/// SMOOTH_EDGE_PENALTY_PX, so a sharp edge that much further away is preferred over it.
pub const SMOOTH_PENALTY: f32 = 6.0;

/// What candidates are ordered and tied by: the screen distance, pushed back for an edge in `smooth`.
pub fn rank(n: &Near, smooth: &[u32]) -> f32 {
    n.distance + if smooth.contains(&(n.edge as u32)) { SMOOTH_PENALTY } else { 0.0 }
}

/// The edge nearest `cursor` on screen within `reach` pixels. `project` puts a world point on screen and says None for
/// one behind the camera.
#[cfg(test)]
pub fn nearest(lines: &[Vec<Vec3>], project: impl Fn(Vec3) -> Option<Vec2>, cursor: Vec2, reach: f32) -> Option<Near> {
    within(lines, project, cursor, reach).into_iter().min_by(|a, b| a.distance.total_cmp(&b.distance))
}

/// Every edge within `reach` pixels of `cursor`, each at its closest approach, in edge order.
/// The place along the world segment `wa` to `wb` that projects to `t` of the way from `a` to `b` on screen. A
/// perspective view squeezes the far end, so the screen fraction is not the world one, and reading it as such put
/// the point well off the edge on a long one, where the depth test then took it for hidden behind its own face.
fn world_param(project: impl Fn(Vec3) -> Option<Vec2>, wa: Vec3, wb: Vec3, a: Vec2, b: Vec2, t: f32) -> f32 {
    let ab = b - a;
    let len2 = ab.length_squared();
    if len2 < 1e-9 {
        return t;
    }
    let along = |s: f32| project(wa.lerp(wb, s)).map(|p| (p - a).dot(ab) / len2);
    let (mut lo, mut hi) = (0.0_f32, 1.0_f32);
    for _ in 0..30 {
        let mid = (lo + hi) * 0.5;
        match along(mid) {
            Some(f) if f < t => lo = mid,
            Some(_) => hi = mid,
            None => return t,
        }
    }
    (lo + hi) * 0.5
}

/// The box around every point of a body's edges, None for none.
pub fn span_of(lines: &[Vec<Vec3>]) -> Option<(Vec3, Vec3)> {
    super::scene::span(lines.iter().flatten().copied())
}

/// Whether anything in the box can land within `reach` pixels of `cursor`. A box with a corner behind the camera
/// always can, since only a box wholly in front projects inside the hull of its corners.
pub fn box_near(lo: Vec3, hi: Vec3, project: impl Fn(Vec3) -> Option<Vec2>, cursor: Vec2, reach: f32) -> bool {
    let (mut a, mut b) = (Vec2::INFINITY, Vec2::NEG_INFINITY);
    for k in 0..8 {
        let corner = Vec3::new(
            if k & 1 == 0 { lo.x } else { hi.x },
            if k & 2 == 0 { lo.y } else { hi.y },
            if k & 4 == 0 { lo.z } else { hi.z },
        );
        let Some(p) = project(corner) else { return true };
        (a, b) = (a.min(p), b.max(p));
    }
    cursor.clamp(a, b).distance(cursor) <= reach + 0.5
}

pub fn within(lines: &[Vec<Vec3>], project: impl Fn(Vec3) -> Option<Vec2>, cursor: Vec2, reach: f32) -> Vec<Near> {
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let screen: Vec<Option<Vec2>> = line.iter().map(|p| project(*p)).collect();
        let mut best: Option<Near> = None;
        for (w, world) in screen.windows(2).zip(line.windows(2)) {
            let (Some(a), Some(b)) = (w[0], w[1]) else { continue };
            let (d, t) = to_segment(cursor, a, b);
            if d <= reach && best.is_none_or(|n| d < n.distance) {
                let s = world_param(&project, world[0], world[1], a, b, t);
                best = Some(Near { edge: i, distance: d, point: world[0].lerp(world[1], s) });
            }
        }
        out.extend(best);
    }
    out
}
