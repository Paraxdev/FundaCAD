//! Turn the same located sketch faces used by Extrude into closed contours
//! for the face mapper. Each glyph represents one filled area with its holes.

use fundacad_core::schema::Emboss;
use glam::{DVec2, DVec3};
use opencascade::primitives::Shape;

use super::sketch::{region_target, require};
use super::text_on_face::bezier;
use crate::builder::{Ctx, FResult, Fail};
use crate::kernel::{self, Kind};
use crate::text::{Contour, Glyph, Seg};

const JOIN_TOL: f64 = 1e-5;
const FIT_TOL: f64 = 0.0005;
const SEGMENT_LIMIT: usize = 8192;

fn invalid() -> Fail {
    Fail::msg("Emboss needs a closed sketch area. Check for gaps or select a different area")
}

fn complex() -> Fail {
    Fail::msg("Emboss: the outline is too complex. Simplify the curves or select fewer areas")
}

/// Output coordinates in mm, centered before mirroring and rotation.
struct Layout {
    center: DVec3,
    x: DVec3,
    y: DVec3,
    remaining: usize,
}

impl Layout {
    fn point(&self, edge: &Shape, t: f64) -> FResult<DVec2> {
        let (p, _) = kernel::edge_eval(edge, t).ok_or_else(invalid)?;
        let d = DVec3::from(p) - self.center;
        let q = DVec2::new(d.dot(self.x), d.dot(self.y));
        q.is_finite().then_some(q).ok_or_else(invalid)
    }

    /// Interpolate at thirds. This recovers straight lines and cubic Beziers
    /// exactly. Bisect other curves until the independent samples fit, and
    /// always split a closed edge (the face builder skips zero-length chords).
    fn fit(
        &mut self,
        edge: &Shape,
        [t0, t1]: [f64; 2],
        [start, end]: [DVec2; 2],
        level: u8,
        segs: &mut Vec<Seg>,
    ) -> FResult {
        if self.remaining == 0 || level > 16 {
            return Err(complex());
        }
        let sample = |u| self.point(edge, t0 + u * (t1 - t0));
        let mid = sample(0.5)?;
        if start.distance(end) > 1e-8 {
            let a = sample(1.0 / 3.0)?;
            let b = sample(2.0 / 3.0)?;
            let seg = if a.distance(start.lerp(end, 1.0 / 3.0)) < 1e-9 && b.distance(start.lerp(end, 2.0 / 3.0)) < 1e-9
            {
                Seg::Line(end.to_array())
            } else {
                let x = 27.0 * a - 8.0 * start - end;
                let y = 27.0 * b - start - 8.0 * end;
                Seg::Cubic(((2.0 * x - y) / 18.0).to_array(), ((2.0 * y - x) / 18.0).to_array(), end.to_array())
            };
            let mut fits = true;
            for u in [0.5, 0.125, 0.25, 0.75, 0.875] {
                if bezier(start.to_array(), &seg, u).distance(sample(u)?) > FIT_TOL {
                    fits = false;
                    break;
                }
            }
            if fits {
                self.remaining -= 1;
                segs.push(seg);
                return Ok(());
            }
        }
        let half = (t0 + t1) * 0.5;
        self.fit(edge, [t0, half], [start, mid], level + 1, segs)?;
        self.fit(edge, [half, t1], [mid, end], level + 1, segs)
    }

    fn contour(&mut self, wire: &Shape) -> FResult<Contour> {
        let edges = kernel::subshapes(wire, Kind::Edge);
        if edges.len() > self.remaining {
            return Err(complex());
        }
        let mut spans = Vec::with_capacity(edges.len());
        for edge in &edges {
            let (_, ts) = kernel::edge_eval(edge, 0.0).ok_or_else(invalid)?;
            spans.push((edge, ts, [self.point(edge, ts[0])?, self.point(edge, ts[1])?]));
        }
        // Curve parameters ignore topological orientation. Follow connected
        // ends even if a boolean reordered or reversed edges of this wire.
        let first = spans.first().ok_or_else(invalid)?.2[0];
        let mut current = first;
        let mut segs = Vec::new();
        while !spans.is_empty() {
            let index = spans
                .iter()
                .position(|(_, _, ends)| ends.iter().any(|p| p.distance(current) <= JOIN_TOL))
                .ok_or_else(invalid)?;
            let (edge, mut ts, mut ends) = spans.swap_remove(index);
            if ends[1].distance(current) < ends[0].distance(current) {
                ts.reverse();
                ends.reverse();
            }
            let mut end = ends[1];
            if spans.is_empty() {
                if end.distance(first) > JOIN_TOL {
                    return Err(invalid());
                }
                end = first;
            }
            self.fit(edge, ts, [current, end], 0, &mut segs)?;
            current = end;
        }
        Ok(Contour { start: first.to_array(), segs })
    }
}

/// Return both the contours and their true horizontal span. The widest
/// points of a curved outline need not coincide with any edge endpoint.
pub(super) fn glyphs(ctx: &Ctx, f: &Emboss, angle: f64) -> FResult<(Vec<Glyph>, f64)> {
    let entry = require(ctx, &f.sketch, "emboss")?;
    let sketch = entry.sketch.as_ref().ok_or_else(invalid)?;
    let mut pts: Vec<[f64; 3]> = f.regions.iter().flatten().map(|p| [p[0].get(), p[1].get(), p[2].get()]).collect();
    if pts.is_empty() {
        if let Some(p) = &f.region {
            pts.push([p[0].get(), p[1].get(), p[2].get()]);
        }
    }
    let selected = region_target(ctx, &pts, entry)?;
    // A mesh saved by a previous preview must not enlarge the layout box.
    let target = kernel::clean(selected.as_ref().unwrap_or(sketch))?.deep_copy(true, false).map_err(|_| invalid())?;
    let scale = ctx.val_or(f.scale.as_ref(), 1.0)?;
    if !scale.is_finite() || scale <= 0.0 {
        return Err(Fail::msg("Emboss: the scale must be greater than 0"));
    }

    let plane = entry.plane;
    let extent = |dir| kernel::axial_extent(&target, plane.origin, dir).ok_or_else(invalid);
    let mid = |dir| extent(dir).map(|(lo, hi)| (lo + hi) * 0.5);
    let x = DVec3::from(plane.x);
    let y = DVec3::from(plane.y);
    let center = DVec3::from(plane.origin) + x * mid(plane.x)? + y * mid(plane.y)?;
    let x = if f.flip == Some(true) { -x } else { x };
    let (sin, cos) = angle.to_radians().sin_cos();
    let right = x * cos - y * sin;
    let (lo, hi) = extent(right.to_array())?;
    let mut layout = Layout { center, x: right * scale, y: (x * sin + y * cos) * scale, remaining: SEGMENT_LIMIT };
    let mut glyphs = Vec::new();
    for face in kernel::subshapes(&target, Kind::Face) {
        let contours =
            kernel::face_wire_list(&face)?.iter().map(|wire| layout.contour(wire)).collect::<FResult<Vec<_>>>()?;
        if contours.is_empty() {
            return Err(invalid());
        }
        glyphs.push(Glyph { contours });
    }
    if glyphs.is_empty() {
        return Err(invalid());
    }
    Ok((glyphs, (hi - lo) * scale))
}
