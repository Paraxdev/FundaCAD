//! The camera commands of the View menu.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};

use glam::Vec3;
use gpui::Context;

use super::camera::Camera;
use super::Viewport;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Front,
    Back,
    Left,
    Right,
    Top,
    Bottom,
    Iso,
}

impl View {
    /// Yaw and pitch of the eye around the target, Z up, front looking along +Y.
    pub fn angles(self) -> (f32, f32) {
        let top = super::camera::PITCH_LIMIT;
        match self {
            View::Front => (-FRAC_PI_2, 0.),
            View::Back => (FRAC_PI_2, 0.),
            View::Left => (PI, 0.),
            View::Right => (0., 0.),
            View::Top => (-FRAC_PI_2, top),
            View::Bottom => (-FRAC_PI_2, -top),
            View::Iso => (-FRAC_PI_4, (1f32 / 2f32.sqrt()).atan()),
        }
    }

    /// The view cube side and `viewOverrides` key of a named side view.
    pub fn side(self) -> Option<&'static str> {
        Some(match self {
            View::Front => "front",
            View::Back => "back",
            View::Left => "left",
            View::Right => "right",
            View::Top => "top",
            View::Bottom => "bottom",
            View::Iso => return None,
        })
    }

    pub fn of_side(side: &str) -> Option<View> {
        [View::Front, View::Back, View::Left, View::Right, View::Top, View::Bottom]
            .into_iter()
            .find(|v| v.side() == Some(side))
    }
}

impl Viewport {
    pub(super) fn fly_to(&mut self, to: Camera, cx: &mut Context<Self>) {
        let reduce = super::power::snap(cx);
        self.win.motion.fly(&mut self.win.camera, to, reduce);
        self.unsettled = false;
        cx.notify();
    }

    pub(super) fn aspect(&self) -> f32 {
        let s = self.win.bounds.size;
        let (w, h) = (s.width.as_f32(), s.height.as_f32());
        if w > 0.0 && h > 0.0 {
            w / h
        } else {
            16.0 / 9.0
        }
    }

    /// `cam` framing the box from `min` to `max`, keeping the direction it looks from.
    pub(super) fn framing(&self, mut cam: Camera, (min, max): (Vec3, Vec3)) -> Camera {
        if !cam.fit_box(min, max, self.aspect()) {
            cam.fit((min + max) * 0.5, (max - min).length() * 0.5);
        }
        cam
    }

    /// `cam` framing everything shown, keeping the direction it looks from.
    pub(super) fn framed(&self, cam: Camera) -> Camera {
        // The body under the stress colours is out of the scene, its overlay stands in for it.
        let b = match (self.scene.aabb(), self.stress_aabb()) {
            (Some(a), Some(s)) => Some((a.0.min(s.0), a.1.max(s.1))),
            (a, s) => a.or(s),
        };
        match b {
            Some(b) => self.framing(cam, b),
            None => cam,
        }
    }

    /// Frames everything shown, keeping the direction the camera looks from.
    pub fn fit_view(&mut self, cx: &mut Context<Self>) {
        let to = self.framed(self.win.camera.clone());
        self.fly_to(to, cx);
    }

    pub fn reset_camera(&mut self, cx: &mut Context<Self>) {
        let to = self.framed(Camera::default());
        self.fly_to(to, cx);
    }

    /// Turns about the target keeping it and the size, as FundaCAD 1's turnTo: the target first settles onto the
    /// surface at the middle of the view, or back inside the model's ball, and the model is framed only when the turn
    /// would leave it wholly off screen.
    /// FC1 setStandardView: a side redefined from a face looks at that face, from the cube, keys or menus alike.
    pub fn look_from(&mut self, view: View, cx: &mut Context<Self>) {
        let redefined =
            view.side().and_then(|s| self.view_override(s)).and_then(|(n, up)| super::view_override::angles(n, up));
        let (yaw, pitch) = redefined.unwrap_or_else(|| view.angles());
        self.turn_to(yaw, pitch, cx);
    }

    pub fn camera(&self) -> &Camera {
        &self.win.camera
    }

    /// Turns to look at the target from `dir`, the view cube's edges and corners.
    pub fn look_along(&mut self, dir: Vec3, cx: &mut Context<Self>) {
        let d = dir.normalize_or_zero();
        if d == Vec3::ZERO {
            return;
        }
        let limit = super::camera::PITCH_LIMIT;
        self.turn_to(d.y.atan2(d.x), d.z.clamp(-1.0, 1.0).asin().clamp(-limit, limit), cx);
    }

    pub(super) fn turn_to(&mut self, yaw: f32, pitch: f32, cx: &mut Context<Self>) {
        let mut to = self.heading_camera();
        if !self.win.motion.moving() && self.unsettled {
            let seated = self.centre_depth().is_some_and(|depth| to.reseat(depth));
            if !seated {
                if let Some((centre, radius)) = self.scene.bounds() {
                    to.contain(centre, radius);
                }
            }
        }
        (to.yaw, to.pitch) = (yaw, pitch);
        if let Some((min, max)) = self.scene.aabb() {
            if to.box_off_screen(min, max, self.aspect()) {
                to = self.framing(to, (min, max));
            }
        }
        self.fly_to(to, cx);
    }

    pub(super) fn heading_camera(&self) -> Camera {
        self.win.motion.heading().unwrap_or(&self.win.camera).clone()
    }
}
