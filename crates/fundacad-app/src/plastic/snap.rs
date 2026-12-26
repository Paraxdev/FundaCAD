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

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snaps {
    pub step: f64,
    pub planes: Vec<f32>,
    pub grid: Option<f32>,
    /// In mm.
    pub reach: f32,
}

impl Snaps {
    pub fn fine(&self) -> Self {
        Self { step: self.step / 10.0, planes: Vec::new(), grid: None, reach: 0.0 }
    }
}

pub fn step(per_px: f64) -> f64 {
    crate::edgedrag::snap_step(per_px.abs(), false)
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

/// The value for the face of `g` moved `travel` mm outward from the plane `base` it was grabbed on.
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
