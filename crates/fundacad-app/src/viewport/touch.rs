//! A finger on the view: it drags as the left button does, and orbits where a mouse would draw a selection box. Two
//! fingers pan and pinch through the scroll and pinch events, three orbit through a scroll with Shift.

#[cfg(test)]
#[path = "touch_tests.rs"]
mod tests;

use gpui::{
    App, Context, DispatchPhase, Entity, Hitbox, MouseButton, MouseMoveEvent, Pixels, Point, TouchPhase, Window,
};

use super::{Nav, Viewport};
use crate::sketch::snap::Snap;
use crate::sketch::Tool;

/// A finger that lifts or is cut short this near its start drew nothing.
const DREW_PX: f32 = 12.;

/// A finger that draws in a sketch, the point it is on taken when it lifts.
pub(super) struct Drawing {
    /// Its press was the shape's first point.
    started: bool,
    cursor: Option<Snap>,
    /// What it draws with and on, a tool switched or Back pressed meanwhile ended that.
    with: (Tool, usize),
}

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
            TouchPhase::Moved => {
                if view.update(cx, |v, _| v.finger_yields()) {
                    window.prevent_default();
                }
            }
            TouchPhase::Ended | TouchPhase::Cancelled => view.update(cx, |v, cx| {
                v.touched = None;
                if e.phase == TouchPhase::Cancelled {
                    v.sketch_box_drop();
                }
                v.sketch_box_end();
                v.finger_drew(e, cx);
                cx.notify();
            }),
            _ => {}
        }
    });
}

impl Viewport {
    /// The eraser can only remove the one entity under its tip, never the existing selection or a pattern.
    pub(super) fn erase_at(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(editor) = self.sketch.as_ref().filter(|e| e.pattern.is_none()) else { return };
        let Some(point) = self.sketch_point(at) else { return };
        let Some(id) = editor.pick_at(point, crate::sketch::snap::PIXEL_TOL / self.px_per_mm()) else { return };
        self.sketch_do(cx, |e| {
            e.select_click(Some(id), false);
            e.delete_shapes()
        });
    }

    fn finger_yields(&mut self) -> bool {
        let orbits = self.nav.as_ref().is_some_and(|d| d.button == MouseButton::Left);
        self.touched.is_some() && (orbits || self.sketch_ui.drawing.is_some() || self.sketch_ui.boxing.is_some())
    }

    /// Whether the press at `at` is a finger on nothing in a sketch, which turns the view as it does outside one.
    pub(super) fn finger_turns(&mut self, at: Point<Pixels>) -> bool {
        let turns = self.touched == Some(at) && !self.sketch_locked();
        if turns {
            self.sketch_ui.left_down = false;
            self.nav_press(Nav::Orbit, at, MouseButton::Left);
        }
        turns
    }

    pub(super) fn touch_orbit(&mut self, at: Point<Pixels>, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        self.nav_press(Nav::Orbit, at, MouseButton::Left);
        super::display::set_orbiting(self.orbiting());
        self.nav_move(event, cx);
    }

    /// Whether the press at `at`, on `p` in the sketch, is a finger that drags out a shape.
    pub(super) fn finger_draws(&mut self, at: Point<Pixels>, p: glam::DVec2, cx: &mut Context<Self>) -> bool {
        let ppm = self.px_per_mm();
        let Some(e) = self.sketch.as_mut().filter(|e| self.touched == Some(at) && e.tool.draws()) else { return false };
        let cursor = e.cursor.clone();
        let started = e.clicks.is_empty() && e.tool != Tool::Point;
        if started {
            e.click_with(p, ppm, false);
        } else {
            e.hover(p, ppm);
        }
        let with = (e.tool, e.clicks.len());
        self.sketch_ui.drawing = Some(Drawing { started, cursor, with });
        cx.notify();
        true
    }

    fn finger_drew(&mut self, drag: &gpui::TouchDragEvent, cx: &mut Context<Self>) {
        let Some(was) = self.sketch_ui.drawing.take() else { return };
        if self.sketch.as_ref().is_none_or(|e| (e.tool, e.clicks.len()) != was.with) {
            return;
        }
        let d = drag.position - drag.start_position;
        let near = d.x.as_f32().hypot(d.y.as_f32()) < DREW_PX;
        if drag.phase == TouchPhase::Ended {
            if !(near && was.started) {
                self.sketch_do(cx, |e| e.place_shown());
            }
        } else if let Some(e) = self.sketch.as_mut().filter(|_| near) {
            if was.started {
                e.clicks.clear();
            }
            e.cursor = was.cursor;
            e.track_dims();
            cx.notify();
        }
    }

    pub fn value_tapped(&mut self, cx: &mut Context<Self>) {
        self.win.value_tap = true;
        cx.notify();
    }

    /// Values typed in the view come as keys, with no text field for the system to bring its keyboard up for. Drawing
    /// opens such values all the time, so only a tap on one asks for the keyboard, which then stays until they close.
    pub(super) fn sync_touch_keyboard(&mut self, window: &Window) {
        let tapped = std::mem::take(&mut self.win.value_tap);
        let open = self.sketch_typing()
            || self.blend_typing()
            || self.sketch_readout().is_some()
            || self.edge_readout().is_some()
            || self.section_readout().is_some();
        let want = open && !gpui::virtual_keyboard_held() && (tapped || self.win.keyboard);
        let was = std::mem::replace(&mut self.win.keyboard, want);
        if want && tapped {
            window.request_virtual_keyboard();
        } else if was && !want {
            window.dismiss_virtual_keyboard();
        }
    }
}
