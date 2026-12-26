//! datumPoseTool.ts's edge-on ring drag: a ring seen nearly edge on is a line on screen, where its own plane gives no
//! angle, so the drag is read along the ring's screen tangent at the grab instead. Move's rings take it too, where
//! moveTool.ts leaves the press dead.

#[cfg(test)]
#[path = "gizmo_edge_on_tests.rs"]
mod tests;

use glam::{Vec2, Vec3};
use gpui::{Pixels, Point};

use super::angle_at;
use crate::viewport::Viewport;

/// datumPoseTool.ts: a tangent shorter than this many pixels points at the viewer.
const SHORT_PX: f32 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EdgeOn {
    pub press: Vec2,
    /// The way a positive turn moves the grab on screen, its length one ring radius.
    pub tangent: Vec2,
    pub radius_px: f32,
}

/// The screen tangent at the grab, from the grab and the point a radian further round. A tangent that points at the
/// viewer only shortens the ring toward the pivot, so a drag toward the pivot reads as toward the viewer.
pub fn tangent(pivot: Vec2, grab: Vec2, ahead: Vec2, toward_viewer: bool) -> Vec2 {
    let t = ahead - grab;
    if t.length() >= SHORT_PX {
        return t;
    }
    let inward = pivot - grab;
    let inward = if inward.length_squared() < 1e-6 { Vec2::new(0.0, -1.0) } else { inward.normalize() };
    if toward_viewer {
        inward
    } else {
        -inward
    }
}

/// The drag's travel after a `reading`. An angle `wraps` the shortest way round, an edge-on reading runs on past half a
/// turn, so a fast flick along the tangent must not wrap the wrong way.
pub fn advance(travel: f64, reading: f64, last: f64, wraps: bool) -> f64 {
    if wraps {
        travel + super::wrap(reading - last)
    } else {
        travel + reading - last
    }
}

impl EdgeOn {
    /// Degrees turned since the press, the drag along the tangent over the ring's radius.
    pub fn degrees(&self, cursor: Vec2) -> Option<f64> {
        let len = self.tangent.length();
        if len < 1e-6 {
            return None;
        }
        let along = (cursor - self.press).dot(self.tangent) / len;
        Some(f64::from(along / self.radius_px).to_degrees())
    }
}

impl Viewport {
    /// The edge-on read of a press on the ring of `radius_px` about `axis`, and the grab's angle for the dial. None
    /// when the ring's plane faces the view enough to read an angle in it.
    pub(super) fn ring_edge_on(
        &self,
        at: Vec3,
        axis: Vec3,
        radius_px: f32,
        position: Point<Pixels>,
    ) -> Option<(EdgeOn, f64)> {
        if self.plane_point(at, axis, position).is_some() {
            return None;
        }
        let r = radius_px * self.world_per_px(at)?;
        let screen = |w: Vec3| self.to_screen(w).map(|p| Vec2::new(p.x.as_f32(), p.y.as_f32()));
        let press = Vec2::new(position.x.as_f32(), position.y.as_f32());
        let (grab, grab_px) = super::datum::ring(at, axis, r)
            .into_iter()
            .filter_map(|p| Some((p, screen(p)?)))
            .min_by(|a, b| a.1.distance_squared(press).total_cmp(&b.1.distance_squared(press)))?;
        let ahead = axis.cross((grab - at) / r) * r;
        let forward = -self.win.camera.view().row(2).truncate().normalize();
        let t = tangent(screen(at)?, grab_px, screen(grab + ahead)?, ahead.dot(forward) < 0.0);
        Some((EdgeOn { press, tangent: t, radius_px }, angle_at(grab, at, axis)))
    }
}
