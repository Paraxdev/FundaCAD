//! FundaCAD 1's multi-click drawing tools, sketchMode.ts: the centre and 3 point rectangles, the 2 and 3 point
//! circles, the slot, the point, the fit and control point splines, and the tangent arc.

use fundacad_sketch::Entity;
use glam::DVec2;
use serde_json::{json, Value};

use super::snap::{Ref, Snap};
use super::{r3, Editor, Tool};

/// Sketch numbers are stored to a thousandth of a mm, anything shorter would be stored as nothing.
pub(super) const SMALLEST: f64 = 9.99e-4;
/// Three points this close to one line draw no arc. Clicks carry noise, and rounding can take more than a thousandth.
const FLAT: f64 = 2e-3;

/// How far the three points are from lying on one line, the least height of their triangle.
fn bend(a: DVec2, b: DVec2, c: DVec2) -> f64 {
    let longest = a.distance(b).max(b.distance(c)).max(c.distance(a));
    if longest > 0.0 {
        (b - a).perp_dot(c - a).abs() / longest
    } else {
        0.0
    }
}

/// The full width and height of the rectangle centred on `c` with a corner at `corner`.
pub fn center_rect(c: DVec2, corner: DVec2) -> DVec2 {
    (corner - c).abs() * 2.0
}

/// The rectangle with the edge `a` to `b` reaching out to `c`'s side, region.ts rectFromThreePoints: its centre,
/// width, height and angle in degrees. None without an edge or when `c` lies on it.
pub fn rect3(a: DVec2, b: DVec2, c: DVec2) -> Option<(DVec2, f64, f64, f64)> {
    let d = b - a;
    let width = d.length();
    if width < SMALLEST {
        return None;
    }
    let u = d / width;
    let n = DVec2::new(-u.y, u.x);
    let h = (c - a).dot(n);
    if h.abs() < SMALLEST {
        return None;
    }
    Some(((a + b) / 2.0 + n * (h / 2.0), width, h.abs(), d.y.atan2(d.x).to_degrees()))
}

/// The circle on the diameter `a` to `b`, as centre and radius.
pub fn circle2(a: DVec2, b: DVec2) -> (DVec2, f64) {
    ((a + b) / 2.0, a.distance(b) / 2.0)
}

/// The circle through three points, None when they are in line.
pub fn circle3(a: DVec2, b: DVec2, c: DVec2) -> Option<(DVec2, f64)> {
    if bend(a, b, c) < FLAT {
        return None;
    }
    let v = |p: DVec2| fundacad_sketch::geom::v(p.x, p.y);
    let o = fundacad_sketch::geom::circumcenter(v(a), v(b), v(c))?;
    let o = DVec2::new(o.x, o.y);
    Some((o, o.distance(a)))
}

/// The slot's half width, the cursor's distance from the axis `a` to `b` and never under half a millimetre.
pub fn slot_half(a: DVec2, b: DVec2, cursor: DVec2) -> f64 {
    let d = b - a;
    let u = if d.length() > 0.0 { d / d.length() } else { DVec2::X };
    (cursor - a).dot(DVec2::new(-u.y, u.x)).abs().max(0.5)
}

/// A slot's outline, the two half circles about `a` and `b` joined by straight sides.
pub fn slot_outline(a: DVec2, b: DVec2, width: f64) -> Vec<DVec2> {
    const SEGS: usize = 24;
    let r = width / 2.0;
    let d = b - a;
    let base = if d.length() > 1e-12 { d.y.atan2(d.x) } else { 0.0 };
    let half = |c: DVec2, from: f64| {
        (0..=SEGS).map(move |k| c + DVec2::from_angle(from + k as f64 / SEGS as f64 * std::f64::consts::PI) * r)
    };
    let h = std::f64::consts::FRAC_PI_2;
    half(b, base - h).chain(half(a, base + h)).collect()
}

/// The Catmull-Rom curve through the fit points, spline.ts splinePolyline, which the engine's interpolated spline
/// follows closely enough to draw.
pub fn spline_polyline(pts: &[DVec2]) -> Vec<DVec2> {
    spline_polyline_n(pts, 16)
}

