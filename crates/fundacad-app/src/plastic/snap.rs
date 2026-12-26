use super::{Grip, Motion};
use crate::edgedrag::follow;

#[cfg(test)]
#[path = "snap_tests.rs"]
mod tests;

/// The ranks of what a value is pulled to.
const START: u8 = 0;
const FACE: u8 = 1;
const GRID: u8 = 2;
const ROUND: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Snapped {
    Face,
    Grid,
    Round,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snaps {
    /// What the value gains per screen pixel.
    pub per_px: f64,
    pub fine: bool,
    pub planes: Vec<f32>,
    pub grid: Option<f32>,
}

impl Snaps {
    pub fn fine(&self) -> Self {
        Self { per_px: self.per_px, fine: true, planes: Vec::new(), grid: None }
    }
}

pub fn grid_along(axis: glam::Vec3, spacing: f32) -> Option<f32> {
    let along = [glam::Vec3::X, glam::Vec3::Y, glam::Vec3::Z].iter().any(|a| axis.dot(*a).abs() >= super::ALIGNED);
    (along && spacing > 0.0 && spacing.is_finite()).then_some(spacing)
}

/// The planes of `offsets`, sorted, to a tenth of a micron.
pub fn planes(offsets: impl IntoIterator<Item = f32>) -> Vec<f32> {
    let keys: std::collections::BTreeSet<i64> =
        offsets.into_iter().filter(|o| o.is_finite()).map(|o| (o as f64 * 1e4).round() as i64).collect();
    keys.into_iter().map(|k| (k as f64 / 1e4) as f32).collect()
}

/// The value for the face of `g` moved `travel` mm outward from the plane `base` it was grabbed on. It follows every
/// pixel and is pulled only close to a target: another face's plane first, then a grid line, then a round value.
pub fn value(g: &Grip, base: f32, travel: f32, s: &Snaps) -> (f64, Snapped) {
    let raw = g.raw(travel);
    if (raw - g.start).abs() < 1e-9 {
        return (g.start, Snapped::Round);
    }
    let per_px = s.per_px.abs();
    let q = follow::quantum(per_px, s.fine);
    if s.fine || !(per_px > 0.0 && per_px.is_finite()) {
        return (g.clamp(follow::rounded(raw, q), raw), Snapped::Round);
    }
    let reach = per_px * follow::REACH_PX;
    let mut targets = vec![(g.start, START)];
    targets.extend(follow::beside(raw, follow::round_gap(per_px)).map(|v| (v, ROUND)));
    if g.motion == Motion::Slide {
        let to = |plane: f64| ((g.start + g.rate * (plane - base as f64)) * 1e4).round() / 1e4 + 0.0;
        let near = s.planes.iter().map(|p| to(*p as f64)).filter(|v| (v - raw).abs() <= reach * 4.0);
        targets.extend(near.map(|v| (v, FACE)));
        if let Some(spacing) = s.grid {
            targets.extend(follow::beside((base + travel) as f64, spacing as f64).map(|l| (to(l), GRID)));
        }
    }
    let (v, on) = follow::pull(raw, &targets, reach);
    let v = if on.is_some() { v } else { follow::rounded(v, q) };
    let snapped = match on {
        Some(FACE) => Snapped::Face,
        Some(GRID) => Snapped::Grid,
        _ => Snapped::Round,
    };
    (g.clamp(v, raw), snapped)
}
