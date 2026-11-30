//! FundaCAD 1's flushWheel and beginPinch: a zoom that starts a new channel over the model first moves the target
//! along the view axis to the anchor's depth, the image unchanged, so the next orbit and zoom work about what the
//! cursor was over rather than the old target.

use glam::Vec3;

use super::super::camera::Camera;
use super::{Motion, MIN_DISTANCE};

#[cfg(test)]
#[path = "reseat_tests.rs"]
mod tests;

impl Motion {
    /// Whether a zoom about `anchor` would start a new channel, the last one's anchor no longer `same`.
    pub fn zoom_starts(&self, same: impl Fn(Vec3) -> bool) -> bool {
        self.zooms.last().is_none_or(|c| !same(c.anchor))
    }

    /// Reseats `cam` onto the depth of a model `anchor`, as FundaCAD 1 does whatever is moving: a soft flight stops
    /// where it is, and an eased orbit or pan has its goal shifted by the same step along its own view axis, so
    /// every frame left of it shows what it would have shown.
    pub fn reseat_on(&mut self, cam: &mut Camera, anchor: Vec3) -> bool {
        self.adopt(cam);
        if self.locked() {
            return false;
        }
        self.flight = None;
        let mut to = cam.clone();
        if !to.reseat(cam.depth(anchor)) || to == *cam {
            return false;
        }
        let step = (to.target - cam.target).dot((cam.target - cam.eye()).normalize_or_zero());
        let grow = to.distance - cam.distance;
        if let Some(goal) = &mut self.goal {
            let fwd = (goal.target - goal.eye()).normalize_or_zero();
            let distance = (goal.distance + grow).max(MIN_DISTANCE);
            let step = if grow == 0.0 { step } else { step + (distance - goal.distance - grow) };
            goal.target += fwd * step;
            goal.distance = distance;
        }
        *cam = to;
        self.shown = Some(cam.clone());
        true
    }
}
