//! The compact shell's measures: a window narrower or lower than the desktop minimum lays out for a phone. The window's
//! size alone decides, so a small window on a PC gets it too.

use std::cell::{Cell, RefCell};

use gpui::{px, App, Edges, Pixels, WeakFocusHandle, Window};

#[cfg(test)]
#[path = "compact_tests.rs"]
mod tests;

/// The desktop layout's least window. Below it the left and right cards overlap.
pub const DESKTOP: (f32, f32) = (1000., 640.);
/// A finger's target, about 7 mm.
pub const TARGET: f32 = 44.;
/// Under this height, a phone held sideways with its keyboard up, only the view, the field and the actions show.
const TIGHT_H: f32 = 280.;
const SHEET_W: f32 = 304.;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Layout {
    pub on: bool,
    /// Taller than wide, the keyboard's height counted in, so typing never turns the layout.
    pub upright: bool,
    pub tight: bool,
    /// The on screen keyboard is up.
    pub typing: bool,
    pub w: f32,
    pub h: f32,
    /// What the system bars and a cutout take off each edge.
    pub safe: Edges<f32>,
}

thread_local! {
    static NOW: Cell<Layout> = Cell::default();
    /// The field typed into and the height it was last brought into view at.
    static FIELD: RefCell<Option<(WeakFocusHandle, i32)>> = const { RefCell::new(None) };
}

#[cfg(test)]
thread_local! {
    /// A phone's system bars and keyboard for a test's window.
    pub static INSETS: RefCell<Option<gpui::WindowInsets>> = const { RefCell::new(None) };
}

/// `size` and `safe` in the app's own pixels, `zoom` the app's zoom, `keyboard` what the keyboard took off the height.
pub fn layout(size: (f32, f32), zoom: f32, safe: Edges<f32>, keyboard: f32) -> Layout {
    let (w, h) = size;
    let full = h + keyboard;
    let on = w * zoom < DESKTOP.0 || full * zoom < DESKTOP.1;
    Layout { on, upright: on && full > w, tight: on && h < TIGHT_H, typing: keyboard > 0., w, h, safe }
}

/// Reads the window's layout for the frame about to be laid out.
pub fn begin(window: &mut Window, cx: &App) -> Layout {
    let (size, zoom, insets) = (window.viewport_size(), window.ui_zoom(), window.insets());
    #[cfg(test)]
    let insets = INSETS.with_borrow(|i| i.clone()).unwrap_or(insets);
    #[cfg(feature = "shot")]
    let insets = crate::shot::insets().unwrap_or(insets);
    let own = |v: Pixels| v / px(1.) / zoom;
    let safe = Edges {
        top: own(insets.safe_area.top),
        right: own(insets.safe_area.right),
        bottom: own(insets.safe_area.bottom),
        left: own(insets.safe_area.left),
    };
    let now = layout((size.width / px(1.), size.height / px(1.)), zoom, safe, own(insets.ime.bottom));
    let reach = if now.on || super::for_fingers(cx) || window.last_input_was_touch() { TARGET } else { 0. };
    window.set_press_reach(px(reach));
    NOW.set(now);
    let field = window.focused(cx).filter(|_| now.typing).map(|f| (f.downgrade(), now.h.round() as i32));
    if FIELD.with_borrow(|was| *was != field) {
        if field.is_some() {
            window.reveal_focus();
        }
        FIELD.set(field);
    }
    now
}

pub fn now() -> Layout {
    NOW.get()
}

pub fn on() -> bool {
    NOW.get().on
}

/// The height of a row or button drawn `desktop` high, a finger's in the compact shell.
pub fn press(desktop: f32) -> f32 {
    if on() {
        desktop.max(TARGET)
    } else {
        desktop
    }
}

/// Keeps a menu or popover inside the window, scrolling what does not fit.
pub fn fit<E: gpui::Styled + gpui::StatefulInteractiveElement>(card: E) -> E {
    let now = now();
    if !now.on {
        return card;
    }
    let room = now.h - now.safe.top - now.safe.bottom - 2. * crate::theme::S_2;
    card.max_h(px(room)).max_w(px(now.w - now.safe.left - now.safe.right - 2. * crate::theme::S_2)).overflow_y_scroll()
}

/// Keeps what a scrim centers off the window's edges in the compact shell.
pub fn scrim<E: gpui::Styled>(el: E, base: f32) -> E {
    if !on() {
        return el;
    }
    let m = margin(base);
    el.pt(m.top).pr(m.right).pb(m.bottom).pl(m.left)
}

/// How far a popup stays off the window's edges, the system bars and a cutout counted in.
pub fn margin(base: f32) -> Edges<Pixels> {
    let s = now().safe;
    Edges { top: px(base + s.top), right: px(base + s.right), bottom: px(base + s.bottom), left: px(base + s.left) }
}

/// The width of a card drawn `desktop` wide, the sheet's in the compact shell.
pub fn card_w(desktop: f32) -> f32 {
    let now = now();
    match (now.on, now.upright) {
        (false, _) => desktop,
        (true, false) => SHEET_W,
        (true, true) => now.w - now.safe.left - now.safe.right - 2. * crate::theme::S_2,
    }
}
