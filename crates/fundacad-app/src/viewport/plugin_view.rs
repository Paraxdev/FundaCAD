//! A plugin's own hand in the view: its presses, moves and releases ahead of the view's, what it paints over the
//! model and the labels it lays on top, with what it needs of the camera in window pixels.

use std::rc::Rc;

use glam::Vec3;
use gpui::{AnyElement, Context, Keystroke, Pixels, Point, Window};

use super::Viewport;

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
    fn layer(&self, v: &Viewport) -> Option<AnyElement>;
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
}

impl Viewport {
    pub fn add_hook(&mut self, hook: Rc<dyn ViewHook>) {
        self.hooks.push(hook);
    }

    pub(super) fn hook_pointer(&mut self, e: Pointer, at: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let hooks = self.hooks.clone();
        hooks.iter().any(|h| h.pointer(e, at, self, cx))
    }

    /// A double click or Edit on a History step a plugin's tool edits, true when one opened it.
    pub fn open_hook_step(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let hooks = self.hooks.clone();
        hooks.iter().any(|h| h.open_step(id, self, cx))
    }

    pub(super) fn hook_popups(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let hooks = self.hooks.clone();
        hooks.iter().filter_map(|h| h.popup(self, window, cx)).collect()
    }

    pub(super) fn hook_key(&mut self, ks: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let hooks = self.hooks.clone();
        hooks.iter().any(|h| h.key(ks, self, window, cx))
    }

    pub(super) fn hook_finishing(&mut self, cx: &mut Context<Self>) {
        let hooks = self.hooks.clone();
        for h in &hooks {
            h.finishing(self, cx);
        }
    }

    pub(super) fn hook_escape(&mut self, cx: &mut Context<Self>) -> bool {
        let hooks = self.hooks.clone();
        hooks.iter().any(|h| h.escape(self, cx))
    }

    pub(super) fn paint_hooks(&self, window: &mut Window) {
        for h in &self.hooks {
            h.paint(self, window);
        }
    }

    pub(super) fn hook_layers(&self, _cx: &Context<Self>) -> Vec<AnyElement> {
        self.hooks.iter().filter_map(|h| h.layer(self)).collect()
    }

    pub fn ray_through(&self, at: Point<Pixels>) -> (Vec3, Vec3) {
        self.ray_at(at)
    }

    /// The nearest point of a shown body under `at`.
    pub fn surface_point(&self, at: Point<Pixels>) -> Option<Vec3> {
        let (origin, dir) = self.ray_at(at);
        self.pick_ray(origin, dir).map(|h| h.point)
    }

    /// The shown body under `at`: the point, its normal and the body's id.
    pub fn surface_hit(&self, at: Point<Pixels>) -> Option<(Vec3, Vec3, String)> {
        let (origin, dir) = self.ray_at(at);
        let h = self.pick_ray(origin, dir)?;
        Some((h.point, h.normal, self.scene.bodies.get(h.body)?.source.id.clone()))
    }

    pub fn window_point(&self, p: Vec3) -> Option<Point<Pixels>> {
        self.to_screen(p)
    }

    /// What a plugin projects with: clip from world, the view's size in pixels, the eye and the orbit target.
    pub fn view_camera(&self) -> crate::plugins::view_hook::ViewCamera {
        let b = self.bounds;
        let (w, h) = (b.size.width.as_f32().max(1.0), b.size.height.as_f32().max(1.0));
        crate::plugins::view_hook::ViewCamera {
            clip: (self.camera.projection(w / h) * self.camera.view()).to_cols_array(),
            size: [w, h],
            eye: self.camera.eye(),
            target: self.camera.target,
        }
    }

    pub fn view_origin(&self) -> Point<Pixels> {
        self.bounds.origin
    }

    /// World length of one pixel at the depth of `p`, in either projection.
    pub fn world_per_px_at(&self, p: Vec3) -> f32 {
        let right = self.camera.view().row(0).truncate();
        let s = self.screen();
        match (s(p), s(p + right)) {
            (Some(a), Some(b)) if a.distance(b) > 1e-6 => 1. / a.distance(b),
            _ => self.camera.per_pixel(self.bounds.size.height.as_f32()),
        }
    }

    pub fn look_dir(&self) -> Vec3 {
        (self.camera.target - self.camera.eye()).normalize_or_zero()
    }

    pub fn orbit_target(&self) -> Vec3 {
        self.camera.target
    }
}
