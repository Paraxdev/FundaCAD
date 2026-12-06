//! A round face measured off its mesh for Thread, as FundaCAD 1's roundFaceAt and the face's run along its axis.

use glam::DVec3;

use super::round_face::{self as rf, Round};
use super::Viewport;
use crate::selection::Pick;
use crate::tools::thread;

impl Viewport {
    /// None for anything but a cylinder with some length along its axis.
    pub fn round_face(&self, pick: &Pick) -> Option<thread::Round> {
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
        (hi - lo > 1e-6).then_some(thread::Round {
            radius,
            external: fit.solid_inside,
            axis: axis.to_array(),
            length: hi - lo,
        })
    }
}
