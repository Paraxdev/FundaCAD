//! Where the running tool's settings go by themselves: beside the rail at the height of the pressed tool, or the nearest
//! spot that leaves the picked geometry, its handle and the value popup in sight.

#[cfg(test)]
#[path = "tool_place_tests.rs"]
mod tests;

use gpui::{point, px, Bounds, Pixels, Point, Size};

use crate::theme::FLOAT_GAP;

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
    /// Where it stands, kept while no other spot covers less.
    pub now: Option<Point<Pixels>>,
}

fn covered(at: Point<Pixels>, panel: Size<Pixels>, avoid: &[(Bounds<Pixels>, f32)]) -> f32 {
    let me = Bounds::new(at, panel).dilate(px(FLOAT_GAP * 0.5));
    let over = |b: &Bounds<Pixels>| {
        let both = me.intersect(b);
        both.size.width.as_f32().max(0.) * both.size.height.as_f32().max(0.)
    };
    avoid.iter().map(|(b, cost)| over(b) * cost).sum()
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
    let far = |p: Point<Pixels>| {
        let d = p - home;
        d.x.as_f32().hypot(d.y.as_f32())
    };
    let mut best = (home, cost(home));
    for &x in &xs {
        for &y in &ys {
            let p = hold(point(x, y));
            let c = cost(p);
            // Less than a pixel of cover is a rounding error.
            if c < best.1 - 1. || (c < best.1 + 1. && far(p) < far(best.0) - 0.5) {
                best = (p, c.min(best.1));
            }
        }
    }
    match ask.now.map(hold) {
        Some(now) if cost(now) <= best.1 + 1. => now,
        _ => best.0,
    }
}
