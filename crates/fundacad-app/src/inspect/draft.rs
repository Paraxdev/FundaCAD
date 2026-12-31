//! Draft analysis: whether each face leans far enough along the pull direction for the part to leave its mold.

use glam::Vec3;

use crate::viewport::scene::SceneBody;

#[cfg(test)]
#[path = "draft_tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Draft {
    Enough,
    Short,
    Undercut,
}

impl Draft {
    pub const ALL: [Draft; 3] = [Draft::Enough, Draft::Short, Draft::Undercut];

    /// Blue, yellow and vermilion stay apart for color blind eyes, and an undercut is striped too. shader.wgsl's
    /// `draft_tone` holds the same numbers.
    pub fn rgb(self) -> u32 {
        match self {
            Draft::Enough => 0x3d8fd1,
            Draft::Short => 0xf0c929,
            Draft::Undercut => 0xd55e00,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Draft::Enough => "inspect.draft.enough",
            Draft::Short => "inspect.draft.short",
            Draft::Undercut => "inspect.draft.undercut",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pull {
    /// An index into `overhang::DIRECTIONS`.
    Axis(usize),
    /// The way a picked flat face looks.
    Face(Vec3),
}

impl Pull {
    pub fn direction(self) -> Vec3 {
        match self {
            Pull::Axis(i) => super::overhang::direction(super::overhang::DIRECTIONS[i.min(5)]),
            Pull::Face(n) => n,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Check {
    pub pull: Pull,
    /// The smallest angle that is enough, in degrees.
    pub least: f32,
}

impl Default for Check {
    fn default() -> Self {
        Self { pull: Pull::Axis(0), least: 3.0 }
    }
}

/// What a wall built at exactly the smallest angle may miss it by.
const SLACK: f32 = 0.05;

/// `height` is how far the point lies over the lowest point of its body along `pull`: the face the part stands on there
/// leaves the mold on its own.
pub fn classify(normal: Vec3, pull: Vec3, least: f32, height: f32) -> Draft {
    let c = normal.normalize_or_zero().dot(pull);
    let angle = c.clamp(-1.0, 1.0).asin().to_degrees();
    if angle >= least - SLACK || (c < -0.9999 && height < 0.01) {
        Draft::Enough
    } else if angle > -SLACK {
        Draft::Short
    } else {
        Draft::Undercut
    }
}

/// The lowest point of `body` along `pull`.
pub fn low(body: &SceneBody, pull: Vec3) -> f32 {
    body.vertices.iter().map(|v| v.position().dot(pull)).fold(f32::INFINITY, f32::min)
}

/// Area in mm² of each of `Draft::ALL` over the triangles of `bodies`, each with its `low`.
pub fn areas<'a>(bodies: impl IntoIterator<Item = (&'a SceneBody, f32)>, pull: Vec3, least: f32) -> [f64; 3] {
    let mut out = [0.0; 3];
    for (b, low) in bodies {
        for t in b.indices.chunks_exact(3) {
            let [p, q, r] = [t[0], t[1], t[2]].map(|i| b.vertices[i as usize]);
            let area = (q.position() - p.position()).cross(r.position() - p.position()).length() as f64 / 2.0;
            let found = classify(p.normal() + q.normal() + r.normal(), pull, least, p.position().dot(pull) - low);
            out[found as usize] += area;
        }
    }
    out
}
