//! FundaCAD 1's flushWheel and beginPinch: a zoom that starts a new channel over the model first moves the target
//! along the view axis to the anchor's depth, the image unchanged, so the next orbit and zoom work about what the
//! cursor was over rather than the old target. Its update reseats again whenever the view comes to rest.

use glam::Vec3;

use super::super::anchor::{Anchor, Kind};
use super::super::camera::Camera;
use super::Motion;

#[cfg(test)]
#[path = "reseat_tests.rs"]
mod tests;

impl Motion {
    /// FundaCAD 1's flushWheel: a wheel of `log`, `same` telling whether a channel's anchor still shows under the
    /// cursor. `anchor` is the new channel's, asked for only when `wants_anchor`; the target reseats onto it unless
    /// it is the target's own depth.
    pub fn wheel_at(
        &mut self,
        cam: &mut Camera,
        anchor: Option<Anchor>,
        log: f32,
        same: impl Fn(&Camera, Vec3) -> bool,
    ) {
        if let Some(a) = anchor.filter(|a| a.kind != Kind::Target) {
            self.reseat_on(cam, a.point);
        }
        let Some(point) = anchor.map(|a| a.point).or_else(|| self.zooms.last().map(|c| c.anchor)) else { return };
        let cam = &*cam;
        self.zoom(cam, point, log, |a| same(cam, a));
        self.rest_due = true;
    }

    /// Whether the next wheel starts a new channel and so needs an anchor, casting rays only then as FundaCAD 1 does.
    pub fn wants_anchor(&self, cam: &Camera, same: impl Fn(Vec3) -> bool) -> bool {
        self.shown.as_ref() != Some(cam) || self.zoom_starts(same)
    }

    /// The view has come to rest after a gesture moved it, so the caller should `settle` it.
    pub fn rest_due(&self) -> bool {
        self.rest_due && !self.moving()
    }

    /// FundaCAD 1's reseatAndContain at rest: the target onto the surface at `centre_depth`, else back into the model's
    /// `ball`, along the view axis so the image stays. True when the camera changed.
    pub fn settle(&mut self, cam: &mut Camera, centre_depth: Option<f32>, ball: Option<(Vec3, f32)>) -> bool {
        self.rest_due = false;
        let mut to = cam.clone();
        if !centre_depth.is_some_and(|d| to.reseat(d)) {
            if let Some((centre, radius)) = ball {
                to.contain(centre, radius);
            }
        }
        if to == *cam {
            return false;
        }
        *cam = to;
        self.shown = Some(cam.clone());
        true
    }

    /// Whether a zoom about `anchor` would start a new channel, the last one's anchor no longer `same`.
    pub fn zoom_starts(&self, same: impl Fn(Vec3) -> bool) -> bool {
        self.zooms.last().is_none_or(|c| !same(c.anchor))
    }

    /// Reseats `cam` onto the depth of a model `anchor`, as FundaCAD 1 does whatever is moving: a soft flight stops
    /// where it is, and an eased orbit or pan has its goal shifted by the same step along its own view axis, so
    /// every frame left of it shows what it would have shown. A held orbit's resume pose shifts with it, as FundaCAD
    /// 1's orbit channel turns on from the reseated pose, so its next frame does not undo the reseat.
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
        for pose in [&mut self.goal, &mut self.resume].into_iter().flatten() {
            shift_seat(pose, step, grow);
        }
        *cam = to;
        self.shown = Some(cam.clone());
        true
    }
}

/// Moves `pose`'s target `step` along its own view axis and its distance by `grow`, the eye kept, as the reseat
/// moved the camera's. A distance clamped at its least takes the rest of the step.
pub fn shift_seat(pose: &mut Camera, step: f32, grow: f32) {
    let fwd = (pose.target - pose.eye()).normalize_or_zero();
    let distance = (pose.distance + grow).max(super::super::clip::min_distance());
    let step = if grow == 0.0 { step } else { step + (distance - pose.distance - grow) };
    pose.target += fwd * step;
    pose.distance = distance;
}
