//! FundaCAD 1's pickScope.ts zoom vote: zoomed in on an edge, a blend pick means that one edge, not its tangent chain.
//! Readings are ratios, so a part's size or units never change the answer.

use glam::{Vec2, Vec3};

use super::Viewport;

/// The edge running out of frame, a deliberate zoom.
const CLOSE_EDGE_SCREEN_FRACTION: f32 = 0.9;
/// The part no longer fitting the frame, for a small edge on a large part that stays small however close.
const DETAIL_VIEW_FRACTION: f32 = 0.35;

/// pickScope.ts zoomedInOnEdge: `edge_px` the edge's projected box diagonal, `view_px` the view's shorter side,
/// `per_px` the world size of a pixel at the edge and `diag` the model's diagonal. A missing reading withholds its
/// vote.
pub(super) fn zoomed_in(edge_px: Option<f32>, view_px: f32, per_px: Option<f32>, diag: Option<f32>) -> bool {
    if !view_px.is_finite() || view_px <= 0.0 {
        return false;
    }
    if edge_px.is_some_and(|e| e.is_finite() && e >= 0.0 && e / view_px >= CLOSE_EDGE_SCREEN_FRACTION) {
        return true;
    }
    match (per_px, diag) {
        (Some(p), Some(d)) if p.is_finite() && p > 0.0 && d.is_finite() && d > 0.0 => {
            p * view_px / d <= DETAIL_VIEW_FRACTION
        }
        _ => false,
    }
}

/// viewport.ts screenExtent: the diagonal of `line`'s projected box from eight sampled points, None with one behind
/// the camera.
pub(super) fn screen_extent(line: &[Vec3], project: impl Fn(Vec3) -> Option<Vec2>) -> Option<f32> {
    if line.len() < 2 {
        return None;
    }
    let step = ((line.len() - 1) / 7).max(1);
    let (mut lo, mut hi) = (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY));
    for p in line.iter().step_by(step) {
        let s = project(*p)?;
        (lo, hi) = (lo.min(s), hi.max(s));
    }
    Some(lo.distance(hi))
}

impl Viewport {
    /// Whether the view is zoomed in on edge `ei` of scene body `bi`, see `zoomed_in`.
    pub(super) fn zoomed_on_edge(&self, bi: usize, ei: usize) -> bool {
        let Some(line) = self.picking.lines().get(bi).and_then(|l| l.get(ei)) else { return false };
        let size = self.win.bounds.size;
        let view_px = size.width.as_f32().min(size.height.as_f32()).max(1.0);
        let per_px = super::edges::midpoint(line).and_then(|m| self.px_size(m)).map(|p| p as f32);
        let diag = self.scene.aabb().map(|(lo, hi)| lo.distance(hi));
        zoomed_in(screen_extent(line, self.screen()), view_px, per_px, diag)
    }
}

#[cfg(test)]
#[path = "pick_scope_tests.rs"]
mod tests;
