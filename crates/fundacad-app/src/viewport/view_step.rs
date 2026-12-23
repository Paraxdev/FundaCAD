//! FundaCAD 1's arrow key view steps (viewport/viewStep.ts, navigator.ts orbitBy): a turntable turn about the orbit
//! preference's pivot, else the target, taken at once with no easing.

use glam::Vec3;
use gpui::Context;

use super::camera::{Camera, PITCH_LIMIT};
use super::navigate::{Held, PivotPref};
use super::Viewport;

#[cfg(test)]
#[path = "view_step_tests.rs"]
mod tests;

pub const VIEW_STEP_DEG: f32 = 15.0;
pub const VIEW_STEP_FINE_DEG: f32 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepDir {
    Left,
    Right,
    Up,
    Down,
}

/// stepAngles as this camera's yaw and pitch: right and up carry the surface nearest the viewer right and up, as a
/// drag does. FundaCAD 1's elevation runs from straight down, the other way to the pitch here.
pub fn step_angles(dir: StepDir, fine: bool) -> (f32, f32) {
    let a = if fine { VIEW_STEP_FINE_DEG } else { VIEW_STEP_DEG }.to_radians();
    match dir {
        StepDir::Left => (a, 0.0),
        StepDir::Right => (-a, 0.0),
        StepDir::Up => (0.0, -a),
        StepDir::Down => (0.0, a),
    }
}

/// `cam` turned by one step about `pivot`, the pitch held to straight down and straight up.
pub fn stepped(cam: &Camera, pivot: Vec3, dir: StepDir, fine: bool) -> Camera {
    let (dy, dp) = step_angles(dir, fine);
    let yaw = cam.yaw + dy;
    let pitch = (cam.pitch + dp).clamp(-PITCH_LIMIT, PITCH_LIMIT);
    let mut out = cam.clone();
    out.target = cam.target_turned(pivot, yaw, pitch);
    (out.yaw, out.pitch) = (yaw, pitch);
    out
}

impl Viewport {
    /// The arrow keys turn the view and nothing else: a sketch stays open and its view lock does not hold them, as
    /// orbitBy skips it, while a tool at work outside a sketch keeps them, and an edge choice open keeps them for its
    /// menu. A drag held through the step goes on: an orbit turns back to its own angles on its next frame, a pan
    /// pulls its grabbed point back under the cursor.
    pub fn step_view(&mut self, dir: StepDir, fine: bool, cx: &mut Context<Self>) {
        let busy = self.tool.is_some() || self.push.is_some();
        if (self.sketch.is_none() && busy) || self.picking.choice.is_some() || !self.nav_input_open() {
            return;
        }
        let pivot = match crate::prefs::navigation::current().pivot {
            PivotPref::Origin => Vec3::ZERO,
            PivotPref::Selection => self.selection_centre().unwrap_or(self.win.camera.target),
            PivotPref::Auto => self.win.camera.target,
        };
        let held = self.held_nav();
        let from = self.win.camera.clone();
        self.win.camera = stepped(&from, pivot, dir, fine);
        let orbit = match held {
            Some(Held::Orbit(p)) => Some(p),
            _ => None,
        };
        self.win.motion.turned(&from, &self.win.camera, orbit);
        if let Some(Held::Pan(grab, cursor)) = held {
            let size = self.view_size();
            self.win.motion.pan_to(&self.win.camera, grab, cursor, size);
        }
        cx.notify();
    }
}
