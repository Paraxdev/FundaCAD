//! Where a dragged face settles: on the plane of another face, on a grid line, else at a round value.

use super::{Grip, Motion};

#[cfg(test)]
#[path = "snap_tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Snapped {
    Face,
    Grid,
    Round,
}

/// What a drag can snap to, gathered when it starts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snaps {
    /// The round step of the grip's value.
    pub step: f64,
    /// Offsets along the push axis of the flat faces square to it.
    pub planes: Vec<f32>,
    /// The grid's spacing, while the push axis runs along a world axis.
    pub grid: Option<f32>,
    /// How near, in mm, a plane or grid line pulls the face.
    pub reach: f32,
}

impl Snaps {
    /// Only round values, at a tenth of the step, for a drag held fine.
    pub fn fine(&self) -> Self {
        Self { step: self.step / 10.0, planes: Vec::new(), grid: None, reach: 0.0 }
    }
}

/// The 1, 2, 5 step of a value that changes `per_px` for each pixel the cursor moves.
pub fn step(per_px: f64) -> f64 {
    crate::edgedrag::snap_step(per_px.abs(), false)
}

/// The grid line spacing along `axis`, when it runs along a world axis.
pub fn grid_along(axis: glam::Vec3, spacing: f32) -> Option<f32> {
    let along = [glam::Vec3::X, glam::Vec3::Y, glam::Vec3::Z].iter().any(|a| axis.dot(*a).abs() >= super::ALIGNED);
    (along && spacing > 0.0 && spacing.is_finite()).then_some(spacing)
}

/// The planes of `offsets` a tenth of a micron apart at least, sorted.
pub fn planes(offsets: impl IntoIterator<Item = f32>) -> Vec<f32> {
    let mut out: Vec<f32> = offsets.into_iter().filter(|o| o.is_finite()).collect();
    out.sort_by(f32::total_cmp);
    out.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    out
}

/// The value for the face of `g` moved `travel` mm outward from the plane `base` it was grabbed on, and what it
/// snapped to. Only a face that slides along its normal snaps to planes and the grid.
pub fn value(g: &Grip, base: f32, travel: f32, s: &Snaps) -> (f64, Snapped) {
    let raw = g.raw(travel);
    let clean = |v: f64| (v * 1e4).round() / 1e4 + 0.0;
    if g.motion == Motion::Slide && s.reach > 0.0 {
        let at = base + travel;
        let to = |plane: f32| g.clamp(clean(g.start + g.rate * (plane - base) as f64), raw);
        let near = s.planes.iter().copied().filter(|p| (p - at).abs() <= s.reach);
        if let Some(p) = near.min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs())) {
            return (to(p), Snapped::Face);
        }
        if let Some(spacing) = s.grid {
            let line = (at / spacing).round() * spacing;
            if (line - at).abs() <= s.reach {
                return (to(line), Snapped::Grid);
            }
        }
    }
    (g.clamp(crate::edgedrag::snap(raw, s.step), raw), Snapped::Round)
}