pub fn spline_polyline_n(pts: &[DVec2], segs: usize) -> Vec<DVec2> {
    let n = pts.len();
    if n < 3 {
        return pts.to_vec();
    }
    let mut out = Vec::with_capacity((n - 1) * segs + 1);
    for i in 0..n - 1 {
        let (p0, p1, p2, p3) = (pts[i.saturating_sub(1)], pts[i], pts[i + 1], pts[(i + 2).min(n - 1)]);
        for s in 0..segs {
            let t = s as f64 / segs as f64;
            let (t2, t3) = (t * t, t * t * t);
            out.push(
                0.5 * (2.0 * p1
                    + (p2 - p0) * t
                    + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
                    + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t3),
            );
        }
    }
    out.push(pts[n - 1]);
    out
}

/// The unit direction leaving a line or arc at end `at` into the curve, inferRelations.ts leaveDirection.
pub fn leave_direction(e: &Entity, at: i64) -> Option<DVec2> {
    let d = match e {
        Entity::Line { x1, y1, x2, y2, .. } => {
            let d = DVec2::new(x2 - x1, y2 - y1);
            if at == 0 {
                d
            } else {
                -d
            }
        }
        Entity::Arc { x1, y1, x2, y2, mx, my, .. } => {
            let (c, _) = e.as_round()?;
            let ccw = (mx - x1) * (y2 - my) - (my - y1) * (x2 - mx) > 0.0;
            let p = if at == 0 { DVec2::new(*x1, *y1) } else { DVec2::new(*x2, *y2) };
            let r = p - DVec2::new(c.x, c.y);
            let t = if ccw { DVec2::new(-r.y, r.x) } else { DVec2::new(r.y, -r.x) };
            if at == 0 {
                t
            } else {
                -t
            }
        }
        _ => return None,
    };
    (d.length_squared() > 1e-18).then(|| d.normalize())
}

/// The arc from `a` leaving along unit `dir` that ends at `b`, as a 3 point arc's middle point, None when `b` lies
/// straight ahead, inferRelations.ts tangentArcMid.
pub fn tangent_arc_mid(a: DVec2, dir: DVec2, b: DVec2) -> Option<DVec2> {
    let n = DVec2::new(-dir.y, dir.x);
    let ab = b - a;
    let den = 2.0 * n.dot(ab);
    // The arc bends a quarter as far as its end lies beside the tangent.
    if den.abs() < 8.0 * FLAT {
        return None;
    }
    let k = ab.length_squared() / den;
    let c = a + n * k;
    let tau = std::f64::consts::TAU;
    let (ta, tb) = ((a - c).y.atan2((a - c).x), (b - c).y.atan2((b - c).x));
    let sweep = if k > 0.0 { (tb - ta).rem_euclid(tau) } else { -(ta - tb).rem_euclid(tau) };
    Some(c + DVec2::from_angle(ta + sweep / 2.0) * k.abs())
}

/// A control point spline's control polygon, FundaCAD 1's controlPolygonObjects: its poles in order, back to the
/// first when it is closed.
pub fn control_polygon(e: &Value) -> Option<Vec<DVec2>> {
    let mut ring: Vec<DVec2> = e
        .get("poles")?
        .as_array()?
        .iter()
        .map(|q| Some(DVec2::new(q.get("x")?.as_f64()?, q.get("y")?.as_f64()?)))
        .collect::<Option<_>>()?;
    if ring.len() > 2 && e.get("closed").and_then(Value::as_bool) == Some(true) {
        ring.push(ring[0]);
    }
    (!ring.is_empty()).then_some(ring)
}

impl Editor {
    /// The tangent arc's way out of the start click: the direction and the line or arc it leaves.
    pub fn tangent_from(&self) -> Option<(DVec2, String)> {
        if !self.tangent_arc || self.tool != Tool::Arc {
            return None;
        }
        self.goes_on().map(|(dir, prev)| (dir, prev.id().into()))
    }

    /// The way out of the line or arc whose end the first click took, and that curve.
    pub(super) fn goes_on(&self) -> Option<(DVec2, &Entity)> {
        let Some(Ref::Point { entity, at }) = &self.clicks.first()?.r else { return None };
        if *at > 1 {
            return None;
        }
        let prev = self.solved.entities.iter().find(|e| e.id() == entity)?;
        Some((-leave_direction(prev, *at)?, prev))
    }

    /// A again while the Arc tool is armed.
    pub fn toggle_tangent_arc(&mut self) {
        self.tangent_arc = !self.tangent_arc;
    }

