//! A finger on the view: it drags as the left button does, and orbits where a mouse would draw a selection box. Two
//! fingers pan and pinch through the scroll and pinch events.

#[cfg(test)]
#[path = "touch_tests.rs"]
mod tests;

use gpui::{
    App, Context, DispatchPhase, Entity, Hitbox, MouseButton, MouseMoveEvent, Pixels, Point, TouchPhase, Window,
};

use super::{Nav, Viewport};

/// Takes a finger's drag before it becomes a scroll. The press it turns into comes right after.
pub(super) fn claim(view: Entity<Viewport>, hitbox: Hitbox, window: &mut Window) {
    window.on_mouse_event(move |e: &gpui::TouchDragEvent, phase, window: &mut Window, cx: &mut App| {
        if phase != DispatchPhase::Bubble {
            return;
        }
        match e.phase {
            // Note: is_hovered says no after a key until the mouse moves, and a finger sends no move before this.
            TouchPhase::Started if hitbox.is_hovered_at(e.start_position, window) => {
                window.prevent_default();
                view.update(cx, |v, _| v.touched = Some(e.start_position));
            }
            // Says whether a second finger may take over: from an orbit, not from what a tool drags.
            TouchPhase::Moved if view.read(cx).finger_orbits() => window.prevent_default(),
            TouchPhase::Ended | TouchPhase::Cancelled => view.update(cx, |v, _| v.touched = None),
            _ => {}
        }
    });
}

impl Viewport {
    fn finger_orbits(&self) -> bool {
        self.touched.is_some() && self.nav.as_ref().is_some_and(|d| d.button == MouseButton::Left)
    }

    pub(super) fn touch_orbit(&mut self, at: Point<Pixels>, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        self.nav_press(Nav::Orbit, at, MouseButton::Left);
        super::display::set_orbiting(self.orbiting());
        self.nav_move(event, cx);
    }

    /// Sizes typed in the view come as keys, with no text field for the system to bring its keyboard up for.
    pub(super) fn sync_touch_keyboard(&mut self, window: &Window) {
        let typing = self.typing();
        if cfg!(target_os = "android") && typing != self.win.keyboard {
            self.win.keyboard = typing;
            if typing {
                window.request_virtual_keyboard();
            } else {
                window.dismiss_virtual_keyboard();
            }
        }
    }
}
