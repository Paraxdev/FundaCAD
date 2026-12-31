//! Where the Parameters panel and an inspect card sit, as FundaCAD 1's panelStack placed its panels: in the stretch
//! between the rail labels and the right column, capped to that stretch rather than sliding under a card. The panel
//! takes the first stretch its 560 px fit, beside the inspect card or on the shelf under it, else the wider one.

use std::cell::Cell;

use crate::shell::layout::{self, left_clear, right_clear, Area, Part};
use crate::theme::{FLOAT_GAP, S_2};

/// Past the Items card and the rail with its labels, both as wide as they come.
#[cfg(test)]
pub(crate) const LEFT_CLEAR: f32 = 468.;
/// Clear of the History card and the view controls, both as wide as they come.
#[cfg(test)]
pub(crate) const RIGHT_CLEAR: f32 = 372.;
const MIN_W: f32 = 560.;
pub(in crate::shell) const MAX_W: f32 = 720.;
/// The least the panel shrinks to, its body scrolls sideways under its rows' width.
const LEAST_W: f32 = 200.;
const CARD_W: f32 = 300.;
/// FundaCAD 1's .measure-panel min-width.
const CARD_LEAST: f32 = 180.;
/// The least height the shelf under the card must leave, enough for the head and a row or two of the body.
const SHELF_LEAST_H: f32 = 160.;

thread_local! {
    static CARD_H: Cell<Option<f32>> = const { Cell::new(None) };
}

/// The inspect card's width in a window `window_w` wide, left of the view controls and clear of the rail labels.
pub fn card_w(window_w: f32) -> f32 {
    let z = layout::zoom(Area::Panels);
    (window_w - left_clear() - right_clear()).clamp(CARD_LEAST * z, CARD_W * z)
}

/// The inspect card's height as last painted, so the panel can take the shelf under it. Returns whether it changed.
pub(in crate::shell) fn set_card_h(h: Option<f32>) -> bool {
    CARD_H.with(|c| c.replace(h) != h)
}

pub(in crate::shell) fn card_h() -> Option<f32> {
    CARD_H.with(Cell::get)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub left: f32,
    pub top: f32,
    pub w: f32,
    /// The widest it could be here.
    pub most: f32,
}

/// The panel's left edge, top and width in a window `window_w` wide, with an inspect card `card` px wide and
/// `card_h` tall (once painted) left of the view controls, over a stage `stage_h` tall down to the status line.
pub fn place(window_w: f32, stage_h: f32, card: f32, card_h: Option<f32>) -> Place {
    if crate::ui::compact::on() {
        let w = (window_w - 2. * S_2).min(MAX_W);
        return Place { left: (window_w - w) / 2., top: S_2, w, most: w };
    }
    let z = layout::zoom(Area::Panels);
    let (left_clear, right_clear, max_w) = (left_clear(), right_clear(), layout::width(Part::Parameters) * z);
    let beside = right_clear + if card > 0. { card + FLOAT_GAP } else { 0. };
    let mut spans = vec![(FLOAT_GAP, window_w - left_clear - beside)];
    if let (true, Some(h)) = (card > 0., card_h) {
        let top = 2. * FLOAT_GAP + h;
        if stage_h - top - FLOAT_GAP >= SHELF_LEAST_H {
            spans.push((top, window_w - left_clear - right_clear));
        }
    }
    let widest = spans.iter().copied().fold(spans[0], |w, s| if s.1 > w.1 { s } else { w });
    let (top, free) = spans.into_iter().find(|s| s.1 >= (MIN_W * z).min(max_w)).unwrap_or(widest);
    let w = free.clamp(LEAST_W * z, max_w).min(window_w - 2. * FLOAT_GAP).max(0.);
    let centre = left_clear + free / 2.;
    let left = (centre - w / 2.).min(window_w - FLOAT_GAP - w).max(FLOAT_GAP);
    Place { left, top, w, most: free.max(LEAST_W * z) }
}

#[cfg(test)]
#[path = "place_tests.rs"]
mod tests;
