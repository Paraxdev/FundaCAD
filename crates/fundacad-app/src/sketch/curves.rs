//! The polylines FundaCAD 1's pickEntity measures a click against for the shapes `regions::path` leaves out:
//! splines, control point curves and projected circles, arcs and polys. A point has no extent, so as in FundaCAD 1 a
//! click never picks it, only a drag or a box does.

use fundacad_sketch::{Curve, Entity};
use glam::DVec2;

use super::regions;

const SEGS: usize = 64;

fn d2(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// The pick polyline of `e`, None for shapes `nearest` measures another way.
pub fn pick_path(e: &Entity) -> Option<Vec<DVec2>> {
    match e {
        Entity::Spline { points, .. } => Some(points.iter().map(|p| d2(p.x, p.y)).collect()),
        Entity::Bspline { poles, closed, .. } => {
            Some(bspline(&poles.iter().map(|p| d2(p.x, p.y)).collect::<Vec<_>>(), *closed))
        }
        Entity::Projected { curve, .. } => match curve {
            Curve::Circle { x, y, r } => {
                let c = d2(*x, *y);
                Some(
                    (0..=SEGS)
                        .map(|k| c + DVec2::from_angle(k as f64 / SEGS as f64 * std::f64::consts::TAU) * *r)
                        .collect(),
                )
            }
            Curve::Arc { x1, y1, x2, y2, mx, my } => {
                Some(regions::arc_points(d2(*x1, *y1), d2(*x2, *y2), d2(*mx, *my)))
            }
            Curve::Poly(pts) => Some(pts.iter().map(|p| d2(p.x, p.y)).collect()),
            Curve::Line { x1, y1, x2, y2 } => Some(vec![d2(*x1, *y1), d2(*x2, *y2)]),
        },
        _ => None,
    }
}

/// A cubic (or lower for few poles) uniform B-spline, clamped when open and wrapped when closed.
pub fn bspline(poles: &[DVec2], closed: bool) -> Vec<DVec2> {
    let n = poles.len();
    if n < 3 {
        return poles.to_vec();
    }
    let p = 3.min(n - 1);
    let ctrl: Vec<DVec2> = if closed { poles.iter().chain(&poles[..p]).copied().collect() } else { poles.to_vec() };
    let m = ctrl.len();
    let knots: Vec<f64> = if closed {
        (0..=m + p).map(|i| i as f64).collect()
    } else {
        (0..=m + p).map(|i| i.saturating_sub(p).min(m - p) as f64).collect()
    };
    let (lo, hi) = (knots[p], knots[m]);
    (0..=SEGS)
        .map(|s| {
            let t = lo + (hi - lo) * s as f64 / SEGS as f64;
            let k = (p..m).rfind(|&i| knots[i] <= t).unwrap_or(p).min(m - 1);
            let mut d: Vec<DVec2> = (0..=p).map(|j| ctrl[k - p + j]).collect();
            for r in 1..=p {
                for j in (r..=p).rev() {
                    let i = k - p + j;
                    let den = knots[i + p + 1 - r] - knots[i];
                    let a = if den.abs() < 1e-12 { 0.0 } else { (t - knots[i]) / den };
                    d[j] = d[j - 1] * (1.0 - a) + d[j] * a;
                }
            }
            d[p]
        })
        .collect()
}

impl super::Editor {
    /// Every shape as the polyline a selection box tests, FundaCAD 1's entityPolyline: closed outlines end where
    /// they start and a point is its one vertex.
    pub fn outlines(&self) -> Vec<(String, Vec<DVec2>)> {
        let closed = |mut o: Vec<DVec2>| {
            if let Some(f) = o.first().copied() {
                o.push(f);
            }
            o
        };
        let mut out: Vec<(String, Vec<DVec2>)> = self
            .solved
            .entities
            .iter()
            .filter_map(|e| {
                let pts = match e {
                    Entity::Point { x, y, .. } => vec![d2(*x, *y)],
                    _ => regions::outline(e).map(closed).or_else(|| regions::path(e)).or_else(|| pick_path(e))?,
                };
                Some((e.id().to_string(), pts))
            })
            .collect();
        out.extend(self.polygons().into_iter().map(|(id, pts)| (id, closed(pts))));
        out
    }
}

#[cfg(test)]
#[path = "curves_tests.rs"]
mod tests;
