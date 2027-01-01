//! Where a guide's ring and caption bubble go, FundaCAD 1's ui/guide/placement.ts.

#[cfg(test)]
#[path = "place_tests.rs"]
mod tests;

use gpui::{point, px, Bounds, Pixels, Size};

use crate::theme::{S_3, S_4};

pub type Box = Bounds<Pixels>;

const GUTTER: f32 = S_4;
const GAP: f32 = S_3;
pub const RING_PAD: f32 = 4.;
/// Under the title bar and a rail at the top.
const CAPTION_TOP: f32 = 72.;

pub fn ring(target: Box) -> Box {
    target.dilate(px(RING_PAD))
}

/// What a bubble keeps off.
#[derive(Default)]
pub struct Keep {
    /// Open menus, never covered.
    pub menus: Vec<Box>,
    /// Dialogs, the value box and what the user is to pick, covered only when no other place is left.
    pub avoid: Vec<Box>,
    /// The rail, the cards and the view controls.
    pub chrome: Vec<Box>,
    /// The open sketch.
    pub work: Option<Box>,
}

fn clear(b: &Box, of: &[&[Box]]) -> bool {
    !of.iter().flat_map(|l| l.iter()).any(|r| b.intersects(r))
}

/// Room for a bubble of `size` in `view`, the lowest and highest it may start.
fn span(view: Size<Pixels>, size: Size<Pixels>) -> [(Pixels, Pixels); 2] {
    let g = px(GUTTER);
    [(g, (view.width - g - size.width).max(g)), (g, (view.height - g - size.height).max(g))]
}

/// Right of `target`, else left, below and above it, each only where it fits.
fn beside(target: Box, view: Size<Pixels>, size: Size<Pixels>) -> Vec<Box> {
    let (ring, gap, g) = (ring(target), px(GAP), px(GUTTER));
    let [xs, ys] = span(view, size);
    let (mid_x, mid_y) = (ring.center().x - size.width / 2., ring.center().y - size.height / 2.);
    let (mid_x, mid_y) = (mid_x.clamp(xs.0, xs.1), mid_y.clamp(ys.0, ys.1));
    let tries = [
        point(ring.right() + gap, mid_y),
        point(ring.left() - gap - size.width, mid_y),
        point(mid_x, ring.bottom() + gap),
        point(mid_x, ring.top() - gap - size.height),
    ];
    let fits = |b: &Box| b.left() >= g && b.top() >= g && b.right() <= view.width - g && b.bottom() <= view.height - g;
    tries.into_iter().map(|at| Bounds::new(at, size)).filter(fits).collect()
}

/// The bubble beside `target`, or else beside the menu in its way. None while no place is clear of an open menu.
pub fn bubble(target: Box, view: Size<Pixels>, size: Size<Pixels>, keep: &Keep) -> Option<Box> {
    let ring = [ring(target)];
    let [xs, ys] = span(view, size);
    let under = ring[0].bottom() + px(GAP);
    let last =
        point((ring[0].center().x - size.width / 2.).clamp(xs.0, xs.1), if under <= ys.1 { under } else { ys.0 });
    let last = Bounds::new(last, size);
    let mut spots = beside(target, view, size);
    spots.push(last);
    spots.extend(keep.menus.iter().flat_map(|m| beside(*m, view, size)));
    let free = |of: &[&[Box]]| spots.iter().find(|b| clear(b, of)).copied();
    free(&[&ring, &keep.menus, &keep.avoid, &keep.chrome])
        .or_else(|| free(&[&ring, &keep.menus, &keep.avoid]))
        .or_else(|| free(&[&ring, &keep.menus]))
        .or_else(|| clear(&last, &[&keep.menus]).then_some(last))
}

/// A bubble with nothing to point at, at the top center or beside the open sketch.
pub fn caption(view: Size<Pixels>, size: Size<Pixels>, keep: &Keep) -> Option<Box> {
    let [xs, _] = span(view, size);
    let top = Bounds::new(point((view.width / 2. - size.width / 2.).clamp(xs.0, xs.1), px(CAPTION_TOP)), size);
    let work: Vec<Box> = keep.work.map(ring).into_iter().collect();
    let mut spots = vec![top];
    spots.extend(keep.work.into_iter().flat_map(|w| beside(w, view, size)));
    // In a corner when the sketch fills the view.
    spots.extend([xs.0, xs.1].map(|x| Bounds::new(point(x, px(CAPTION_TOP)), size)));
    let free = |of: &[&[Box]]| spots.iter().find(|b| clear(b, of)).copied();
    let must: [&[Box]; 3] = [&work, &keep.menus, &keep.avoid];
    if let Some(at) = free(&[must[0], must[1], must[2], &keep.chrome]).or_else(|| free(&must)) {
        return Some(at);
    }
    match keep.avoid.iter().chain(&keep.menus).find(|b| top.intersects(b)) {
        Some(over) => bubble(*over, view, size, keep),
        None => Some(top),
    }
}
