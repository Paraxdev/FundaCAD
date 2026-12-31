//! Corner joins of an offset chain. A spline is cut on its drawn curve, then the cut is
//! mapped back to the fit points so that editing the copy keeps the original spans.

use glam::DVec2;

use super::{circle_circle_intersect, dist_to_seg, line_circle_intersect, line_intersect, param_on_seg, Off};
use crate::sketch::draw::spline_polyline;

#[derive(Clone, Copy)]
enum Support {
    Line(DVec2, DVec2),
    Circle(DVec2, f64),
    Span { a: DVec2, b: DVec2, i: usize, last: usize, per: f64 },
}

impl Support {
    fn hits(self, other: Self) -> Vec<DVec2> {
        use Support::*;
        match (self, other) {
            (Circle(c, r), Circle(o, s)) => circle_circle_intersect(c, r, o, s),
            (Circle(c, r), Line(a, b) | Span { a, b, .. }) | (Line(a, b) | Span { a, b, .. }, Circle(c, r)) => {
                line_circle_intersect(a, b, c, r)
            }
            (Line(a, b) | Span { a, b, .. }, Line(c, d) | Span { a: c, b: d, .. }) => {
                line_intersect(a, b, c, d).into_iter().collect()
            }
        }
    }

    /// The first or last span can extend past the end being joined.
    fn cut(self, p: DVec2, start: bool) -> Option<f64> {
        let Self::Span { a, b, i, last, per } = self else { return Some(0.) };
        let u = param_on_seg(a, b, p);
        let inside = (-1e-9..=1.0 + 1e-9).contains(&u);
        let beyond = if start { i == 0 && u < 0. } else { i == last && u > 1. };
        (inside || beyond).then_some((i as f64 + u) / per)
    }
}

fn supports(o: &Off, corner: DVec2, limit: f64) -> Vec<Support> {
    match o {
        Off::Line { a, b, .. } => vec![Support::Line(*a, *b)],
        Off::Arc { c, r, .. } => vec![Support::Circle(*c, *r)],
        Off::Spline { points, .. } => {
            let path = spline_polyline(points);
            let per = (path.len() - 1) as f64 / (points.len() - 1) as f64;
            let last = path.len() - 2;
            path.windows(2)
                .enumerate()
                .filter(|(i, w)| *i == 0 || *i == last || dist_to_seg(w[0], w[1], corner) <= limit)
                .map(|(i, w)| Support::Span { a: w[0], b: w[1], i, last, per })
                .collect()
        }
    }
}

pub(super) fn join(left: &mut Off, right: &mut Off, corner: DVec2, limit: f64) -> bool {
    let mut nearest = None;
    let mut distance = limit;
    let next = supports(right, corner, limit);
    for l in supports(left, corner, limit) {
        for &r in &next {
            for p in l.hits(r) {
                let d = p.distance(corner);
                if d > distance {
                    continue;
                }
                let (Some(end), Some(start)) = (l.cut(p, false), r.cut(p, true)) else { continue };
                nearest = Some((p, end, start));
                distance = d;
            }
        }
    }
    let Some((p, end, start)) = nearest else {
        // Collinear or tangent segments can already meet at their ends.
        let (Off::Line { b, .. } | Off::Arc { b, .. } | Off::Spline { b, .. }) = left;
        let (Off::Line { a, .. } | Off::Arc { a, .. } | Off::Spline { a, .. }) = right;
        return a.distance(*b) < 1e-6;
    };
    match left {
        Off::Spline { b, hi, .. } => {
            *b = p;
            *hi = end;
        }
        Off::Line { b, .. } | Off::Arc { b, .. } => *b = p,
    }
    match right {
        Off::Spline { a, lo, .. } => {
            *a = p;
            *lo = start;
        }
        Off::Line { a, .. } | Off::Arc { a, .. } => *a = p,
    }
    true
}

pub(super) fn trim(points: Vec<DVec2>, a: DVec2, b: DVec2, lo: f64, hi: f64) -> Option<Vec<DVec2>> {
    if lo >= hi - 1e-9 {
        return None;
    }
    let mut out = vec![a];
    for (i, p) in points.into_iter().enumerate() {
        if (i as f64) > lo + 1e-9 && (i as f64) < hi - 1e-9 {
            out.push(p);
        }
    }
    out.push(b);
    out.dedup_by(|a, b| a.distance(*b) < 1e-9);
    // A very short terminal span makes a fit spline double back at the corner.
    for _ in 0..2 {
        if out.len() > 3 && out[0].distance(out[1]) < 0.05 * out[1].distance(out[2]) {
            out.remove(1);
        }
        out.reverse();
    }
    (out.len() >= 2).then_some(out)
}
