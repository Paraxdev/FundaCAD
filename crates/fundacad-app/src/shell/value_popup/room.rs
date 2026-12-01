//! Where the popup has room: between the left cards and the view controls on the right, measured as they lay out,
//! with the width the popup last laid out at.

use std::cell::Cell;

use gpui::{px, Pixels, Point};

thread_local! {
    static RAIL_LEFT: Cell<Option<f32>> = const { Cell::new(None) };
    static PANEL_RIGHT: Cell<f32> = const { Cell::new(0.) };
    static WIDTH: Cell<f32> = const { Cell::new(0.) };
}

pub fn set_rail_left(x: f32) {
    RAIL_LEFT.set(Some(x));
}

pub fn set_panel_right(x: f32) {
    PANEL_RIGHT.set(x);
}

/// True when the width changed, so the popup is placed again with it.
pub fn set_width(w: f32) -> bool {
    (WIDTH.replace(w) - w).abs() > 0.5
}

/// `at` moved left of the model point when the box would reach under the view controls, kept off the left panel too.
pub fn fit(at: Point<Pixels>, beside: Option<(f32, f32, f32)>, margin: f32) -> Point<Pixels> {
    let (Some((anchor, dx, view)), Some(rail)) = (beside, RAIL_LEFT.get()) else { return at };
    let x = crate::viewport::fit_x(anchor, dx, WIDTH.get(), view.max(PANEL_RIGHT.get()) + margin, rail - margin);
    Point { x: px(x), y: at.y }
}
