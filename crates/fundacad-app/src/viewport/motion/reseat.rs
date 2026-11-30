//! FundaCAD 1's flushWheel and beginPinch: a zoom that starts a new channel over the model first moves the target
//! along the view axis to the anchor's depth, the image unchanged, so the next orbit and zoom work about what the
//! cursor was over rather than the old target.

use glam::Vec3;

use super::super::camera::Camera;
use super::Motion;

#[cfg(test)]
#[path = "reseat_tests.rs"]
mod tests;

impl Motion {
    /// Whether a zoom about `anchor` would start a new channel, the last one's anchor no longer `same`.
    pub fn zoom_starts(&self, same: impl Fn(Vec3) -> bool) -> bool {
        self.zooms.last().is_none_or(|c| !same(c.anchor))
    }

    /// Reseats `cam` onto the depth of a model `anchor`. Left alone while a flight or an eased orbit or pan holds
    /// its own goal for the target, which a reseat would pull out from under it.
    pub fn reseat_on(&mut self, cam: &mut Camera, anchor: Vec3) -> bool {
        self.adopt(cam);
        if self.flight.is_some() || self.goal.is_some() {
            return false;
        }
        let depth = cam.depth(anchor);
        let mut to = cam.clone();
        if !to.reseat(depth) || to == *cam {
            return false;
        }
        *cam = to;
        self.shown = Some(cam.clone());
        true
    }
}
