//! Motion from a 3D mouse or a game controller, added to the eased goal pose so the navigation smoothing applies to it
//! as it does to a drag.

use glam::Vec2;
use gpui::Context;

use super::camera::{Camera, PITCH_LIMIT};
use super::Viewport;

/// One frame of device motion. `pan` moves the camera in half view heights, x right and y up, `zoom` is the log of
/// the distance factor, above zero out, taken about the view's centre as the wheel's zoom about the cursor, and `turn`
/// is the yaw and pitch in radians.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Nudge {
    pub pan: Vec2,
    pub zoom: f32,
    pub turn: Vec2,
}

impl Nudge {
    pub fn is_zero(&self) -> bool {
        self.pan == Vec2::ZERO && self.zoom == 0.0 && self.turn == Vec2::ZERO
    }
}

/// `cam` panned and turned by `n`, the turn left out while `orbit_locked`. The zoom goes through the zoom channel.
pub fn nudged(cam: &Camera, n: Nudge, orbit_locked: bool) -> Camera {
    let mut out = cam.clone();
    if n.pan != Vec2::ZERO {
        let view = out.view();
        let half = out.distance * super::camera::half_tan();
        out.target += (view.row(0).truncate() * n.pan.x + view.row(1).truncate() * n.pan.y) * half;
    }
    if !orbit_locked && n.turn != Vec2::ZERO {
        out.yaw = super::motion::wrap(out.yaw + n.turn.x);
        out.pitch = (out.pitch + n.turn.y).clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }
    out
}

impl Viewport {
    pub fn device_nudge(&mut self, n: Nudge, cx: &mut Context<Self>) {
        if n.is_zero() || !self.nav_input_open() {
            return;
        }
        if n.zoom != 0.0 {
            let b = self.win.bounds;
            let centre = b.origin + gpui::point(b.size.width * 0.5, b.size.height * 0.5);
            self.zoom_by(-n.zoom, centre, cx);
        }
        if n.pan != Vec2::ZERO || n.turn != Vec2::ZERO {
            let locked = self.sketch_locked();
            let goal = self.win.motion.goal(&self.win.camera);
            *goal = nudged(goal, n, locked);
        }
        cx.notify();
    }
}
