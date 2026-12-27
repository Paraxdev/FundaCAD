// Modified by FundaCAD: new, what pressed last and whether the virtual keyboard is held back.

use std::cell::Cell;

/// What the last press came from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointerKind {
    /// A mouse or a touchpad.
    #[default]
    Mouse,
    /// A finger.
    Touch,
    /// A pen.
    Pen,
    /// A stylus turned over to its eraser end.
    Eraser,
}

thread_local! {
    static PEN_AT: Cell<Option<std::time::Instant>> = const { Cell::new(None) };
    static LAST: Cell<PointerKind> = const { Cell::new(PointerKind::Mouse) };
    static HELD: Cell<bool> = const { Cell::new(false) };
}

/// A platform says what a press comes from before it sends the press.
pub fn note_pointer(kind: PointerKind) {
    if matches!(kind, PointerKind::Pen | PointerKind::Eraser) {
        PEN_AT.set(Some(std::time::Instant::now()));
    }
    LAST.set(kind);
}

/// What the last press came from.
pub fn last_pointer() -> PointerKind {
    LAST.get()
}

/// Keeps the virtual keyboard shut while the app shows keys of its own.
pub fn hold_virtual_keyboard(hold: bool) {
    HELD.set(hold);
}

/// Whether the app keeps the virtual keyboard shut.
pub fn virtual_keyboard_held() -> bool {
    HELD.get()
}

/// A hand following a stylus can move the view without changing what the pen drew.
pub fn recent_pen() -> bool {
    PEN_AT.get().is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(5))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_finger_does_not_forget_the_pen_until_it_has_been_away() {
        note_pointer(PointerKind::Pen);
        note_pointer(PointerKind::Touch);
        assert!(recent_pen());
        assert_eq!(last_pointer(), PointerKind::Touch);
        PEN_AT.set(std::time::Instant::now().checked_sub(std::time::Duration::from_secs(6)));
        assert!(!recent_pen());
    }
}
