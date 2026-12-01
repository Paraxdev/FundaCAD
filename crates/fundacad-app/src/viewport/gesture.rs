//! The radial menu's mouse trigger, FundaCAD 1's "gesture" pointer binding: a right press with the trigger's
//! modifiers held that travels opens the ring at the press point, and the release picks. A still press stays the
//! right click menu, a right drag without the modifiers stays an orbit. The middle button can hold it too.

use gpui::*;

use super::{Nav, Viewport};
use crate::plugins::navigation::table::Does;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CanvasGesture {
    Start(Point<Pixels>),
    /// The button came up here before the ring took the pointer.
    Release(Point<Pixels>),
}

impl EventEmitter<CanvasGesture> for Viewport {}

impl Viewport {
    /// A right, middle or Alt left press, as the Mouse and keys table reads it. True when it took the press, an
    /// orbit, pan, zoom or the radial trigger, so the left button must not also pick. A second button during a drag
    /// changes nothing, as in FundaCAD 1.
    pub(super) fn nav_down(&mut self, button: MouseButton, e: &MouseDownEvent) -> bool {
        if self.nav.is_some() || self.right.gesture_held() {
            return button != MouseButton::Left;
        }
        let does = crate::plugins::navigation::press(button, &e.modifiers);
        match does {
            Some(Does::Gesture) => self.right.down_gesture(e.position, button),
            _ if button == MouseButton::Right => self.right.down(e.position),
            _ => {}
        }
        let kind = match does {
            None | Some(Does::Gesture) => return does.is_some(),
            Some(Does::Orbit) => Nav::Orbit,
            Some(Does::Pan) => Nav::Pan,
            Some(Does::Zoom) => Nav::Zoom,
        };
        self.nav_press(kind, e.position, button);
        true
    }

    /// Takes the move while a trigger press is held.
    pub(super) fn gesture_move(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        if !self.right.gesture_held() {
            return false;
        }
        if !matches!(e.pressed_button, Some(MouseButton::Right | MouseButton::Middle)) {
            self.right = Default::default();
            return false;
        }
        if let Some(from) = self.right.gesture_start(e.position) {
            cx.emit(CanvasGesture::Start(from));
        }
        true
    }

    pub(super) fn gesture_up(&mut self, button: MouseButton, at: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let ended = self.right.gesture_up(button);
        if ended {
            cx.emit(CanvasGesture::Release(at));
        }
        ended
    }
}
