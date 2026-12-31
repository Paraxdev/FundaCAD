//! When the on screen keyboard shows: while a field has the focus, or the app asked for it.

#[cfg(test)]
#[path = "keyboard_tests.rs"]
mod tests;

#[derive(Default)]
pub(crate) struct Keyboard {
    shown: bool,
    asked: bool,
    /// It was asked for just now, which brings back one the user closed.
    again: bool,
    /// The app gave the focus to a field on its own, so the keyboard waits until it is asked for.
    quiet: bool,
    /// A field has had the focus since.
    met: bool,
    /// What it covers since a finger came down, which moves nothing from under that finger.
    late: Option<i32>,
}

/// The field the input method composes for. It keeps its unfinished text until it is told that another one has the focus.
#[derive(Default)]
pub(crate) struct Composing<F> {
    field: Option<F>,
}

impl<F: PartialEq> Composing<F> {
    /// Whether the input method has to start over.
    pub(crate) fn moves_to(&mut self, field: Option<F>) -> bool {
        let moved = field.is_some() && field != self.field;
        self.field = field;
        moved
    }
}

impl Keyboard {
    pub(crate) fn ask(&mut self) {
        (self.asked, self.again, self.quiet) = (true, true, false);
    }

    /// Takes back what was asked for. With nothing asked for, the field that has or gets the focus stays without it.
    pub(crate) fn rest(&mut self) {
        if !std::mem::take(&mut self.asked) {
            (self.quiet, self.met) = (true, false);
        }
    }

    /// What the app is laid out above once the keyboard covers `bottom`, `None` to wait for `lifted`.
    pub(crate) fn covers(&mut self, bottom: i32, touching: bool) -> Option<i32> {
        self.late = touching.then_some(bottom);
        (!touching).then_some(bottom)
    }

    pub(crate) fn lifted(&mut self) -> Option<i32> {
        self.late.take()
    }

    /// Whether to show or hide it now, `None` to leave it. `field` is whether one has the focus, `up` whether the
    /// keyboard covers part of the window.
    pub(crate) fn sync(&mut self, field: bool, up: bool) -> Option<bool> {
        if field {
            self.met = true;
        } else if std::mem::take(&mut self.met) {
            (self.asked, self.quiet) = (false, false);
        }
        let wanted = self.asked || field && !self.quiet;
        let again = std::mem::take(&mut self.again) && wanted && !up;
        (wanted != std::mem::replace(&mut self.shown, wanted) || again).then_some(wanted)
    }
}
