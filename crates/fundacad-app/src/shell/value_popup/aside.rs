//! Where the box stands under a finger: clear of every handle and of the way each is pulled, beside it or behind it.

#[cfg(test)]
#[path = "aside_tests.rs"]
mod tests;

use glam::Vec2;
use gpui::{px, Bounds, Pixels};

use super::room;
use crate::ui::compact;

/// From a handle's line to a box newly placed, its reach and a fingertip on the edge of it.
const CLEAR: f32 = compact::TARGET + 12.;
/// Leave a full target between the box and the arrow as the number grows.
pub(super) const KEEP: f32 = compact::TARGET;
/// How far past its tip an arrow is pulled, mostly, now and then, and over any screen.
const PULLS: [f32; 3] = [120., 300., 4000.];
const STEP: f32 = 12.;
/// What a longer number adds to the box while the handle is pulled.
const GROWS: f32 = 48.;
/// The farthest the box looks for a place from the handle.
const FAR: f32 = 420.;

/// The corners of what holds the box, and the boxes in it that it keeps off.
#[derive(Clone, Debug, Default)]
pub(super) struct Stage {
    pub lo: Vec2,
    pub hi: Vec2,
    pub avoid: Vec<(Vec2, Vec2)>,
}

impl Stage {
    pub(super) fn of(view: Bounds<Pixels>, margin: f32) -> Self {
        let now = compact::now();
        let flat = |b: Bounds<Pixels>| {
            let b = (b.left(), b.top(), b.right(), b.bottom());
            (Vec2::new(b.0.as_f32(), b.1.as_f32()), Vec2::new(b.2.as_f32(), b.3.as_f32()))
        };
        let (lo, hi) = flat(view);
        let lo = Vec2::new(lo.x.max(room::panel_right()).max(now.safe.left), lo.y.max(now.safe.top));
        let right = hi.x.min(room::rail_left().unwrap_or(hi.x)).min(now.w - now.safe.right);
        let hi = Vec2::new(right, hi.y.min(now.h - now.safe.bottom));
        let edge = Vec2::splat(margin);
        let avoid = room::over_view().into_iter().map(flat).map(|(a, b)| (a - edge, b + edge)).collect();
        Self { lo: lo + edge, hi: hi - edge, avoid }
    }

    pub(super) fn clamp(&self, at: Vec2, size: Vec2) -> Vec2 {
        at.min(self.hi - size).max(self.lo)
    }

    pub(super) fn free(&self, at: Vec2, size: Vec2) -> bool {
        let end = at + size;
        self.avoid.iter().all(|(a, b)| at.x >= b.x || end.x <= a.x || at.y >= b.y || end.y <= a.y)
    }
}

/// From the box to the line between `a` and `b`, 0 where they cross.
fn apart((lo, hi): (Vec2, Vec2), a: Vec2, b: Vec2) -> f32 {
    let d = b - a;
    let (mut t0, mut t1) = (0f32, 1f32);
    for k in 0..2 {
        if d[k] == 0. {
            if a[k] < lo[k] || a[k] > hi[k] {
                t1 = -1.;
            }
            continue;
        }
        let (u, v) = ((lo[k] - a[k]) / d[k], (hi[k] - a[k]) / d[k]);
        t0 = t0.max(u.min(v));
        t1 = t1.min(u.max(v));
    }
    if t0 <= t1 {
        return 0.;
    }
    let ends = [a, b].map(|p| p.distance(p.clamp(lo, hi)));
    let corners = [lo, hi, Vec2::new(lo.x, hi.y), Vec2::new(hi.x, lo.y)].map(|c| {
        let t = ((c - a).dot(d) / d.length_squared().max(1e-6)).clamp(0., 1.);
        c.distance(a + d * t)
    });
    ends.into_iter().chain(corners).fold(f32::INFINITY, f32::min)
}

/// The way an arrow is pulled, None for a ring or a plane, which turn or slide where they stand.
fn way(line: &[Vec2]) -> Option<(Vec2, Vec2)> {
    let &[root, tip] = line else { return None };
    (tip - root).try_normalize().map(|d| (tip, d))
}

