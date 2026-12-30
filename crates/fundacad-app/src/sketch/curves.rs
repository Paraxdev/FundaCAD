//! The polylines FundaCAD 1's pickEntity measures a click against for the shapes `regions::path` leaves out:
//! splines, control point curves and projected circles, arcs and polys. A point has no extent, so as in FundaCAD 1 a
//! click never picks it, only a drag or a box does.

use fundacad_sketch::bspline::Bspline;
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
        Entity::Spline { points, .. } => {
            Some(super::draw::spline_polyline(&points.iter().map(|p| d2(p.x, p.y)).collect::<Vec<_>>()))
        }
        Entity::Bspline { .. } => Bspline::of(e).map(|b| bspline(&b)),
        Entity::Ellipse { .. } => super::loose::polyline(e),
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

/// The drawn curve of a control point spline, with its own degree and knots.
pub fn bspline(b: &Bspline) -> Vec<DVec2> {
    b.polyline(16).into_iter().map(|p| d2(p.x, p.y)).collect()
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
        out.extend(self.text_outlines());
        out
    }
}

#[cfg(test)]
#[path = "curves_tests.rs"]
mod tests;