    /// The preview of the tools here, None for the others.
    pub fn draw_preview(&self, a: DVec2, end: DVec2) -> Option<Option<Value>> {
        let line = |a: DVec2, b: DVec2| json!({"type": "line", "x1": a.x, "y1": a.y, "x2": b.x, "y2": b.y});
        let circle = |(c, r): (DVec2, f64)| json!({"type": "circle", "x": c.x, "y": c.y, "radius": r});
        let pts = |ps: Vec<DVec2>| ps.iter().map(|p| json!({"x": p.x, "y": p.y})).collect::<Vec<_>>();
        let n = self.clicks.len();
        Some(match self.tool {
            Tool::Arc if n == 1 => {
                let (dir, _) = self.tangent_from()?;
                let m = tangent_arc_mid(a, dir, end);
                m.map(|m| json!({"type": "arc", "x1": a.x, "y1": a.y, "x2": end.x, "y2": end.y, "mx": m.x, "my": m.y}))
            }
            Tool::CenterRectangle => {
                let s = center_rect(a, end);
                Some(json!({"type": "rectangle", "x": a.x, "y": a.y, "width": s.x, "height": s.y}))
            }
            Tool::Rectangle3 if n == 1 => Some(line(a, end)),
            Tool::Rectangle3 => rect3(a, self.clicks[1].p, end).map(|(c, w, h, ang)| {
                json!({"type": "rectangle", "x": c.x, "y": c.y, "width": w, "height": h, "angle": ang})
            }),
            Tool::Circle2 => Some(circle(circle2(a, end))),
            Tool::Circle3 if n == 1 => Some(line(a, end)),
            Tool::Circle3 => circle3(a, self.clicks[1].p, end).map(circle),
            Tool::Slot => Some(self.slot_to(a, end)),
            Tool::Ellipse => Some(self.ellipse_to(a, end)),
            Tool::Spline => {
                let mut ps: Vec<DVec2> = self.clicks.iter().map(|c| c.p).collect();
                ps.push(end);
                Some(json!({"type": "spline", "points": pts(ps)}))
            }
            Tool::Bspline => {
                let mut ps: Vec<DVec2> = self.clicks.iter().map(|c| c.p).collect();
                let closing = ps.len() >= 3 && ps[0].distance(end) <= self.pick_tol;
                if !closing {
                    ps.push(end);
                }
                Some(json!({"type": "bspline", "poles": pts(ps), "closed": closing}))
            }
            _ => return None,
        })
    }

