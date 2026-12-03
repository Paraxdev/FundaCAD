//! Snapping and inference, FundaCAD 1's snap.ts and inferRelations.ts: points of existing shapes, alignment with them,
//! then the grid, and the relations a drawn shape keeps with what it snapped to.

use fundacad_sketch::Entity;
use glam::DVec2;
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Free,
    Grid,
    Endpoint,
    Midpoint,
    Center,
    Control,
    Curve,
    Align,
}

/// What a snapped point lies on: point `at` of `entity`, the middle of line `entity`, or anywhere on curve `entity`.
#[derive(Clone, Debug, PartialEq)]
pub enum Ref {
    Point { entity: String, at: i64 },
    Mid { line: String },
    Curve { entity: String },
}

/// A curve a pointOnCurve relation can hold a point to; an arc runs counterclockwise from `a0` to `a1`.
#[derive(Clone, Debug, PartialEq)]
pub enum Curve {
    Line { entity: String, a: DVec2, b: DVec2 },
    Circle { entity: String, c: DVec2, r: f64 },
    Arc { entity: String, c: DVec2, r: f64, a0: f64, a1: f64 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cand {
    pub p: DVec2,
    pub kind: Kind,
    pub priority: u8,
    pub r: Option<Ref>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Snap {
    pub p: DVec2,
    pub kind: Kind,
    pub r: Option<Ref>,
    /// The points the cursor lines up with, for the dotted guides.
    pub guides: Vec<DVec2>,
}

impl Snap {
    pub fn free(p: DVec2) -> Self {
        Self { p, kind: Kind::Free, r: None, guides: Vec::new() }
    }
}

pub const PIXEL_TOL: f64 = 10.0;

pub fn candidates(entities: &[Entity]) -> Vec<Cand> {
    let mut out = vec![Cand { p: DVec2::ZERO, kind: Kind::Center, priority: 95, r: None }];
    let mut add = |x: f64, y: f64, kind, priority, r| out.push(Cand { p: DVec2::new(x, y), kind, priority, r });
    let pt = |e: &str, at| Some(Ref::Point { entity: e.to_string(), at });
    for e in entities {
        match e {
            Entity::Line { id, x1, y1, x2, y2 } => {
                add(*x1, *y1, Kind::Endpoint, 100, pt(id, 0));
                add(*x2, *y2, Kind::Endpoint, 100, pt(id, 1));
                add((x1 + x2) / 2.0, (y1 + y2) / 2.0, Kind::Midpoint, 80, Some(Ref::Mid { line: id.clone() }));
            }
            Entity::Rectangle { id, x, y, width, height, angle } => {
                let c = fundacad_sketch::geom::rect_corners(*x, *y, *width, *height, *angle);
                for (k, q) in c.iter().enumerate() {
                    add(q.x, q.y, Kind::Endpoint, 100, pt(id, k as i64));
                    let b = c[(k + 1) % 4];
                    let mid = Some(Ref::Mid { line: format!("{id}~{k}") });
                    add((q.x + b.x) / 2.0, (q.y + b.y) / 2.0, Kind::Midpoint, 80, mid);
                }
                add(*x, *y, Kind::Center, 90, None);
            }
            Entity::Circle { id, x, y, .. } => add(*x, *y, Kind::Center, 90, pt(id, 0)),
            Entity::Arc { id, x1, y1, x2, y2, mx, my } => {
                add(*x1, *y1, Kind::Endpoint, 100, pt(id, 0));
                add(*x2, *y2, Kind::Endpoint, 100, pt(id, 1));
                add(*mx, *my, Kind::Midpoint, 80, None);
                if let Some((c, _)) = e.as_round() {
                    add(c.x, c.y, Kind::Center, 90, pt(id, 2));
                }
            }
            Entity::Spline { points, .. } => points.iter().for_each(|q| add(q.x, q.y, Kind::Endpoint, 100, None)),
            Entity::Bspline { poles, closed, .. } => {
                for (k, q) in poles.iter().enumerate() {
                    let end = !closed && (k == 0 || k + 1 == poles.len());
                    let (kind, priority) = if end { (Kind::Endpoint, 100) } else { (Kind::Control, 60) };
                    add(q.x, q.y, kind, priority, None);
                }
            }
            Entity::Point { id, x, y } => add(*x, *y, Kind::Endpoint, 110, pt(id, 0)),
            _ => {}
        }
    }
    out
}

pub fn curves(entities: &[Entity]) -> Vec<Curve> {
    let mut out = Vec::new();
    for e in entities {
        let entity = e.id().to_string();
        match e {
            Entity::Line { x1, y1, x2, y2, .. } => {
                out.push(Curve::Line { entity, a: DVec2::new(*x1, *y1), b: DVec2::new(*x2, *y2) })
            }
            Entity::Circle { x, y, radius, .. } => {
                out.push(Curve::Circle { entity, c: DVec2::new(*x, *y), r: *radius })
            }
            Entity::Arc { x1, y1, x2, y2, mx, my, .. } => {
                let Some((c, r)) = e.as_round() else { continue };
                let ang = |x: f64, y: f64| (y - c.y).atan2(x - c.x);
                let ccw = (mx - x1) * (y2 - my) - (my - y1) * (x2 - mx) > 0.0;
                let (a0, a1) = if ccw { (ang(*x1, *y1), ang(*x2, *y2)) } else { (ang(*x2, *y2), ang(*x1, *y1)) };
                out.push(Curve::Arc { entity, c: DVec2::new(c.x, c.y), r, a0, a1 });
            }
            _ => {}
        }
    }
    out
}

/// The nearest point of `cv` to `q`, None past an arc's ends.
pub fn nearest_on_curve(cv: &Curve, q: DVec2) -> Option<DVec2> {
    let (c, r) = match cv {
        Curve::Line { a, b, .. } => {
            let d = *b - *a;
            let l2 = d.length_squared();
            return (l2 >= 1e-18).then(|| *a + d * ((q - *a).dot(d) / l2).clamp(0.0, 1.0));
        }
        Curve::Circle { c, r, .. } | Curve::Arc { c, r, .. } => (*c, *r),
    };
    let v = q - c;
    let len = v.length();
    if len < 1e-12 || r.is_nan() || r <= 0.0 {
        return None;
    }
    if let Curve::Arc { a0, a1, .. } = cv {
        let tau = std::f64::consts::TAU;
        if (v.y.atan2(v.x) - a0).rem_euclid(tau) > (a1 - a0).rem_euclid(tau) {
            return None;
        }
    }
    Some(c + v / len * r)
}

fn curve_entity(cv: &Curve) -> &str {
    match cv {
        Curve::Line { entity, .. } | Curve::Circle { entity, .. } | Curve::Arc { entity, .. } => entity,
    }
}

/// Under Select only the anchors a click grabs get a marker, every other tool places a point and marks the lattice too.
pub fn shows_marker(select: bool, kind: Kind) -> bool {
    match kind {
        Kind::Free => false,
        _ if !select => true,
        k => matches!(k, Kind::Endpoint | Kind::Midpoint | Kind::Center | Kind::Control),
    }
}

/// The name beside a snapped anchor or a point on a curve.
pub fn tag(kind: Kind) -> Option<String> {
    use crate::i18n::{t, t_with, Arg};
    let named = |k: &str| t_with("sketch.snap.kind", &[("kind", Arg::Text(k.into()))]);
    match kind {
        Kind::Endpoint => Some(named("endpoint")),
        Kind::Midpoint => Some(named("midpoint")),
        Kind::Center => Some(named("center")),
        Kind::Control => Some(named("control")),
        Kind::Curve => Some(t("sketch.snap.onCurve")),
        Kind::Free | Kind::Grid | Kind::Align => None,
    }
}

/// The drawn grid's step, FundaCAD 1 snaps to the lattice on screen.
pub fn grid_step(px_per_mm: f64) -> f64 {
    super::grid::snap_step(1.0 / px_per_mm.max(1e-9))
}

/// The best snap of `raw` within `PIXEL_TOL` pixels: a point by priority then distance, else alignment with points,
/// else the grid. `skip` leaves out the point a drag holds.
pub fn snap(raw: DVec2, cands: &[Cand], curves: &[Curve], px_per_mm: f64, grid: bool) -> Snap {
    let tol = PIXEL_TOL / px_per_mm.max(1e-9);
    let mut best: Option<(&Cand, f64)> = None;
    let (mut ax, mut ay): (Option<(DVec2, f64)>, Option<(DVec2, f64)>) = (None, None);
    for c in cands {
        let d = c.p.distance(raw);
        if d <= tol && best.is_none_or(|(b, bd)| c.priority > b.priority || (c.priority == b.priority && d < bd)) {
            best = Some((c, d));
        }
        let dx = (c.p.x - raw.x).abs();
        if dx <= tol && ax.is_none_or(|(_, b)| dx < b) {
            ax = Some((c.p, dx));
        }
        let dy = (c.p.y - raw.y).abs();
        if dy <= tol && ay.is_none_or(|(_, b)| dy < b) {
            ay = Some((c.p, dy));
        }
    }
    if let Some((c, _)) = best {
        return Snap { p: c.p, kind: c.kind, r: c.r.clone(), guides: Vec::new() };
    }
    // As FC1, each axis takes the grid line only within reach of it, else the cursor would jump a whole cell.
    let step = grid_step(px_per_mm);
    let g = |v: f64| {
        let on = (v / step).round() * step;
        (grid && (on - v).abs() <= tol).then_some(on)
    };
    let (gx, gy) = (g(raw.x), g(raw.y));
    // On a curve ranks below points and above alignment; a lattice point on the curve is preferred over the foot, so a
    // line along the grid keeps the grid's coordinates.
    let on = curves
        .iter()
        .filter_map(|cv| Some((cv, nearest_on_curve(cv, raw)?)))
        .map(|(cv, f)| (cv, f, f.distance(raw)))
        .filter(|(_, _, d)| *d <= tol)
        .min_by(|a, b| a.2.total_cmp(&b.2));
    if let Some((cv, mut p, _)) = on {
        if gx.is_some() || gy.is_some() {
            let lattice = DVec2::new(gx.unwrap_or(p.x), gy.unwrap_or(p.y));
            if nearest_on_curve(cv, lattice).is_some_and(|b| b.distance(lattice) <= 1e-9 * step.max(1.0)) {
                p = lattice;
            }
        }
        return Snap {
            p,
            kind: Kind::Curve,
            r: Some(Ref::Curve { entity: curve_entity(cv).to_string() }),
            guides: Vec::new(),
        };
    }
    if ax.is_some() || ay.is_some() {
        let p = DVec2::new(ax.map_or(gx.unwrap_or(raw.x), |(p, _)| p.x), ay.map_or(gy.unwrap_or(raw.y), |(p, _)| p.y));
        return Snap {
            p,
            kind: Kind::Align,
            r: None,
            guides: [ax, ay].into_iter().flatten().map(|(p, _)| p).collect(),
        };
    }
    if gx.is_some() || gy.is_some() {
        let p = DVec2::new(gx.unwrap_or(raw.x), gy.unwrap_or(raw.y));
        return Snap { p, kind: Kind::Grid, r: None, guides: Vec::new() };
    }
    Snap::free(raw)
}

/// The relation a new shape's point `p` keeps with what it snapped to, FundaCAD 1's pointRelation.
pub fn point_relation(id: &str, p: i64, r: &Option<Ref>) -> Option<Value> {
    match r.as_ref()? {
        Ref::Point { entity, at } => {
            Some(json!({"type": "coincident", "e1": id, "p1": p, "e2": entity, "p2": at, "snap": true}))
        }
        Ref::Mid { line } => Some(json!({"type": "midpoint", "e": id, "p": p, "line": line})),
        Ref::Curve { entity } => Some(json!({"type": "pointOnCurve", "e": id, "p": p, "curve": entity})),
    }
}

/// The axis `infer_line_direction` reads in the line from `a` to `b`, and the end squared to it.
pub fn axis_of(a: DVec2, b: DVec2, step: f64, tol_deg: f64) -> Option<(&'static str, DVec2)> {
    if a.distance(b) < 1e-9 {
        return None;
    }
    match super::infer_line::infer_line_direction(a, b, step, tol_deg)? {
        "horizontal" => Some(("horizontal", DVec2::new(b.x, a.y))),
        k => Some((k, DVec2::new(a.x, b.y))),
    }
}
