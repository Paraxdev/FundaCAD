//! A body's edges as the engine sends them, polylines in one flat array, and finding the one under the cursor.

#[cfg(test)]
#[path = "edge_pick_tests.rs"]
mod tests;

use fundacad_client::Body;
use glam::{Vec2, Vec3};

/// A body's edge polylines, shared between the scene body that built them and every rescan that keeps the body.
pub type Lines = std::sync::Arc<Vec<Vec<Vec3>>>;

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
#[cfg(test)]
pub fn box_near(lo: Vec3, hi: Vec3, project: impl Fn(Vec3) -> Option<Vec2>, cursor: Vec2, reach: f32) -> bool {
    near_box(box_on_screen(lo, hi, project), cursor, reach)
}

/// Lines per group, each group culled on screen by its world box before its points are projected.
const GROUP: usize = 32;

pub struct Group {
    pub lines: std::ops::Range<usize>,
    pub lo: Vec3,
    pub hi: Vec3,
}

/// Runs of `GROUP` lines in order with their boxes, a run with no points left out.
pub fn groups(lines: &[Vec<Vec3>]) -> Vec<Group> {
    (0..lines.len())
        .step_by(GROUP)
        .filter_map(|start| {
            let range = start..(start + GROUP).min(lines.len());
            let (lo, hi) = span_of(&lines[range.clone()])?;
            Some(Group { lines: range, lo, hi })
        })
        .collect()
}

/// The screen box of a world box's corners, None when a corner lies behind the camera.
pub fn box_on_screen(lo: Vec3, hi: Vec3, project: impl Fn(Vec3) -> Option<Vec2>) -> Option<(Vec2, Vec2)> {
    let (mut a, mut b) = (Vec2::INFINITY, Vec2::NEG_INFINITY);
    for k in 0..8 {
        let corner = Vec3::new(
            if k & 1 == 0 { lo.x } else { hi.x },
            if k & 2 == 0 { lo.y } else { hi.y },
            if k & 4 == 0 { lo.z } else { hi.z },
        );
        let p = project(corner)?;
        (a, b) = (a.min(p), b.max(p));
    }
    Some((a, b))
}

/// `box_near` for a box `box_on_screen` gave.
pub fn near_box(screen: Option<(Vec2, Vec2)>, cursor: Vec2, reach: f32) -> bool {
    screen.is_none_or(|(a, b)| cursor.clamp(a, b).distance(cursor) <= reach + 0.5)
}

/// A polyline put on screen once for every hover while the camera holds still.
pub struct ScreenLine {
    points: Vec<Option<Vec2>>,
    /// The box around the points on screen, None when none landed.
    bounds: Option<(Vec2, Vec2)>,
}

pub fn on_screen(lines: &[Vec<Vec3>], project: impl Fn(Vec3) -> Option<Vec2>) -> Vec<ScreenLine> {
    lines
        .iter()
        .map(|line| {
            let points: Vec<Option<Vec2>> = line.iter().map(|p| project(*p)).collect();
            let bounds = points
                .iter()
                .flatten()
                .fold(None, |b: Option<(Vec2, Vec2)>, p| Some(b.map_or((*p, *p), |(lo, hi)| (lo.min(*p), hi.max(*p)))));
            ScreenLine { points, bounds }
        })
        .collect()
}

pub fn within(lines: &[Vec<Vec3>], project: impl Fn(Vec3) -> Option<Vec2>, cursor: Vec2, reach: f32) -> Vec<Near> {
    within_on_screen(lines, &on_screen(lines, &project), project, cursor, reach)
}