    /// A click with one of the tools here, None for the others.
    pub fn draw_click(&mut self, at: Snap) -> Option<Option<String>> {
        let n = self.clicks.len();
        let p = at.p;
        Some(match self.tool {
            Tool::Point => {
                let id = self.add_entity("point", json!({"type": "point", "x": r3(p.x), "y": r3(p.y)}));
                self.finish(&id)
            }
            Tool::Spline => {
                if self.clicks.last().is_some_and(|l| l.p.distance(p) < 1e-3) {
                    return Some(self.finish_curve(false));
                }
                self.clicks.push(at);
                None
            }
            Tool::Bspline => {
                let tol = self.pick_tol;
                if n >= 3 && self.clicks[0].p.distance(p) <= tol {
                    return Some(self.finish_curve(true));
                }
                if self.clicks.last().is_some_and(|l| l.p.distance(p) <= tol) {
                    return Some(self.finish_curve(false));
                }
                self.clicks.push(at);
                None
            }
            Tool::Arc if n == 1 => {
                let (dir, prev) = self.tangent_from()?;
                let a = self.clicks[0].clone();
                let Some(m) = tangent_arc_mid(a.p, dir, p) else {
                    self.notice = Some(crate::i18n::t("sketch.mode.tangentArcStraight"));
                    return Some(None);
                };
                self.clicks.clear();
                let e = json!({"type": "arc", "x1": r3(a.p.x), "y1": r3(a.p.y), "x2": r3(p.x), "y2": r3(p.y), "mx": r3(m.x), "my": r3(m.y)});
                let id = self.add_entity("arc", e);
                self.relate(&id, 0, &a);
                self.relate(&id, 1, &at);
                self.push_soft(json!({"type": "tangent2", "a": id, "b": prev}));
                self.finish(&id)
            }
            _ if n == 0 => {
                if matches!(
                    self.tool,
                    Tool::CenterRectangle
                        | Tool::Rectangle3
                        | Tool::Circle2
                        | Tool::Circle3
                        | Tool::Slot
                        | Tool::Ellipse
                ) {
                    self.clicks.push(at);
                    return Some(None);
                }
                return None;
            }
            Tool::Ellipse => self.ellipse_click(at),
            Tool::CenterRectangle => {
                let c = self.clicks[0].p;
                let s = center_rect(c, p);
                if s.x < SMALLEST || s.y < SMALLEST {
                    self.too_small();
                    return Some(None);
                }
                self.clicks.clear();
                let e = json!({"type": "rectangle", "x": r3(c.x), "y": r3(c.y), "width": r3(s.x), "height": r3(s.y)});
                let id = self.add_entity("rect", e);
                self.keep_typed(&id, c);
                self.finish(&id)
            }
            Tool::Rectangle3 | Tool::Circle3 | Tool::Slot
                if n == 1 && (self.tool != Tool::Slot || self.slot_width().is_none()) =>
            {
                if self.clicks[0].p.distance(p) < SMALLEST {
                    self.too_small();
                    return Some(None);
                }
                self.clicks.push(at);
                None
            }
            Tool::Rectangle3 => {
                let (a, b) = (self.clicks[0].p, self.clicks[1].p);
                let Some((c, w, h, ang)) = rect3(a, b, p) else {
                    self.too_small();
                    return Some(None);
                };
                self.clicks.clear();
                let mut e = json!({"type": "rectangle", "x": r3(c.x), "y": r3(c.y), "width": r3(w), "height": r3(h)});
                if r3(ang) != 0.0 {
                    e["angle"] = json!(r3(ang));
                }
                let id = self.add_entity("rect", e);
                self.keep_typed(&id, a);
                self.finish(&id)
            }
            Tool::Circle2 => {
                let a = self.clicks[0].p;
                if a.distance(p) < 2.0 * SMALLEST {
                    self.too_small();
                    return Some(None);
                }
                self.clicks.clear();
                self.add_circle(circle2(a, p), a)
            }
            Tool::Circle3 => {
                let (a, b) = (self.clicks[0].p, self.clicks[1].p);
                let Some(c) = circle3(a, b, p) else {
                    self.notice = Some(crate::i18n::t("sketch.keys.straight"));
                    return Some(None);
                };
                self.clicks.clear();
                self.add_circle(c, a)
            }
            Tool::Slot => {
                let (a, b) = (self.clicks[0].p, self.clicks.get(1).map_or(p, |c| c.p));
                let w = self.slot_width().unwrap_or_else(|| 2.0 * slot_half(a, b, p));
                if a.distance(b) < SMALLEST || w < SMALLEST {
                    self.too_small();
                    return Some(None);
                }
                self.clicks.clear();
                let e =
                    json!({"type": "slot", "x1": r3(a.x), "y1": r3(a.y), "x2": r3(b.x), "y2": r3(b.y), "width": r3(w)});
                let id = self.add_entity("slot", e);
                self.finish(&id)
            }
            _ => return None,
        })
    }

    fn slot_width(&self) -> Option<f64> {
        self.dims_in.as_ref()?.held(super::dim_fields::Name::Width)
    }

    /// The slot in flight, a line along its axis until its width is known.
    pub fn slot_to(&self, a: DVec2, end: DVec2) -> Value {
        let b = self.clicks.get(1).map_or(end, |c| c.p);
        let half = (self.clicks.len() > 1).then(|| 2.0 * slot_half(a, b, end));
        let mut e = json!({"type": "line", "x1": a.x, "y1": a.y, "x2": b.x, "y2": b.y});
        if let Some(w) = self.slot_width().or(half) {
            (e["type"], e["width"]) = (json!("slot"), json!(w));
        }
        e
    }

    fn add_circle(&mut self, (c, r): (DVec2, f64), from: DVec2) -> Option<String> {
        if r < SMALLEST {
            return None;
        }
        let id = self.add_entity("circle", json!({"type": "circle", "x": r3(c.x), "y": r3(c.y), "radius": r3(r)}));
        self.keep_typed(&id, from);
        self.finish(&id)
    }

    /// Ends the spline being clicked, open or closed, the undo label when it made one.
    pub fn finish_curve(&mut self, closed: bool) -> Option<String> {
        let pts: Vec<Value> = self.clicks.drain(..).map(|c| json!({"x": r3(c.p.x), "y": r3(c.p.y)})).collect();
        match self.tool {
            Tool::Spline if pts.len() >= 2 => {
                let id = self.add_entity("spline", json!({"type": "spline", "points": pts}));
                self.finish(&id)
            }
            Tool::Bspline if pts.len() >= if closed { 3 } else { 2 } => {
                let mut e = json!({"type": "bspline", "poles": pts});
                if closed {
                    e["closed"] = json!(true);
                }
                let id = self.add_entity("bspline", e);
                let label = self.finish(&id);
                self.select_only(vec![id]);
                label
            }
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "draw_tests.rs"]
mod tests;
