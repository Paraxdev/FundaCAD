//! A mouse, a touchpad or a hovering pen, as GPUI's mouse events.

#[cfg(test)]
#[path = "mouse_tests.rs"]
mod tests;

use std::time::Duration;

use gpui::{
    Modifiers, MouseButton, MouseDownEvent, MouseExitEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point,
    ScrollDelta, ScrollEvent, point,
};

use crate::touch::Clicks;

/// Android's button bits, in the order they are pressed and released here.
const BUTTONS: [(u32, MouseButton); 3] = [(1, MouseButton::Left), (2, MouseButton::Right), (4, MouseButton::Middle)];

#[derive(Default)]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) struct Mouse {
    held: u32,
    clicks: Clicks,
    count: usize,
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
impl Mouse {
    /// The pointer is at `at` with `buttons` held. A press and a release show as a change of `buttons`.
    pub(crate) fn at(
        &mut self,
        at: Point<Pixels>,
        buttons: u32,
        modifiers: Modifiers,
        now: Duration,
    ) -> Vec<PlatformInput> {
        let pressed_button = BUTTONS.iter().find(|(bit, _)| self.held & bit != 0).map(|(_, b)| *b);
        let mut out = vec![PlatformInput::MouseMove(MouseMoveEvent { position: at, pressed_button, modifiers })];
        for (bit, button) in BUTTONS {
            let (was, is) = (self.held & bit != 0, buttons & bit != 0);
            if is && !was {
                self.count = self.clicks.next(at, now);
                out.push(PlatformInput::MouseDown(MouseDownEvent {
                    button,
                    position: at,
                    modifiers,
                    click_count: self.count,
                    first_mouse: false,
                }));
            } else if was && !is {
                out.push(PlatformInput::MouseUp(MouseUpEvent {
                    button,
                    position: at,
                    modifiers,
                    click_count: self.count,
                }));
            }
        }
        self.held = buttons;
        out
    }

    // A stylus reports its barrel switches in button_state, not whether its tip is down.
    pub(crate) fn tip_move(&self, at: Point<Pixels>, modifiers: Modifiers) -> Vec<PlatformInput> {
        let pressed_button = BUTTONS.iter().find(|(bit, _)| self.held & bit != 0).map(|(_, b)| *b);
        vec![PlatformInput::MouseMove(MouseMoveEvent { position: at, pressed_button, modifiers })]
    }

    pub(crate) fn wheel(&self, at: Point<Pixels>, x: f32, y: f32, modifiers: Modifiers) -> PlatformInput {
        // Android counts a turn to the right as positive, GPUI the way the content moves.
        PlatformInput::Scroll(ScrollEvent {
            position: at,
            delta: ScrollDelta::Lines(point(-x, y)),
            modifiers,
            ..Default::default()
        })
    }

    pub(crate) fn left(&self, at: Point<Pixels>, modifiers: Modifiers) -> PlatformInput {
        PlatformInput::MouseExited(MouseExitEvent { position: at, pressed_button: None, modifiers })
    }

    pub(crate) fn held(&self) -> bool {
        self.held != 0
    }
}
