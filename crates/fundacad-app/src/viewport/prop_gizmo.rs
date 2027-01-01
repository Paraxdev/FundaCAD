//! The selected prop in the viewport: picked with a click in Render, slid, turned and sized by the handles of Move.

#[cfg(test)]
#[path = "prop_gizmo_tests.rs"]
mod tests;

use glam::{Vec2, Vec3};
use gpui::{AnyElement, App, Context, Modifiers, MouseButton, MouseMoveEvent, Pixels, Point, Window};

use super::gizmo::{self, freeform, sketch, Handle};
use super::props::Prop;
use super::renderer::Selected;
use super::Viewport;
use crate::i18n::t;

#[derive(Default)]
pub(super) struct PropPick {
    pub(super) id: Option<String>,
    drag: Option<Held>,
    hover: Option<Handle>,
}

struct Held {
    hand: freeform::Drag,
    /// The prop as it was at the press.
    from: Prop,
}

impl Viewport {
    pub fn selected_prop(&self) -> Option<&str> {
        self.prop.id.as_deref()
    }

    /// Selects a prop and drops any picked bodies and the light, or clears the prop's selection with None.
    pub fn select_prop(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        if self.prop.id == id {
            return;
        }
        if id.is_some() {
            self.picking.selection.picks.clear();
            self.light = None;
        }
        self.prop = PropPick { id, ..Default::default() };
        self.picking.revision += 1;
        cx.notify();
    }

    pub(super) fn prop_dragging(&self) -> bool {
        self.prop.drag.is_some()
    }

    /// The prop the handles stand at: the selected one while it is on screen and nothing else takes the pointer.
    fn prop_shown(&self) -> Option<&Prop> {
        let id = self.prop.id.as_deref().filter(|_| self.tool.is_none() && self.sketch.is_none())?;
        self.win.props.list.iter().map(|d| &d.prop).find(|p| p.id == id)
    }

    /// The selected prop as the renderer tints it.
    pub(super) fn prop_tint(&self) -> Option<Selected> {
        let id = self.prop.id.as_deref()?;
        let i = self.win.props.list.iter().position(|d| d.prop.id == id)?;
        Some((self.scene.bodies.len() + i, None))
    }

    fn prop_shapes(&self) -> Option<Vec<(Handle, Vec<Vec2>)>> {
        let p = self.prop_shown()?;
        self.handle_shapes(p.position.as_vec3(), p.extent(), false)
    }

    fn prop_handle_at(&self, position: Point<Pixels>) -> Option<Handle> {
        gizmo::hit(&self.prop_shapes()?, sketch::flat(position), 1.0)
    }

    pub(super) fn prop_press(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some(handle) = self.prop_handle_at(position) else { return false };
        let Some(from) = self.prop_shown().cloned() else { return false };
        let about = (from.position, from.position, from.extent());
        let Some(hand) = self.grab_about(handle, position, None, about) else { return false };
        self.undo.close();
        self.prop.drag = Some(Held { hand, from });
        cx.notify();
        true
    }

    pub(super) fn prop_move(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        if self.prop.drag.is_none() {
            let over = e.pressed_button.is_none().then(|| self.prop_handle_at(e.position)).flatten();
            if self.prop.hover != over {
                self.prop.hover = over;
                cx.notify();
            }
            return over.is_some();
        }
        if e.pressed_button != Some(MouseButton::Left) {
            self.prop_release(cx);
            return false;
        }
        self.prop_drag_to(e.position, &e.modifiers, cx);
        true
    }

    fn prop_drag_to(&mut self, position: Point<Pixels>, mods: &Modifiers, cx: &mut Context<Self>) {
        let Some(held) = &self.prop.drag else { return };
        let Some(hand) = self.freeform_dragged(&held.hand, position, mods) else { return };
        let to = held.from.posed(hand.pose.shift, hand.pose.turn, hand.pose.factor);
        let key = Some(format!("prop:{}:drag", to.id));
        if let Some(held) = &mut self.prop.drag {
            held.hand = hand;
        }
        self.edit_prop(key, to, t("prop.move"), cx);
        cx.notify();
    }

    pub(super) fn prop_release(&mut self, cx: &mut Context<Self>) -> bool {
        let dragged = self.prop.drag.take().is_some();
        if dragged {
            self.undo.close();
            cx.notify();
        }
        dragged
    }

    /// Esc puts a prop held by a handle back.
    pub(super) fn prop_escape(&mut self, cx: &mut Context<Self>) -> bool {
        let held = self.prop.drag.take().is_some();
        if held {
            self.revert_step("prop:", cx);
            cx.notify();
        }
        held
    }

    /// Selects the prop under `position`, false when the model or nothing is nearer there.
    pub(super) fn prop_click(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        if self.win.props.is_empty() || self.tool.is_some() || self.arm().is_some() {
            return false;
        }
        let (origin, dir): (Vec3, Vec3) = self.ray_at(position);
        let Some(i) = self.prop_on_ray(origin, dir) else { return false };
        let id = self.win.props.list[i].prop.id.clone();
        self.select_prop(Some(id), cx);
        true
    }

    pub(super) fn paint_prop_gizmo(&self, window: &mut Window) {
        let Some(shapes) = self.prop_shapes() else { return };
        let held = self.prop.drag.as_ref().map(|d| d.hand.handle);
        sketch::paint_handles(&shapes, self.prop.hover, held, window);
    }

    pub(super) fn prop_gizmo_layer(&self, cx: &App) -> Option<AnyElement> {
        self.readout_of(&self.prop.drag.as_ref()?.hand, cx)
    }
}

impl Prop {
    /// How long it is along each of the world's axes, as its size handles pull it.
    fn extent(&self) -> glam::DVec3 {
        glam::DVec3::from_array([0, 1, 2].map(|k| self.size[self.axis_along(k)]))
    }
}
