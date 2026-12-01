//! Where the popup has room: between the left cards and the view controls on the right, and clear of the inspect card
//! that opens left of the view controls, measured as they lay out, with the size the popup last laid out at.

#[cfg(test)]
#[path = "room_tests.rs"]
mod tests;

use std::cell::Cell;

use gpui::{px, Bounds, Pixels, Point};

/// The narrowest room beside the inspect card the popup still wraps into, else it drops below the card.
const MIN_BESIDE_CARD: f32 = 160.;

thread_local! {
    static RAIL_LEFT: Cell<Option<f32>> = const { Cell::new(None) };
    static PANEL_RIGHT: Cell<f32> = const { Cell::new(0.) };
    static CARD: Cell<Option<Card>> = const { Cell::new(None) };
    static SIZE: Cell<(f32, f32)> = const { Cell::new((0., 0.)) };
    /// The width the popup takes on one row, kept from the last frame it laid out uncapped.
    static NATURAL: Cell<f32> = const { Cell::new(0.) };
}

/// The inspect card's left edge, top and bottom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Card {
    pub left: f32,
    pub top: f32,
    pub bottom: f32,
}

pub fn set_rail_left(x: f32) {
    RAIL_LEFT.set(Some(x));
}

pub fn set_panel_right(x: f32) {
    PANEL_RIGHT.set(x);
}

/// True when the card moved, so the popup is placed again.
pub fn set_card(b: Option<Bounds<Pixels>>) -> bool {
    let card = b.map(|b| Card { left: b.left().as_f32(), top: b.top().as_f32(), bottom: b.bottom().as_f32() });
    CARD.replace(card) != card
}

/// True when the size changed, so the popup is placed again with it. A `capped` row may have wrapped, so only an
/// uncapped one tells the width it wants.
pub fn set_size(w: f32, h: f32, capped: bool) -> bool {
    if !capped {
        NATURAL.set(w);
    }
    let (ow, oh) = SIZE.replace((w, h));
    (ow - w).abs() > 0.5 || (oh - h).abs() > 0.5
}

/// Where the popup goes and the width it wraps at, None for one row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
    pub cap: Option<f32>,
}

/// The stage the popup has: `left` past the left cards, `right` short of the view controls, the inspect card.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub left: f32,
    pub right: f32,
    pub card: Option<Card>,
}

/// The popup beside the model point at `anchor`, `dx` right of it, top at `y`, with its laid out `size` and the
/// `natural` width of one row. Level with the inspect card it keeps left of the card, else goes below it when the
/// room there is too narrow. A row wider than its room wraps at the room's width.
pub fn place(anchor: f32, dx: f32, y: f32, size: (f32, f32), natural: f32, room: Room, margin: f32) -> Spot {
    let (w, h) = size;
    let mut right = room.right;
    let mut y = y;
    if let Some(c) = room.card.filter(|c| y < c.bottom + margin && y + h > c.top - margin) {
        let beside = c.left - margin;
        if beside - room.left >= natural.min(MIN_BESIDE_CARD) {
            right = beside;
        } else {
            y = c.bottom + margin;
        }
    }
    let wide = (right - room.left).max(0.);
    let cap = (natural > wide).then_some(wide);
    let x = crate::viewport::fit_x(anchor, dx, cap.map_or(w, |c| w.min(c)), room.left, right);
    Spot { x, y, cap }
}

/// `at` moved left of the model point when the box would reach under the view controls or the inspect card, kept off
/// the left panel too, and the width it wraps at when no spot fits it on one row.
pub fn fit(at: Point<Pixels>, beside: Option<(f32, f32, f32)>, margin: f32) -> (Point<Pixels>, Option<f32>) {
    let (Some((anchor, dx, view)), Some(rail)) = (beside, RAIL_LEFT.get()) else { return (at, None) };
    let room = Room { left: view.max(PANEL_RIGHT.get()) + margin, right: rail - margin, card: CARD.get() };
    let s = place(anchor, dx, at.y.as_f32(), SIZE.get(), NATURAL.get(), room, margin);
    (Point { x: px(s.x), y: px(s.y) }, s.cap)
}
