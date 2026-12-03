//! FundaCAD 1's ZoomChannel: a wheel or pinch zoom eased in log scale about its own fixed anchor, applied every frame
//! as an exact scale about that anchor, so the anchor holds its pixel all the way.

use glam::Vec3;

use super::super::camera::Camera;
use super::snap::NearestSweep;
use super::Spring;

/// channels.ts EPS_LOG.
const EPS_LOG: f32 = 1e-7;
const MAX_FRAMES_LEFT: usize = 4096;

#[cfg(test)]
#[path = "zoom_tests.rs"]
mod tests;

#[derive(Clone, Debug)]
pub(super) struct Channel {
    pub anchor: Vec3,
    goal: f32,
    x: f32,
    spring: Spring,
    /// The look over the view near the end of this zoom, None until it starts or once the zoom is far from its goal.
    pub sweep: Option<NearestSweep>,
}

// f32 can round the last step a few ulps short of a large goal for good.
fn at_rest(goal: f32, x: f32, v: f32) -> bool {
    let eps = EPS_LOG.max(goal.abs() * 8.0 * f32::EPSILON);
    (goal - x).abs() < eps && v.abs() < eps * 100.0
}

impl Channel {
    pub fn new(anchor: Vec3) -> Self {
        Self { anchor, goal: 0.0, x: 0.0, spring: Spring::default(), sweep: None }
    }

    pub fn add(&mut self, log: f32) {
        if log.is_finite() {
            self.goal += log;
        }
    }

    pub fn goal(&self) -> f32 {
        self.goal
    }

    pub fn left(&self) -> f32 {
        (self.goal - self.x).abs()
    }

    /// Within `log` of the goal and easing into it, rather than crossing it at speed.
    pub fn near(&self, log: f32, tau: f32) -> bool {
        self.left() < log && self.spring.v.abs() < log * 2.0 / tau
    }

    /// How many frames of `dt` the spring still takes to come to rest by itself.
    pub fn frames_left(&self, tau: f32, dt: f32) -> usize {
        let (mut x, mut s) = (self.x, self.spring);
        let mut frames = 0;
        while !at_rest(self.goal, x, s.v) && frames < MAX_FRAMES_LEFT {
            x = s.follow(x, self.goal, tau, dt);
            frames += 1;
        }
        frames
    }

    /// The log zoom to apply this frame, landing on the goal once within `snap` of it.
    pub fn step(&mut self, tau: f32, dt: f32, snap: f32) -> f32 {
        let before = self.x;
        self.x = self.spring.follow(self.x, self.goal, tau, dt);
        if at_rest(self.goal, self.x, self.spring.v) || (snap > 0.0 && self.near(snap, tau)) {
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

/// How much of the log zoom `log` about `anchor` the limits let through, as FundaCAD 1's limitedLog: the least
/// distance, in perspective the least depth of an anchor ahead of the eye, and the content's greatest distance.
pub fn allowed(cam: &Camera, anchor: Vec3, log: f32) -> f32 {
    let least = super::super::clip::min_distance();
    let mut low = (least / cam.distance).ln();
    if !cam.ortho_now() {
        let depth = cam.depth(anchor);
        if depth > 0.0 {
            low = low.max((least / depth).ln());
        }
    }
    let high = (super::super::clip::max_distance() / cam.distance).ln();
    -(-log).clamp(low.min(0.0), high.max(0.0))
}

pub fn scale_about(cam: &mut Camera, anchor: Vec3, f: f32) {
    cam.target = anchor + (cam.target - anchor) * f;
    cam.distance *= f;
}
