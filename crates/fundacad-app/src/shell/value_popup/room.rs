//! Where the popup has room: between the left cards and the view controls on the right, and clear of the view cube and
//! the inspect card left of the view controls and of the rail's foot buttons at the bottom left, measured as they lay
//! out, with the size the popup last laid out at.

#[cfg(test)]
#[path = "room_tests.rs"]
mod tests;

use std::cell::{Cell, RefCell};

use gpui::{canvas, px, Bounds, Canvas, Pixels, Point, Styled as _};

use crate::shell::layout::{zoom, Area};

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
    static POPUP: Cell<Option<Bounds<Pixels>>> = const { Cell::new(None) };
    /// A popup was laid out since the last `sweep_popup`.
    static POPUP_SEEN: Cell<bool> = const { Cell::new(false) };
    static BOXES: RefCell<Vec<(&'static str, Side, Bounds<Pixels>)>> = const { RefCell::new(Vec::new()) };
}

/// Which side of the view a floating box stands on, so a sketch label keeps right of it or left of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    /// At the bottom, the popup goes over it.
    Below,
    /// A line of help at the bottom middle, only a tool's settings card keeps off it.
    Middle,
}

/// Records the floating box `key` as last laid out, or drops it once it closed. True when it changed.
pub fn set_box(key: &'static str, side: Side, b: Option<Bounds<Pixels>>) -> bool {
    BOXES.with_borrow_mut(|boxes| {
        let at = boxes.iter().position(|(k, _, _)| *k == key);
        match (at, b) {
            (Some(i), Some(b)) if boxes[i].1 == side && boxes[i].2 == b => false,
            (Some(i), Some(b)) => {
                boxes[i] = (key, side, b);
                true
            }
            (None, Some(b)) => {
                boxes.push((key, side, b));
                true
            }
            (Some(i), None) => {
                boxes.remove(i);
                true
            }
            (None, None) => false,
        }
    })
}

/// The floating boxes on `side`, as FundaCAD 1's SketchDimLayer read its cards.
pub fn boxes(side: Side) -> Vec<Bounds<Pixels>> {
    BOXES.with_borrow(|boxes| boxes.iter().filter(|(_, s, _)| *s == side).map(|(_, _, b)| *b).collect())
}

/// Drops the popup once a whole frame laid none out. The viewport draws some of them itself, after the shell.
pub fn sweep_popup() {
    if !POPUP_SEEN.replace(false) {
        POPUP.set(None);
    }
}

/// Records where the popup stands. True when it moved under a tool's settings card.
pub fn set_popup(b: Bounds<Pixels>) -> bool {
    POPUP_SEEN.set(true);
    POPUP.replace(Some(b)) != Some(b) && BOXES.with_borrow(|boxes| boxes.iter().any(|(k, _, _)| *k == "tool-float"))
}

/// The popup and the boxes over the view that a tool's settings card keeps off.
pub fn cards() -> Vec<Bounds<Pixels>> {
    let over = BOXES.with_borrow(|boxes| {
        let over = |k: &str| ["card", "foot"].contains(&k) || k.starts_with("float-");
        boxes.iter().filter(|(k, _, _)| over(k)).map(|(_, _, b)| *b).collect::<Vec<_>>()
    });
    over.into_iter().chain(POPUP.get()).collect()
}

/// The panels somebody lifted off the columns.
pub fn floats() -> Vec<Bounds<Pixels>> {
    BOXES.with_borrow(|all| all.iter().filter(|(k, _, _)| k.starts_with("float-")).map(|(_, _, b)| *b).collect())
}

pub fn cube() -> Option<Bounds<Pixels>> {
    BOXES.with_borrow(|boxes| boxes.iter().find(|(k, _, _)| *k == "cube").map(|(_, _, b)| *b))
}

pub fn rail_left() -> Option<f32> {
    RAIL_LEFT.get()
}

/// The boxes over the view that lie within its left and right edge. A tool's settings card keeps off the popup itself.
pub(super) fn over_view() -> Vec<Bounds<Pixels>> {
    let within = |k: &str| ["card", "cube", "foot"].contains(&k) || k.starts_with("float-");
    BOXES.with_borrow(|all| {
        all.iter().filter(|(k, side, _)| *side == Side::Below || within(k)).map(|(_, _, b)| *b).collect()
    })
}