/// `within` with the points already on screen, `screen` from `on_screen(lines, project)`.
pub fn within_on_screen(
    lines: &[Vec<Vec3>],
    screen: &[ScreenLine],
    project: impl Fn(Vec3) -> Option<Vec2>,
    cursor: Vec2,
    reach: f32,
) -> Vec<Near> {
    let mut out = Vec::new();
    for (i, (line, shot)) in lines.iter().zip(screen).enumerate() {
        if !shot.bounds.is_some_and(|b| near_box(Some(b), cursor, reach)) {
            continue;
        }
        let mut best: Option<Near> = None;
        for (w, world) in shot.points.windows(2).zip(line.windows(2)) {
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

/// FundaCAD 1's EDGE_GRAB_PX: how far from an edge on screen it is still a candidate, and all an edge tool asks.
pub const GRAB_PX: f32 = 13.0;
/// Over a face an edge is preferred only this close, less on a face too small on screen (FC1 edgeBand.ts).
pub const NEAR_PX: f32 = 3.0;
const BAND_FRACTION: f32 = 0.2;
const BAND_MIN_PX: f32 = 0.75;
const SHORT_MAX_PX: f32 = 15.0;
const SHORT_BOOST_PX: f32 = 6.0;
const SMOOTH_BAND_PX: f32 = 1.0;
/// Of the model's box diagonal, the depth an edge may lie behind the surface on its sight line and still be seen;
/// it absorbs tessellation error, a 100 x 100 x 2 plate gets 0.28 mm against 2 mm of material.
const DEPTH_FRACTION: f32 = 0.002;
/// Body tests the sight rays of one pick may spend, FC1's SIGHT_TEST_BUDGET.
pub const SIGHT_BUDGET: usize = 24_000;

pub fn band_px(face_extent_px: Option<f32>) -> f32 {
    match face_extent_px.filter(|e| e.is_finite()) {
        Some(e) => (e * BAND_FRACTION).clamp(BAND_MIN_PX, NEAR_PX),
        None => NEAR_PX,
    }
}

/// Added to the band of an edge foreshortened under SHORT_MAX_PX on screen, up to SHORT_BOOST_PX at zero length.
pub fn short_boost_px(edge_len_px: Option<f32>) -> f32 {
    match edge_len_px.filter(|l| l.is_finite() && *l < SHORT_MAX_PX) {
        Some(l) => (1.0 - l.max(0.0) / SHORT_MAX_PX) * SHORT_BOOST_PX,
        None => 0.0,
    }
}

/// How close the cursor must be for this edge to be preferred over the face under it.
pub fn band_for(face_band: f32, short_boost: f32, smooth: bool) -> f32 {
    if smooth {
        face_band.min(SMOOTH_BAND_PX)
    } else {
        face_band + short_boost
    }
}

/// Whether an edge `edge_dist` along its sight line lies behind the first surface hit there, `diagonal` the model's.
pub fn occluded(edge_dist: f32, face_dist: Option<f32>, diagonal: f32) -> bool {
    let Some(face) = face_dist else { return false };
    let s = if diagonal.is_finite() && diagonal > 0.0 { diagonal } else { 0.0 };
    edge_dist.is_finite() && edge_dist > face + (s * DEPTH_FRACTION).max(1e-6)
}

/// `budget` indices spread across `0..total`, not a prefix: tessellator order is spatially coherent, so a prefix
/// measures a couple of rows of a big face as a sliver.
pub fn sample_indices(total: usize, budget: usize) -> Vec<usize> {
    if total <= budget {
        return (0..total).collect();
    }
    (0..budget).map(|k| k * total / budget).collect()
}

/// The (min, max) of a screen box's width and height, None when no point landed.
pub fn screen_extent(points: impl IntoIterator<Item = Vec2>) -> Option<(f32, f32)> {
    let (mut lo, mut hi) = (Vec2::INFINITY, Vec2::NEG_INFINITY);
    for p in points.into_iter().filter(|p| p.is_finite()) {
        (lo, hi) = (lo.min(p), hi.max(p));
    }
    let size = (lo.x <= hi.x).then(|| hi - lo)?;
    Some((size.min_element(), size.max_element()))
}
