//! A mouse, a touchpad or a hovering pen, as GPUI's mouse events.

#[cfg(test)]
#[path = "mouse_tests.rs"]
mod tests;

use std::time::Duration;

use gpui::{
    Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point,
    ScrollDelta, ScrollEvent, fingers::Clicks, point,
};

use crate::touchpad::Gesture;

/// Android's button bits, in the order they are pressed and released here.
const BUTTONS: [(u32, MouseButton); 3] = [(1, MouseButton::Left), (2, MouseButton::Right), (4, MouseButton::Middle)];

/// Pointer changes identify the contact that changed, which may be a hand beside the pen.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) enum TipMotion {
    Down { changed: usize, buttons: u32 },
    Up { changed: usize },
    Move,
    Cancel,
}

/// What the fingers of a touchpad do that press no button.
#[derive(Clone, Copy)]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) enum PadMotion {
    Down,
    Move,
    Up,
    Cancel,
}

#[derive(Default)]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) struct Mouse {
    pad: Option<Gesture>,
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

    pub(crate) fn tip(
        &mut self,
        index: usize,
        at: Point<Pixels>,
        action: TipMotion,
        modifiers: Modifiers,
        now: Duration,
    ) -> Vec<PlatformInput> {
        let buttons = match action {
            TipMotion::Down { changed, .. } | TipMotion::Up { changed } if changed != index => return Vec::new(),
            TipMotion::Down { buttons, .. } => {
                if buttons & 0x60 != 0 {
                    2
                } else {
                    1
                }
            }
            TipMotion::Up { .. } | TipMotion::Cancel => 0,
            // A stylus reports barrel switches in button_state, not whether its tip is down.
            TipMotion::Move => self.held,
        };
        self.at(at, buttons, modifiers, now)
    }

    pub(crate) fn on_pad(&self) -> bool {
        self.pad.is_some()
    }

    /// `fingers` are all that are down, none of which pressed a button.
    pub(crate) fn pad(
        &mut self,
        motion: PadMotion,
        fingers: &[Point<Pixels>],
        modifiers: Modifiers,
        now: Duration,
    ) -> Vec<PlatformInput> {
        match motion {
            PadMotion::Down => {
                let Some(at) = fingers.first() else { return Vec::new() };
                self.pad = Some(Gesture::new(*at));
                self.at(*at, 0, modifiers, now)
            }
            PadMotion::Move => self.pad.as_mut().map(|pad| pad.moved(fingers, modifiers)).unwrap_or_default(),
            PadMotion::Up | PadMotion::Cancel => {
                let Some(pad) = self.pad.take() else { return Vec::new() };
                if matches!(motion, PadMotion::Up) && pad.tapped() {
                    let mut click = self.at(pad.at(), 1, modifiers, now);
                    click.extend(self.at(pad.at(), 0, modifiers, now));
                    return click;
                }
                pad.end(modifiers)
            }
        }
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

    pub(crate) fn left(&self, modifiers: Modifiers) -> PlatformInput {
        gpui::fingers::exit(modifiers)
    }

    pub(crate) fn held(&self) -> bool {
        self.held != 0
    }
}
