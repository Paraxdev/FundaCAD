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
}

thread_local! {
    static LAST: Cell<PointerKind> = const { Cell::new(PointerKind::Mouse) };
    static HELD: Cell<bool> = const { Cell::new(false) };
}

/// A platform says what a press comes from before it sends the press.
pub fn note_pointer(kind: PointerKind) {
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