/// How much a box at `at` covers of the handles and of their way, 0 with `clear` all around it.
pub(super) fn covers(at: Vec2, size: Vec2, lines: &[Vec<Vec2>], clear: f32) -> f32 {
    let b = (at, at + size);
    let most = |it: &mut dyn Iterator<Item = f32>| it.map(|d| (clear - d).max(0.)).fold(0., f32::max);
    let on = most(&mut lines.iter().flat_map(|l| l.windows(2)).map(|w| apart(b, w[0], w[1])));
    let ahead = |far: f32| most(&mut lines.iter().filter_map(|l| way(l)).map(|(tip, d)| apart(b, tip, tip + d * far)));
    on * 4. + PULLS.into_iter().map(ahead).sum::<f32>()
}

/// The top left of the nearest place that covers least. Beside the handles rather than behind, where they are pulled
/// back.
pub(super) fn find(size: Vec2, lines: &[Vec<Vec2>], stage: &Stage) -> Option<Vec2> {
    let root = *lines.first()?.first()?;
    let center = stage.clamp(root, Vec2::ZERO);
    let (lo, hi) = (stage.lo.max(center - size - FAR), (stage.hi - size).min(center + FAR));
    let along = |a: f32, b: f32| {
        let b = b.max(a);
        (0..=((b - a) / STEP).ceil() as usize).map(move |i| (a + i as f32 * STEP).min(b))
    };
    let cost = |at: Vec2| {
        let b = (at, at + size);
        let behind = lines.iter().filter_map(|l| way(l).map(|(_, d)| apart(b, l[0], l[0] - d * PULLS[2])));
        let behind = behind.map(|d| (CLEAR - d).max(0.)).fold(0., f32::max);
        covers(at, size, lines, CLEAR) * 100. + behind + root.distance(root.clamp(b.0, b.1))
    };
    let spots = along(lo.y, hi.y).flat_map(|y| along(lo.x, hi.x).map(move |x| Vec2::new(x, y)));
    spots.filter(|at| stage.free(*at, size)).map(|at| (at, cost(at))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|s| s.0)
}

/// Where the box last stood by the handles.
#[derive(Clone, Copy, Debug)]
pub(super) struct Spot {
    pub at: Vec2,
    root: Vec2,
    held: bool,
    /// It was placed with the size it was drawn at.
    sure: bool,
}

/// The box's next place. A held handle leaves it where it is, and after that it stays as long as it covers nothing.
/// The view turned under it takes it along.
pub(super) fn settle(
    was: Option<Spot>,
    drawn: Option<Vec2>,
    handles: &crate::viewport::box_press::Handles,
    stage: &Stage,
) -> Option<Spot> {
    let root = *handles.lines.first()?.first()?;
    let size = drawn.unwrap_or_else(|| room::size().into());
    let kept = was.filter(|s| s.sure).map(|s| {
        let to = if handles.held || s.held { s.at } else { s.at + root - s.root };
        Spot { at: stage.clamp(to, size), root, held: handles.held, sure: true }
    });
    let covers = |at: Vec2| covers(at, size, &handles.lines, KEEP);
    if let Some(k) = kept.filter(|k| handles.held || covers(k.at) == 0. && stage.free(k.at, size)) {
        return Some(k);
    }
    let grown = Vec2::new((size.x + GROWS).min(stage.hi.x - stage.lo.x).max(size.x), size.y);
    let new = find(grown, &handles.lines, stage);
    let new = if grown != size && new.is_none_or(|at| covers(at) > 0.) {
        find(size, &handles.lines, stage).or(new)
    } else {
        new
    };
    let better = |at: &Vec2| kept.is_none_or(|k| !stage.free(k.at, size) || covers(*at) + 1. < covers(k.at));
    new.filter(better).map(|at| Spot { at, root, held: handles.held, sure: drawn.is_some() }).or(kept)
}

pub(super) fn point_of(at: Vec2) -> gpui::Point<Pixels> {
    gpui::point(px(at.x), px(at.y))
}