/// A cover over its parent that records it as the floating box `key` each frame. Note: without a top and a left GPUI
/// lays it out below what its parent holds.
pub fn measure_box(key: &'static str, side: Side) -> Canvas<()> {
    canvas(
        move |b, window, _| {
            if set_box(key, side, Some(window.from_area(b))) {
                window.on_next_frame(|window, _| window.refresh());
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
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

pub fn panel_right() -> f32 {
    PANEL_RIGHT.get()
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
    let moved = set_box("card", Side::Right, b);
    CARD.replace(card) != card || moved
}

/// True when the view cube moved, so the popup is placed again.
pub fn set_cube(b: Bounds<Pixels>) -> bool {
    let cube = card_of(Some(b));
    let moved = set_box("cube", Side::Right, Some(b));
    CUBE.replace(cube) != cube || moved
}

/// Drops the view cube while the compact shell shows none.
pub fn clear_cube() {
    set_box("cube", Side::Right, None);
    CUBE.set(None);
}

pub fn clear_foot() {
    set_box("foot", Side::Left, None);
    FOOT.set(None);
}

/// True when the rail's foot moved, so the popup is placed again.
pub fn set_foot(b: Bounds<Pixels>) -> bool {
    let foot = Some(Foot { right: b.right().as_f32(), top: b.top().as_f32(), bottom: b.bottom().as_f32() });
    let moved = set_box("foot", Side::Left, Some(b));
    FOOT.replace(foot) != foot || moved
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

/// Keep a manually positioned popup wrapped until its full row fits again.
pub(super) fn wrap_at(width: f32) -> Option<f32> {
    (NATURAL.get() > width).then_some(width)
}

/// The size the popup last laid out at.
pub fn size() -> (f32, f32) {
    SIZE.get()
}

/// A cover over its parent that hands `set` the parent's bounds each frame and lays out again when they moved.
pub fn measure(set: fn(Bounds<Pixels>) -> bool) -> Canvas<()> {
    canvas(
        move |b, window, _| {
            if set(window.from_area(b)) {
                window.refresh();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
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
/// Made larger it also keeps off the help at the bottom of a window `window_h` high.
pub fn fit(
    at: Point<Pixels>,
    beside: Option<(f32, f32, f32)>,
    window_h: f32,
    margin: f32,
) -> (Point<Pixels>, Option<f32>) {
    let (Some((anchor, dx, view)), Some(rail)) = (beside, RAIL_LEFT.get()) else { return (at, None) };
    let room = Room {
        left: view.max(PANEL_RIGHT.get()) + margin,
        right: rail - margin,
        card: CARD.get(),
        cube: CUBE.get(),
        foot: FOOT.get(),
    };
    let size = SIZE.get();
    let (larger, bottom) = (zoom(Area::Values) > 1., window_h - margin);
    let y = if larger { at.y.as_f32().min(bottom - size.1) } else { at.y.as_f32() };
    let mut s = place(anchor, dx, y, size, NATURAL.get(), room, margin);
    let now = crate::ui::compact::now();
    if now.on {
        s.y = over(s, size, now.h - now.safe.bottom - margin, &boxes(Side::Below), margin);
    } else if larger {
        s.y = over(s, size, bottom, &boxes(Side::Middle), margin);
    }
    (Point { x: px(s.x), y: px(s.y) }, s.cap)
}

/// The popup's top once it stays above `bottom` and over the boxes there.
fn over(s: Spot, (w, h): (f32, f32), bottom: f32, below: &[Bounds<Pixels>], margin: f32) -> f32 {
    let mut below: Vec<_> = below.iter().filter(|b| s.x < b.right().as_f32() && s.x + w > b.left().as_f32()).collect();
    below.sort_by(|a, b| b.top().as_f32().total_cmp(&a.top().as_f32()));
    below.iter().fold(s.y.min(bottom - h), |y, b| {
        let (above, under) = (b.top().as_f32() - margin - h, b.bottom().as_f32() + margin);
        match y > above && y < under {
            true if above < 0. => under.min(bottom - h),
            true => above,
            false => y,
        }
    })
}

/// The top right corner of a popup at the top of `view`, about centred there.
pub fn dock(view: Bounds<Pixels>, margin: f32) -> Point<Pixels> {
    let x = (view.center().x + px(130.)).min(view.right() - px(margin));
    Point { x, y: view.top() + px(margin) }
}

/// A box to keep a following popup clear of, as left, top, right and bottom.
pub type Rect = (f32, f32, f32, f32);

/// The popup's top left during a drag: `gap` right of and below the cursor, flipped to its left or above it where it
/// would run past the box's edges or onto an `avoid` box, then held inside the box, so it stays clear of the cursor
/// wherever the box has room for it.
pub fn follow(
    cursor: (f32, f32),
    size: (f32, f32),
    (left, top, right, bottom): Rect,
    gap: f32,
    avoid: &[Rect],
) -> (f32, f32) {
    let axis = |c: f32, len: f32, lo: f32, hi: f32, before: bool| {
        let after = c + gap;
        let at = if before || after + len > hi { c - gap - len } else { after };
        at.min(hi - len).max(lo)
    };
    let at = |bx: bool, by: bool| (axis(cursor.0, size.0, left, right, bx), axis(cursor.1, size.1, top, bottom, by));
    let clear =
        |(x, y): (f32, f32)| avoid.iter().all(|&(l, t, r, b)| x >= r || x + size.0 <= l || y >= b || y + size.1 <= t);
    let tries = [at(false, false), at(true, false), at(false, true), at(true, true)];
    tries.into_iter().find(|p| clear(*p)).unwrap_or(tries[0])
}

/// Where the popup follows the cursor at `cursor` in `view`, kept off the left cards, the view controls, the view
/// cube, the inspect card and the rail's foot as `fit` keeps it.
pub fn follow_at(cursor: glam::Vec2, view: Bounds<Pixels>, gap: f32, margin: f32) -> Point<Pixels> {
    let left = view.left().as_f32().max(PANEL_RIGHT.get()) + margin;
    let right = RAIL_LEFT.get().unwrap_or(view.right().as_f32()) - margin;
    let edges = (left, view.top().as_f32() + margin, right, view.bottom().as_f32() - margin);
    let cards = CUBE.get().into_iter().chain(CARD.get());
    let mut avoid: Vec<Rect> =
        cards.map(|c| (c.left - margin, c.top - margin, f32::INFINITY, c.bottom + margin)).collect();
    avoid.extend(FOOT.get().map(|f| (f32::NEG_INFINITY, f.top - margin, f.right + margin, f.bottom + margin)));
    let (x, y) = follow((cursor.x, cursor.y), SIZE.get(), edges, gap, &avoid);
    Point { x: px(x), y: px(y) }
}
