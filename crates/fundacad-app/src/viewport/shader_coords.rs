//! The Camera, Projection and Near nodes and the places the Position node gives to the body's box and the view, which
//! coords.wgsl works out.

#[cfg(test)]
#[path = "shader_coords_tests.rs"]
mod tests;

use super::*;
use crate::viewport::shader_graph::{along, Socket::Float, Socket::Vector, Spec, PLACE_PROJECTIONS};

pub(super) const FROM: f32 = 67.0;
pub(super) const PROJECT: f32 = 68.0;
const NEARBY: f32 = near::OP_NEAR;
#[cfg(test)]
pub const CODES: [f32; 3] = [FROM, PROJECT, NEARBY];

/// Of those the ones in mm from the eye.
const FAR: [(&str, &str); 3] = [("position", "camera"), ("camera", "distance"), ("camera", "depth")];

/// FROM's kinds, as g_from counts them.
const KINDS: [(&str, &str); 6] = [
    ("position", "box"),
    ("position", "window"),
    ("position", "camera"),
    ("camera", "distance"),
    ("camera", "depth"),
    ("camera", "direction"),
];

/// NEARBY's, as g_close counts them.
const GIVES: [&str; 3] = ["close", "distance", "toward"];

/// Added to PROJECT's first number for how the face lies instead of the place on it.
const FACE: f32 = 32.0;

pub const SPECS: [Spec; 3] = [
    Spec {
        kind: "camera",
        group: "vectors",
        outputs: &[("distance", Float), ("depth", Float), ("direction", Vector)],
        inputs: &[],
        params: &[],
    },
    Spec {
        kind: "projection",
        group: "vectors",
        outputs: &[("vector", Vector)],
        inputs: &[],
        params: &[
            ("projection", Param::Choice(&PLACE_PROJECTIONS)),
            ("axis", Param::Choice(&AXES)),
            along("centerX"),
            along("centerY"),
            along("centerZ"),
        ],
    },
    Spec {
        kind: "near",
        group: "vectors",
        outputs: &[("close", Float), ("distance", Float), ("toward", Vector)],
        inputs: &[],
        params: &[("reach", Param::Float { lo: 0.1, hi: 500.0, default: 10.0 })],
    },
];

impl Compiler<'_> {
    /// Output `key` of a node of this file, or a place of the Position node's.
    pub(super) fn coords(&mut self, n: &Node, key: &str) -> Option<V> {
        if n.kind == "projection" {
            return self.projected(n, false);
        }
        if n.kind == "near" {
            let gives = GIVES.iter().position(|k| *k == key)? as f32;
            return self.out(NEARBY, None, None, [param(n, "reach"), gives, 0.0, 0.0]);
        }
        let kind = KINDS.iter().position(|k| *k == (n.kind.as_str(), key))?;
        if self.moves && FAR.contains(&KINDS[kind]) {
            return self.konst([0.0; 4]);
        }
        self.out(FROM, None, None, [kind as f32, 0.0, 0.0, 0.0])
    }

    /// The place on a Projection node's face, or how that face lies.
    pub(super) fn projected(&mut self, n: &Node, face: bool) -> Option<V> {
        let way = PLACE_PROJECTIONS.iter().position(|p| *p == n.choice("projection")).unwrap_or(0) as f32;
        let axis = [2.0, 0.0, 1.0][AXES.iter().position(|a| *a == n.choice("axis")).unwrap_or(0)];
        let [x, y, z] = ["centerX", "centerY", "centerZ"].map(|key| param(n, key));
        self.out(PROJECT, None, None, [way + 8.0 * axis + if face { FACE } else { 0.0 }, x, y, z])
    }
}
