//! Where the popup has room: left of the view controls on the right, measured as they lay out, with the width the
//! popup last laid out at.

use std::cell::Cell;

use gpui::{px, Pixels, Point};

thread_local! {
    static RAIL_LEFT: Cell<Option<f32>> = const { Cell::new(None) };
    static WIDTH: Cell<f32> = const { Cell::new(0.) };
}

pub fn set_rail_left(x: f32) {
    RAIL_LEFT.set(Some(x));
}

/// True when the width changed, so the popup is placed again with it.
pub fn set_width(w: f32) -> bool {
    (WIDTH.replace(w) - w).abs() > 0.5
}

/// `at` moved left of the model point when the box would reach under the view controls.
pub fn fit(at: Point<Pixels>, beside: Option<(f32, f32)>, margin: f32) -> Point<Pixels> {
    let (Some((anchor, dx)), Some(rail)) = (beside, RAIL_LEFT.get()) else { return at };
    let x = crate::viewport::fit_x(anchor, dx, WIDTH.get(), margin, rail - margin);
    Point { x: px(x), y: at.y }
}
