//! A plugin's own hand in the view: its presses, moves and releases ahead of the view's, what it paints over the
//! model and the labels it lays on top, with what it needs of the camera in window pixels.

use std::rc::Rc;

use glam::Vec3;
use gpui::{AnyElement, Context, Keystroke, Pixels, Point, Window};

use super::Viewport;
use crate::theme::{ActiveTheme as _, Theme};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pointer {
    Down { shift: bool, alt: bool },
    Move { shift: bool },
    Up,
}

pub trait ViewHook {
    /// True when the left button's press, move or release is the hook's, which keeps it from the view.
    fn pointer(&self, e: Pointer, at: Point<Pixels>, v: &mut Viewport, cx: &mut Context<Viewport>) -> bool;
    fn paint(&self, v: &Viewport, window: &mut Window);
    /// Elements over the view, placed in the view's own pixels.
    fn layer(&self, v: &Viewport, t: &Theme) -> Option<AnyElement>;
    /// Reopens the History step `id` in the hook's tool, true when the step was the hook's to open.
    fn open_step(&self, _id: &str, _v: &mut Viewport, _cx: &mut Context<Viewport>) -> bool {
        false
    }
    /// A floating element of the hook's that takes typing, made with the window its fields focus in.
    fn popup(&self, _v: &mut Viewport, _window: &mut Window, _cx: &mut Context<Viewport>) -> Option<AnyElement> {
        None
    }
    /// A key the view sees, true when it was the hook's.
    fn key(&self, _ks: &Keystroke, _v: &mut Viewport, _window: &mut Window, _cx: &mut Context<Viewport>) -> bool {
        false
    }
    /// OK or Cancel is about to end the running tool: a held edit goes in first.
    fn finishing(&self, _v: &mut Viewport, _cx: &mut Context<Viewport>) {}
    /// Esc, true when the hook had something of its own to cancel.
    fn escape(&self, _v: &mut Viewport, _cx: &mut Context<Viewport>) -> bool {
        false
    }
    /// Delete or Backspace, true when the hook removed something of its own.
    fn delete(&self, _v: &mut Viewport, _cx: &mut Context<Viewport>) -> bool {
        false
    }
}

impl Viewport {
    pub fn add_hook(&mut self, hook: Rc<dyn ViewHook>) {
        self.win.hooks.push(hook);
    }

    pub(super) fn hook_pointer(&mut self, e: Pointer, at: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let hooks = self.win.hooks.clone();
        hooks.iter().any(|h| h.pointer(e, at, self, cx))
    }

    /// A double click or Edit on a History step a plugin's tool edits, true when one opened it.
    pub fn open_hook_step(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let hooks = self.win.hooks.clone();
        hooks.iter().any(|h| h.open_step(id, self, cx))
    }

    pub(super) fn hook_popups(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let hooks = self.win.hooks.clone();
        hooks.iter().filter_map(|h| h.popup(self, window, cx)).collect()
    }

    pub(super) fn hook_key(&mut self, ks: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let hooks = self.win.hooks.clone();
        hooks.iter().any(|h| h.key(ks, self, window, cx))
    }

    pub(super) fn hook_finishing(&mut self, cx: &mut Context<Self>) {
        let hooks = self.win.hooks.clone();
        for h in &hooks {
            h.finishing(self, cx);
        }
    }

    pub(super) fn hook_escape(&mut self, cx: &mut Context<Self>) -> bool {
        let hooks = self.win.hooks.clone();
        hooks.iter().any(|h| h.escape(self, cx))
    }

    pub(crate) fn hook_delete(&mut self, cx: &mut Context<Self>) -> bool {
        let hooks = self.win.hooks.clone();
        hooks.iter().any(|h| h.delete(self, cx))
    }

    pub(super) fn paint_hooks(&self, window: &mut Window) {
        for h in &self.win.hooks {
            h.paint(self, window);
        }
    }

    pub(super) fn hook_layers(&self, cx: &Context<Self>) -> Vec<AnyElement> {
        self.win.hooks.iter().filter_map(|h| h.layer(self, cx.theme())).collect()
    }

    pub fn ray_through(&self, at: Point<Pixels>) -> (Vec3, Vec3) {
        self.ray_at(at)
    }

    /// The shown body under `at`: the point where the model has it, its normal and the body's id.
    pub fn surface_hit(&self, at: Point<Pixels>) -> Option<(Vec3, Vec3, String)> {
        let (origin, dir) = self.ray_at(at);
        let h = self.pick_ray(origin, dir)?;
        Some((h.point - self.apart_of(h.body), h.normal, self.scene.bodies.get(h.body)?.source.id.clone()))
    }

    pub fn window_point(&self, p: Vec3) -> Option<Point<Pixels>> {
        self.to_screen(p)
    }

    /// The view's left edge in window pixels, where a value popup may flip to.
    pub fn view_left(&self) -> f32 {
        self.win.bounds.origin.x.as_f32()
    }

    /// What a plugin projects with: clip from world, the view's size in pixels, the eye and the orbit target.
    pub fn view_camera(&self) -> crate::plugins::view_hook::ViewCamera {
        let b = self.win.bounds;
        let (w, h) = (b.size.width.as_f32().max(1.0), b.size.height.as_f32().max(1.0));
        crate::plugins::view_hook::ViewCamera {
            clip: (self.win.camera.projection(w / h) * self.win.camera.view()).to_cols_array(),
            size: [w, h],
            eye: self.win.camera.eye(),
            target: self.win.camera.target,
        }
    }

    pub fn view_origin(&self) -> Point<Pixels> {
        self.win.bounds.origin
    }
}
