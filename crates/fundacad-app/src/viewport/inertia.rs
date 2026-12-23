//! Release inertia: with the Navigation preference on, an orbit or pan let go while moving glides on at the drag's
//! speed and dies away. Under the Classic smoothing it is FundaCAD 1's (navigator.ts): an orbit turns on by what the
//! drag's velocity covers in INERTIA_S, about the same pivot, and a pan stops.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use glam::Vec2;

use super::motion::{self, Glide};
use super::Viewport;

#[cfg(test)]
#[path = "inertia_tests.rs"]
mod tests;

/// Seconds of drag velocity an orbit carries on after release.
pub const INERTIA_S: f32 = 0.3;
/// The velocity estimate follows the drag over about this many seconds.
const FOLLOW_S: f32 = 0.05;

static ON: AtomicBool = AtomicBool::new(false);

pub fn set_on(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// A drag's velocity in pixels a second, smoothed as FundaCAD 1's dragTo smooths it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flick {
    v: Vec2,
    at: Instant,
}

impl Flick {
    pub fn new(now: Instant) -> Self {
        Self { v: Vec2::ZERO, at: now }
    }

    /// Seconds since the last pointer event, which every move of the drag ticks.
    pub fn tick(&mut self, now: Instant) -> f32 {
        let dt = now.saturating_duration_since(self.at).as_secs_f32();
        self.at = now;
        dt
    }

    /// An orbit step of `d` pixels over `dt` seconds.
    pub fn add(&mut self, d: Vec2, dt: f32) {
        if d == Vec2::ZERO || !d.is_finite() || !(dt > 0.0) {
            return;
        }
        let k = (dt / FOLLOW_S).min(1.0);
        self.v += (d / dt - self.v) * k;
    }

    pub fn stop(&mut self) {
        self.v = Vec2::ZERO;
    }

    /// The pixels the orbit goes on turning by after release.
    pub fn coast(&self) -> Vec2 {
        self.v * INERTIA_S
    }

    /// The coast of a release at `now`. A held pointer sends no moves, so a pause before letting go would otherwise
    /// keep the speed the drag had before it stopped.
    pub fn coast_at(&self, now: Instant) -> Vec2 {
        Flick { v: self.speed_at(now), ..*self }.coast()
    }

    /// The speed of a release at `now`, pixels a second.
    pub fn speed_at(&self, now: Instant) -> Vec2 {
        if now.saturating_duration_since(self.at).as_secs_f32() > FOLLOW_S {
            return Vec2::ZERO;
        }
        self.v
    }
}

impl Default for Flick {
    fn default() -> Self {
        Self::new(Instant::now())
    }
}

impl Viewport {
    /// A navigating press takes the view: an orbit still coasting stops where it is.
    pub(super) fn nav_press(&mut self, kind: super::Nav, at: gpui::Point<gpui::Pixels>, button: gpui::MouseButton) {
        self.win.motion.halt_orbit(&self.win.camera);
        self.nav = Some(super::navigate::NavDrag::new(kind, at, button));
    }

    /// The drag's own button came up: the drag ends, an orbit coasting on when the preference asks for it.
    pub(super) fn nav_release(&mut self, button: gpui::MouseButton) {
        if let Some(drag) = self.nav.take_if(|d| d.button == button) {
            self.coast(&drag);
        }
    }

    pub(super) fn coast(&mut self, drag: &super::navigate::NavDrag) {
        self.win.motion.let_go();
        if !on() || self.win.motion.locked() {
            return;
        }
        let now = Instant::now();
        let height = self.view_size().y;
        if motion::smooth_time() >= 1e-3 {
            let Some(pivot) = drag.pivot.filter(|_| drag.orbited) else { return };
            let d = drag.flick.coast_at(now);
            if d != Vec2::ZERO && !self.sketch_locked() {
                self.win.motion.orbit_about(&self.win.camera, pivot, d, height);
            }
            return;
        }
        let kind = match (drag.pivot, drag.grab) {
            (Some(pivot), _) if drag.orbited && !self.sketch_locked() => Glide::Orbit { pivot, height },
            (None, Some(grab)) => Glide::Pan { grab, cursor: self.local(drag.last), size: self.view_size() },
            _ => return,
        };
        self.win.motion.glide(&self.win.camera, kind, drag.flick.speed_at(now), false);
    }
}
