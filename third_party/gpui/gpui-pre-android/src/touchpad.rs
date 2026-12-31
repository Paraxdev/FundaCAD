//! Two fingers on a touchpad. The system reports them as fingers of a mouse that press no button: one that starts at the
//! pointer and moves along for a swipe, two that part for a pinch.

#[cfg(test)]
#[path = "touchpad_tests.rs"]
mod tests;

use gpui::{
    Modifiers, PinchEvent, Pixels, PlatformInput, Point, ScrollDelta, ScrollEvent, TouchPhase,
    fingers::{SLOP, length},
    point, px,
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Doing {
    /// It may still be a tap, which some touchpads report without a button too.
    Waiting,
    Swiping(Point<Pixels>),
    Pinching(f32),
    /// More fingers than two, which the system keeps for itself.
    Nothing,
}

pub(crate) struct Gesture {
    at: Point<Pixels>,
    doing: Doing,
}

impl Gesture {
    pub(crate) fn new(at: Point<Pixels>) -> Self {
        Self { at, doing: Doing::Waiting }
    }

    /// Where the pointer stays while the fingers move.
    pub(crate) fn at(&self) -> Point<Pixels> {
        self.at
    }

    fn scroll(&self, touch_phase: TouchPhase, delta: Point<Pixels>, modifiers: Modifiers) -> PlatformInput {
        let delta = ScrollDelta::Pixels(delta);
        PlatformInput::Scroll(ScrollEvent { position: self.at, delta, modifiers, touch_phase, ..Default::default() })
    }

    fn pinch(&self, phase: TouchPhase, delta: f32, modifiers: Modifiers) -> PlatformInput {
        PlatformInput::Pinch(PinchEvent { position: self.at, delta, modifiers, phase })
    }

    pub(crate) fn moved(&mut self, fingers: &[Point<Pixels>], modifiers: Modifiers) -> Vec<PlatformInput> {
        match (self.doing, fingers) {
            (Doing::Waiting, [finger]) if length(*finger - self.at) > SLOP => {
                self.doing = Doing::Swiping(*finger);
                vec![
                    self.scroll(TouchPhase::Started, Point::default(), modifiers),
                    self.scroll(TouchPhase::Moved, *finger - self.at, modifiers),
                ]
            }
            (Doing::Swiping(last), [finger]) if *finger != last => {
                self.doing = Doing::Swiping(*finger);
                vec![self.scroll(TouchPhase::Moved, *finger - last, modifiers)]
            }
            (Doing::Waiting, [a, b]) => {
                self.doing = Doing::Pinching(length(*b - *a));
                vec![self.pinch(TouchPhase::Started, 0., modifiers)]
            }
            (Doing::Pinching(last), [a, b]) => {
                let spread = length(*b - *a);
                if spread <= 1. || last <= 1. || spread == last {
                    return Vec::new();
                }
                self.doing = Doing::Pinching(spread);
                vec![self.pinch(TouchPhase::Moved, spread / last - 1., modifiers)]
            }
            (_, [_, _, _, ..]) => {
                let end = self.end(modifiers);
                self.doing = Doing::Nothing;
                end
            }
            _ => Vec::new(),
        }
    }

    pub(crate) fn tapped(&self) -> bool {
        self.doing == Doing::Waiting
    }

    pub(crate) fn end(&self, modifiers: Modifiers) -> Vec<PlatformInput> {
        match self.doing {
            Doing::Swiping(_) => vec![self.scroll(TouchPhase::Ended, point(px(0.), px(0.)), modifiers)],
            Doing::Pinching(_) => vec![self.pinch(TouchPhase::Ended, 0., modifiers)],
            Doing::Waiting | Doing::Nothing => Vec::new(),
        }
    }
}
