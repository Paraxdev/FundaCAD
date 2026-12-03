//! FundaCAD 1's ZoomChannel: a wheel or pinch zoom eased in log scale about its own fixed anchor, applied every frame
//! as an exact scale about that anchor, so the anchor holds its pixel all the way.

use glam::{Vec2, Vec3};

use super::super::camera::Camera;
use super::Spring;

/// channels.ts EPS_LOG.
const EPS_LOG: f32 = 1e-7;
const MAX_DISTANCE: f32 = 1e5;

#[cfg(test)]
#[path = "zoom_tests.rs"]
mod tests;

#[derive(Clone, Debug)]
pub(super) struct Channel {
    pub anchor: Vec3,
    goal: f32,
    x: f32,
    spring: Spring,
}

impl Channel {
    pub fn new(anchor: Vec3) -> Self {
        Self { anchor, goal: 0.0, x: 0.0, spring: Spring::default() }
    }

    pub fn add(&mut self, log: f32) {
        if log.is_finite() {
            self.goal += log;
        }
    }

    /// The log zoom to apply this frame.
    pub fn step(&mut self, tau: f32, dt: f32) -> f32 {
        let before = self.x;
        self.x = self.spring.follow(self.x, self.goal, tau, dt);
        // f32 can round the last step a few ulps short of a large goal for good.
        let eps = EPS_LOG.max(self.goal.abs() * 8.0 * f32::EPSILON);
        if (self.goal - self.x).abs() < eps && self.spring.v.abs() < eps * 100.0 {
            self.x = self.goal;
            self.spring.v = 0.0;
        }
        self.x - before
    }

    /// All that is left, at once.
    pub fn rest(&mut self) -> f32 {
        let left = self.goal - self.x;
        self.x = self.goal;
        self.spring.v = 0.0;
        left
    }

    /// A limit took less than was asked, the rest is dropped.
    pub fn stop_at(&mut self, applied: f32, requested: f32) {
        self.x -= requested - applied;
        self.goal = self.x;
        self.spring.v = 0.0;
    }

    pub fn settled(&self) -> bool {
        self.goal == self.x && self.spring.v == 0.0
    }
}

/// How much of the log zoom `log` about `anchor` the limits let through: the least distance short of the anchor, as
/// FundaCAD 1's limitedLog, and the far limit.
pub fn allowed(cam: &Camera, anchor: Vec3, log: f32) -> f32 {
    let least = super::super::clip::min_distance();
    let reach = cam.eye().distance(anchor).max(least);
    let low = (least / reach).max(least / cam.distance).ln();
    let high = (MAX_DISTANCE / cam.distance).ln();
    -(-log).clamp(low.min(0.0), high.max(0.0))
}

pub fn scale_about(cam: &mut Camera, anchor: Vec3, f: f32) {
    cam.target = anchor + (cam.target - anchor) * f;
    cam.distance *= f;
}

/// The point at the target's depth under `ndc` (-1..1, y up), what a zoom over empty space scales about.
pub fn plane_anchor(cam: &Camera, ndc: Vec2, aspect: f32) -> Vec3 {
    let half_h = cam.per_pixel(2.0);
    let view = cam.view();
    let (right, up) = (view.row(0).truncate(), view.row(1).truncate());
    cam.target + right * (ndc.x * half_h * aspect) + up * (ndc.y * half_h)
}
