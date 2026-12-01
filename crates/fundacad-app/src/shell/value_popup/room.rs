//! Where the popup has room: between the left cards and the view controls on the right, and clear of the view cube and
//! the inspect card left of the view controls and of the rail's foot buttons at the bottom left, measured as they lay
//! out, with the size the popup last laid out at.

#[cfg(test)]
#[path = "room_tests.rs"]
mod tests;

use std::cell::Cell;

use gpui::{canvas, px, Bounds, Canvas, Pixels, Point, Styled as _};

/// The narrowest room beside the inspect card the popup still wraps into, else it drops below the card.
const MIN_BESIDE_CARD: f32 = 160.;

thread_local! {
    static RAIL_LEFT: Cell<Option<f32>> = const { Cell::new(None) };
    static PANEL_RIGHT: Cell<f32> = const { Cell::new(0.) };
    static CARD: Cell<Option<Card>> = const { Cell::new(None) };
    static CUBE: Cell<Option<Card>> = const { Cell::new(None) };
    static FOOT: Cell<Option<Foot>> = const { Cell::new(None) };
    static SIZE: Cell<(f32, f32)> = const { Cell::new((0., 0.)) };
    /// The width the popup takes on one row, kept from the last frame it laid out uncapped.
    static NATURAL: Cell<f32> = const { Cell::new(0.) };
}

/// The left edge, top and bottom of a box at the right of the stage, the inspect card or the view cube.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Card {
    pub left: f32,
    pub top: f32,
    pub bottom: f32,
}

/// The right edge, top and bottom of the rail's foot buttons with their labels, Isolate, Section View and Measure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foot {
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

pub fn set_rail_left(x: f32) {
    RAIL_LEFT.set(Some(x));
}

pub fn set_panel_right(x: f32) {
    PANEL_RIGHT.set(x);
}

fn card_of(b: Option<Bounds<Pixels>>) -> Option<Card> {
    b.map(|b| Card { left: b.left().as_f32(), top: b.top().as_f32(), bottom: b.bottom().as_f32() })
}

/// True when the card moved, so the popup is placed again.
pub fn set_card(b: Option<Bounds<Pixels>>) -> bool {
    let card = card_of(b);
    CARD.replace(card) != card
}

/// True when the view cube moved, so the popup is placed again.
pub fn set_cube(b: Bounds<Pixels>) -> bool {
    let cube = card_of(Some(b));
    CUBE.replace(cube) != cube
}

/// True when the rail's foot moved, so the popup is placed again.
pub fn set_foot(b: Bounds<Pixels>) -> bool {
    let foot = Some(Foot { right: b.right().as_f32(), top: b.top().as_f32(), bottom: b.bottom().as_f32() });
    FOOT.replace(foot) != foot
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

/// A cover over its parent that hands `set` the parent's bounds each frame and lays out again when they moved.
pub fn measure(set: fn(Bounds<Pixels>) -> bool) -> Canvas<()> {
    canvas(
        move |b, window, _| {
            if set(b) {
                window.refresh();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

/// Where the popup goes and the width it wraps at, None for one row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
    pub cap: Option<f32>,
}

/// The stage the popup has: `left` past the left cards, `right` short of the view controls, and the boxes it keeps
/// clear of.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Room {
    pub left: f32,
    pub right: f32,
    pub card: Option<Card>,
    pub cube: Option<Card>,
    pub foot: Option<Foot>,
}

/// The popup beside the model point at `anchor`, `dx` right of it, top at `y`, with its laid out `size` and the
/// `natural` width of one row. Level with the view cube or the inspect card it keeps left of them, else goes below
/// them when the room there is too narrow. Level with the rail's foot it keeps right of its labels, else goes above
/// it. A row wider than its room wraps at the room's width.
pub fn place(anchor: f32, dx: f32, y: f32, size: (f32, f32), natural: f32, room: Room, margin: f32) -> Spot {
    let (w, h) = size;
    let (mut left, mut right, mut y) = (room.left, room.right, y);
    let need = natural.min(MIN_BESIDE_CARD);
    let level = |y: f32, top: f32, bottom: f32| y < bottom + margin && y + h > top - margin;
    let mut cards: Vec<Card> = room.cube.into_iter().chain(room.card).collect();
    cards.sort_by(|a, b| a.top.total_cmp(&b.top));
    for c in &cards {
        if level(y, c.top, c.bottom) && c.left - margin - left < need {
            y = c.bottom + margin;
        }
    }
    // Narrowed only by the boxes still level once it dropped, a box it went below gives its width back.
    for c in cards.iter().filter(|c| level(y, c.top, c.bottom)) {
        right = right.min(c.left - margin);
    }
    if let Some(f) = room.foot.filter(|f| level(y, f.top, f.bottom)) {
        let past = f.right + margin;
        if right - past >= need {
            left = left.max(past);
        } else {
            y = f.top - margin - h;
        }
    }
    let wide = (right - left).max(0.);
    let cap = (natural > wide).then_some(wide);
    let x = crate::viewport::fit_x(anchor, dx, cap.map_or(w, |c| w.min(c)), left, right);
    Spot { x, y, cap }
}

/// `at` moved left of the model point when the box would reach under the view controls, the view cube or the inspect
/// card, kept off the left panel and the rail's foot too, and the width it wraps at when no spot fits it on one row.
pub fn fit(at: Point<Pixels>, beside: Option<(f32, f32, f32)>, margin: f32) -> (Point<Pixels>, Option<f32>) {
    let (Some((anchor, dx, view)), Some(rail)) = (beside, RAIL_LEFT.get()) else { return (at, None) };
    let room = Room {
        left: view.max(PANEL_RIGHT.get()) + margin,
        right: rail - margin,
        card: CARD.get(),
        cube: CUBE.get(),
        foot: FOOT.get(),
    };
    let s = place(anchor, dx, at.y.as_f32(), SIZE.get(), NATURAL.get(), room, margin);
    (Point { x: px(s.x), y: px(s.y) }, s.cap)
}
