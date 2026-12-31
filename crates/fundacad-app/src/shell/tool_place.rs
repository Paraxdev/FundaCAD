//! Where the running tool's settings go by themselves: beside the rail at the height of the pressed tool, or the nearest
//! spot that leaves the picked geometry, its handle and the value popup in sight.

#[cfg(test)]
#[path = "tool_place_tests.rs"]
mod tests;

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use gpui::{point, px, Bounds, Pixels, Point, Size};

use crate::theme::FLOAT_GAP;

/// What covering the part itself costs, against 1 for what was picked on it.
pub(super) const MODEL_COST: f32 = 0.15;
/// The share of the card, or of a smaller thing under it, that has to come free before it leaves its place.
const SLACK: f32 = 0.05;
/// What standing as far from home as the stage allows costs.
const FAR: f32 = 0.03;
/// An edge seen from its end still counts as this wide.
const LEAST: f32 = 12.;
/// How long the view has to stand still before the card looks for a new place.
const REST: Duration = Duration::from_millis(200);

/// Tells a view at rest from one that turns, zooms or flies, so the card does not hop along with it.
#[derive(Debug, Default)]
pub(super) struct Steady {
    seen: RefCell<Vec<Bounds<Pixels>>>,
    since: Cell<Option<Instant>>,
    started: Cell<Option<Instant>>,
}

impl Steady {
    pub fn reset(&self) {
        self.seen.borrow_mut().clear();
        (self.since.set(None), self.started.set(None));
    }

    /// Whether `seen` may move the card now. A tool that just started lays out its value box first, so it may too.
    pub fn rest(&self, seen: Vec<Bounds<Pixels>>, now: Instant) -> bool {
        if self.started.get().is_none() {
            self.started.set(Some(now));
        }
        if self.seen.replace(seen) != *self.seen.borrow() {
            self.since.set(Some(now));
        }
        let ago = |at: &Cell<Option<Instant>>| at.get().map(|at| now.saturating_duration_since(at));
        ago(&self.started).is_none_or(|t| t < REST) || ago(&self.since).is_none_or(|t| t >= REST)
    }
}

/// All in the stage's own space.
pub(super) struct Ask<'a> {
    pub panel: Size<Pixels>,
    /// The top left corners the panel may take run from here,
    pub from: Point<Pixels>,
    /// and it ends before this corner.
    pub to: Point<Pixels>,
    pub home: Point<Pixels>,
    /// What to keep clear of, with what covering it costs.
    pub avoid: &'a [(Bounds<Pixels>, f32)],
    /// Where it stands, kept while no other spot covers clearly less.
    pub now: Option<Point<Pixels>>,
}

/// How much of the card, or of the thing under it if that is smaller, each thing in `avoid` loses, times its cost.
fn covered(at: Point<Pixels>, panel: Size<Pixels>, avoid: &[(Bounds<Pixels>, f32)]) -> f32 {
    let area = |b: &Bounds<Pixels>| b.size.width.as_f32().max(0.) * b.size.height.as_f32().max(0.);
    let me = Bounds::new(at, panel).dilate(px(FLOAT_GAP * 0.5));
    let full = panel.width.as_f32() * panel.height.as_f32();
    let share = |b: &Bounds<Pixels>| {
        let thin = |len: Pixels| px(((LEAST - len.as_f32()) * 0.5).max(0.));
        let (x, y) = (thin(b.size.width), thin(b.size.height));
        let b = Bounds::from_corners(point(b.left() - x, b.top() - y), point(b.right() + x, b.bottom() + y));
        (area(&me.intersect(&b)) / full.min(area(&b)).max(1.)).min(1.)
    };
    avoid.iter().map(|(b, cost)| share(b) * cost).sum()
}

pub(super) fn choose(ask: &Ask) -> Point<Pixels> {
    let (w, h, gap) = (ask.panel.width, ask.panel.height, px(FLOAT_GAP));
    let hold = |p: Point<Pixels>| {
        let (right, bottom) = ((ask.to.x - w).max(ask.from.x), (ask.to.y - h).max(ask.from.y));
        point(p.x.clamp(ask.from.x, right), p.y.clamp(ask.from.y, bottom))
    };
    let home = hold(ask.home);
    let (mut xs, mut ys) = (vec![home.x, ask.from.x, ask.to.x - w], vec![home.y, ask.from.y, ask.to.y - h]);
    for (b, _) in ask.avoid {
        xs.extend([b.left() - gap - w, b.right() + gap]);
        ys.extend([b.top() - gap - h, b.bottom() + gap]);
    }
    let cost = |p: Point<Pixels>| covered(p, ask.panel, ask.avoid);
    let long = |d: Point<Pixels>| d.x.as_f32().hypot(d.y.as_f32());
    let across = long(ask.to - ask.from).max(1.);
    let (mut best, mut least) = (home, cost(home));
    for &x in &xs {
        for &y in &ys {
            let p = hold(point(x, y));
            let sum = cost(p) + FAR * long(p - home) / across;
            if sum < least {
                (best, least) = (p, sum);
            }
        }
    }
    match ask.now.map(hold) {
        Some(now) if cost(now) <= cost(best) + SLACK => now,
        _ => best,
    }
}
