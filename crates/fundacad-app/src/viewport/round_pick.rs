//! A round face measured off its mesh for Thread, as FundaCAD 1's roundFaceAt and the face's run along its axis.

use glam::DVec3;

use super::round_face::{self as rf, Round};
use super::Viewport;
use crate::selection::Pick;
use crate::tools::thread;

impl Viewport {
    /// The axis of a cylinder and how far the face runs along it from a point of the axis.
    pub(super) fn round_run(&self, pick: &Pick) -> Option<((f64, f64), DVec3, DVec3)> {
        self.round_fit(pick).map(|(_, _, run, axis, point)| (run, axis, point))
    }

    /// None for anything but a cylinder with some length along its axis.
    pub fn round_face(&self, pick: &Pick) -> Option<thread::Round> {
        let (radius, external, (lo, hi), axis, _) = self.round_fit(pick)?;
        Some(thread::Round { radius, external, axis: axis.to_array(), length: hi - lo })
    }

    fn round_fit(&self, pick: &Pick) -> Option<(f64, bool, (f64, f64), DVec3, DVec3)> {
        let Pick::Face { body, face, .. } = pick else { return None };
        let b = self.scene.bodies.get(self.scene.body_index(body)?)?;
        let (points, normals): (Vec<DVec3>, Vec<DVec3>) = b
            .vertices
            .iter()
            .filter(|v| v.face == *face)
            .map(|v| (v.position().as_dvec3(), v.normal().as_dvec3()))
            .unzip();
        let fit = rf::fit(&points, &normals)?;
        let Round::Cylinder { point, axis, radius } = fit.round else { return None };
        let (lo, hi) = points
            .iter()
            .map(|p| (*p - point).dot(axis))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), t| (lo.min(t), hi.max(t)));
        (hi - lo > 1e-6).then_some((radius, fit.solid_inside, (lo, hi), axis, point))
    }
}
