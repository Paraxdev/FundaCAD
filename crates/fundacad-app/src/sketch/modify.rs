//! The modify tools' geometry, FundaCAD 1's sketch/modify.ts, mirror.ts and pattern.ts translated: trim, extend,
//! fillet, offset, reflect and translate. Shapes go in and come out as .funda JSON without ids.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::f64::consts::{PI, TAU};

use fundacad_sketch::geom::{ccw_delta, circumcenter, v};
use fundacad_sketch::Entity;
use glam::DVec2;
use serde_json::{json, Value};

fn d2(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// Something another curve is cut against: a sampled path or an exact circle.
#[derive(Clone, Debug)]
pub enum Cutter {
    Poly(Vec<DVec2>),
    Circle(DVec2, f64),
    Ellipse(super::oval::Oval),
}

/// Every curve but `skip` as a cutter, polygons included.
pub fn cutters(ents: &[Entity], polygons: &[(String, Vec<DVec2>)], skip: &str) -> Vec<Cutter> {
    let mut out: Vec<Cutter> = ents
        .iter()
        .filter(|e| e.id() != skip)
        .filter_map(|e| match e {
            Entity::Circle { x, y, radius, .. } => Some(Cutter::Circle(d2(*x, *y), *radius)),
            Entity::Ellipse { .. } => super::oval::Oval::of(e).map(Cutter::Ellipse),
            _ => super::regions::outline(e)
                .map(|mut o| {
                    o.push(o[0]);
                    o
                })
                .or_else(|| super::regions::path(e))
                .or_else(|| match e {
                    Entity::Projected { .. } => e.as_line_seg().map(|(a, b)| vec![d2(a.x, a.y), d2(b.x, b.y)]),
                    Entity::Spline { points, .. } => Some(points.iter().map(|p| d2(p.x, p.y)).collect()),
                    _ => None,
                })
                .map(Cutter::Poly),
        })
        .collect();
    out.extend(polygons.iter().filter(|(id, _)| id != skip).map(|(_, p)| {
        let mut p = p.clone();
        p.push(p[0]);
        Cutter::Poly(p)
    }));
    out
}

fn cross(a: DVec2, b: DVec2) -> f64 {
    a.x * b.y - a.y * b.x
}

/// Where segments a-b and c-d cross, ends included.
pub fn seg_intersect(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> Option<DVec2> {
    let (r, s) = (b - a, d - c);
    let den = cross(r, s);
    if den.abs() < 1e-12 {
        return None;
    }
    let t = cross(c - a, s) / den;
    let u = cross(c - a, r) / den;
    ((-1e-9..=1.0 + 1e-9).contains(&t) && (-1e-9..=1.0 + 1e-9).contains(&u)).then(|| a + r * t)
}

/// Where the infinite lines through a-b and c-d meet.
pub fn line_intersect(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> Option<DVec2> {
    let (r, s) = (b - a, d - c);
    let den = cross(r, s);
    (den.abs() > 1e-12).then(|| a + r * (cross(c - a, s) / den))
}

pub fn seg_circle_intersect(a: DVec2, b: DVec2, c: DVec2, r: f64) -> Vec<DVec2> {
    let d = b - a;
    let f = a - c;
    let (qa, qb, qc) = (d.dot(d), 2.0 * f.dot(d), f.dot(f) - r * r);
    let disc = qb * qb - 4.0 * qa * qc;
    if qa < 1e-18 || disc < 0.0 {
        return Vec::new();
    }
    let s = disc.sqrt();
    let mut out = Vec::new();
    for t in [(-qb - s) / (2.0 * qa), (-qb + s) / (2.0 * qa)] {
        if (-1e-9..=1.0 + 1e-9).contains(&t) && out.iter().all(|p: &DVec2| p.distance(a + d * t) > 1e-9) {
            out.push(a + d * t);
        }
    }
    out
}

pub fn circle_circle_intersect(c1: DVec2, r1: f64, c2: DVec2, r2: f64) -> Vec<DVec2> {
    let d = c1.distance(c2);
    if d < 1e-12 || d > r1 + r2 || d < (r1 - r2).abs() {
        return Vec::new();
    }
    let a = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
    let h = (r1 * r1 - a * a).max(0.0).sqrt();
    let u = (c2 - c1) / d;
    let m = c1 + u * a;
    let n = d2(-u.y, u.x) * h;
    if h < 1e-12 {
        vec![m]
    } else {
        vec![m + n, m - n]
    }
}

fn seg_hits(c: &Cutter, a: DVec2, b: DVec2) -> Vec<DVec2> {
    match c {
        Cutter::Circle(o, r) => seg_circle_intersect(a, b, *o, *r),
        Cutter::Ellipse(e) => e.seg_hits(a, b),
        Cutter::Poly(p) => p.windows(2).filter_map(|w| seg_intersect(a, b, w[0], w[1])).collect(),
    }
}

fn circle_hits(c: &Cutter, o: DVec2, r: f64) -> Vec<DVec2> {
    match c {
        Cutter::Circle(o2, r2) => circle_circle_intersect(o, r, *o2, *r2),
        Cutter::Ellipse(e) => e.circle_hits(o, r),
        Cutter::Poly(p) => p.windows(2).flat_map(|w| seg_circle_intersect(w[0], w[1], o, r)).collect(),
    }
}

fn param_on_seg(a: DVec2, b: DVec2, p: DVec2) -> f64 {
    let d = b - a;
    (p - a).dot(d) / d.length_squared().max(1e-18)
}

/// An arc's centre, radius, CCW start and CCW sweep, oriented so the through point lies inside the sweep.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArcGeom {
    pub c: DVec2,
    pub r: f64,
    pub start: f64,
    pub delta: f64,
}

pub fn arc_geom(a: DVec2, b: DVec2, m: DVec2) -> Option<ArcGeom> {
    let c = circumcenter(v(a.x, a.y), v(b.x, b.y), v(m.x, m.y))?;
    let c = d2(c.x, c.y);
    let ang = |p: DVec2| (p.y - c.y).atan2(p.x - c.x);
    let (s, e, t) = (ang(a), ang(b), ang(m));
    let r = c.distance(a);
    Some(if ccw_delta(s, t) <= ccw_delta(s, e) {
        ArcGeom { c, r, start: s, delta: ccw_delta(s, e) }
    } else {
        ArcGeom { c, r, start: e, delta: ccw_delta(e, s) }
    })
}

fn polar(c: DVec2, r: f64, a: f64) -> DVec2 {
    c + DVec2::from_angle(a) * r
}

pub fn arc_json(c: DVec2, r: f64, start: f64, delta: f64) -> Value {
    let (a, b, m) = (polar(c, r, start), polar(c, r, start + delta), polar(c, r, start + delta / 2.0));
    json!({"type": "arc", "x1": a.x, "y1": a.y, "x2": b.x, "y2": b.y, "mx": m.x, "my": m.y})
}

fn line_json(a: DVec2, b: DVec2) -> Value {
    json!({"type": "line", "x1": a.x, "y1": a.y, "x2": b.x, "y2": b.y})
}

/// The span between sorted cut parameters that holds `tc`.
fn span(sorted: &[f64], tc: f64) -> (f64, f64) {
    sorted.windows(2).find(|w| tc >= w[0] && tc <= w[1]).map_or((0.0, 1.0), |w| (w[0], w[1]))
}

fn sorted_params(mut ts: Vec<f64>) -> Vec<f64> {
    ts.push(0.0);
    ts.push(1.0);
    ts.sort_by(f64::total_cmp);
    ts.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    ts
}

/// Where a closed curve cut at the angles `angs` starts and how far it still runs once the span holding `tc` is gone.
pub fn keep_round(mut angs: Vec<f64>, tc: f64) -> Option<(f64, f64)> {
    angs.sort_by(f64::total_cmp);
    angs.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    if angs.len() < 2 {
        return None;
    }
    let n = angs.len();
    let (lo, hi) = (0..n)
        .map(|k| (angs[k], angs[(k + 1) % n]))
        .find(|(a, b)| ccw_delta(*a, tc) <= ccw_delta(*a, *b))
        .unwrap_or((angs[n - 1], angs[0]));
    let keep = ccw_delta(hi, lo);
    (keep >= 1e-3).then_some((hi, keep))
}

/// The pieces left once the clicked span up to its nearest crossings is gone: a line or arc keeps its outer pieces, a
/// circle or ellipse becomes what is left of it, a curve with no crossing or a rigid shape goes whole (an empty list).
pub fn trim(e: &Entity, cut: &[Cutter], click: DVec2) -> Vec<Value> {
    match e {
        Entity::Circle { x, y, radius, .. } => {
            let (c, r) = (d2(*x, *y), *radius);
            let turn = |p: DVec2| (p - c).to_angle().rem_euclid(TAU);
            let angs = cut.iter().flat_map(|k| circle_hits(k, c, r)).map(turn).collect();
            keep_round(angs, turn(click)).map(|(from, sweep)| arc_json(c, r, from, sweep)).into_iter().collect()
        }
        Entity::Ellipse { .. } => super::oval::Oval::of(e).map_or_else(Vec::new, |o| o.trim(cut, click)),
        Entity::Arc { x1, y1, x2, y2, mx, my, .. } => {
            let Some(g) = arc_geom(d2(*x1, *y1), d2(*x2, *y2), d2(*mx, *my)) else { return Vec::new() };
            let ts = cut
                .iter()
                .flat_map(|k| circle_hits(k, g.c, g.r))
                .map(|h| ccw_delta(g.start, (h.y - g.c.y).atan2(h.x - g.c.x)) / g.delta)
                .filter(|t| *t > 1e-4 && *t < 1.0 - 1e-4)
                .collect();
            let sorted = sorted_params(ts);
            if sorted.len() <= 2 {
                return Vec::new();
            }
            let tc = (ccw_delta(g.start, (click.y - g.c.y).atan2(click.x - g.c.x)) / g.delta).clamp(0.0, 1.0);
            let (lo, hi) = span(&sorted, tc);
            [(0.0, lo), (hi, 1.0)]
                .into_iter()
                .filter(|(a, b)| b - a > 1e-3)
                .map(|(a, b)| arc_json(g.c, g.r, g.start + a * g.delta, (b - a) * g.delta))
                .collect()
        }
        Entity::Line { x1, y1, x2, y2, .. } => {
            let (p1, p2) = (d2(*x1, *y1), d2(*x2, *y2));
            let ts = cut
                .iter()
                .flat_map(|k| seg_hits(k, p1, p2))
                .map(|h| param_on_seg(p1, p2, h))
                .filter(|t| *t > 1e-4 && *t < 1.0 - 1e-4)
                .collect();
            let sorted = sorted_params(ts);
            if sorted.len() <= 2 {
                return Vec::new();
            }
            let (lo, hi) = span(&sorted, param_on_seg(p1, p2, click).clamp(0.0, 1.0));
            let at = |t: f64| p1 + (p2 - p1) * t;
            [(0.0, lo), (hi, 1.0)]
                .into_iter()
                .filter(|(a, b)| b - a >= 1e-3)
                .map(|(a, b)| line_json(at(a), at(b)))
                .collect()
        }
        _ => Vec::new(),
    }
}

/// The line or arc with its end nearer the click run on to the nearest crossing, None when nothing lies ahead.
pub fn extend(e: &Entity, cut: &[Cutter], click: DVec2) -> Option<Value> {
    match e {
        Entity::Line { x1, y1, x2, y2, .. } => {
            let (p1, p2) = (d2(*x1, *y1), d2(*x2, *y2));
            let end2 = param_on_seg(p1, p2, click) >= 0.5;
            let dir = (p2 - p1).normalize_or_zero();
            let (far, far_end) = (p1 - dir * 1e5, p2 + dir * 1e5);
            let ts = cut.iter().flat_map(|k| seg_hits(k, far, far_end)).map(|h| param_on_seg(p1, p2, h));
            let best = if end2 {
                ts.filter(|t| *t > 1.0 + 1e-4).min_by(f64::total_cmp)?
            } else {
                ts.filter(|t| *t < -1e-4).max_by(f64::total_cmp)?
            };
            let np = p1 + (p2 - p1) * best;
            Some(if end2 { line_json(p1, np) } else { line_json(np, p2) })
        }
        Entity::Arc { x1, y1, x2, y2, mx, my, .. } => {
            let g = arc_geom(d2(*x1, *y1), d2(*x2, *y2), d2(*mx, *my))?;
            let near_end = ccw_delta(g.start, (click.y - g.c.y).atan2(click.x - g.c.x)) > g.delta / 2.0;
            let end = g.start + g.delta;
            let best = cut
                .iter()
                .flat_map(|k| circle_hits(k, g.c, g.r))
                .map(|h| (h.y - g.c.y).atan2(h.x - g.c.x))
                .filter(|a| ccw_delta(g.start, *a) > g.delta + 1e-6)
                .map(|a| if near_end { ccw_delta(end, a) } else { ccw_delta(a, g.start) })
                .filter(|gap| *gap > 1e-4 && *gap < TAU - g.delta - 1e-4)
                .min_by(f64::total_cmp)?;
            let start = if near_end { g.start } else { g.start - best };
            let mut out = arc_json(g.c, g.r, start, g.delta + best);
            let s0 = polar(g.c, g.r, g.start);
            if d2(*x1, *y1).distance(s0) > d2(*x2, *y2).distance(s0) {
                for (a, b) in [("x1", "x2"), ("y1", "y2")] {
                    let t = out[a].take();
                    out[a] = std::mem::replace(&mut out[b], t);
                }
            }
            Some(out)
        }
        _ => None,
    }
}

/// A fillet of radius `r` at the corner of two lines: each line cut back to its tangent point with its ends in their
/// own order, and the tangent arc.
#[derive(Clone, Debug, PartialEq)]
pub struct Fillet {
    pub a: (DVec2, DVec2),
    pub b: (DVec2, DVec2),
    pub arc: Value,
}

pub fn fillet(a: (DVec2, DVec2), b: (DVec2, DVec2), r: f64) -> Option<Fillet> {
    let corner = line_intersect(a.0, a.1, b.0, b.1)?;
    let far = |l: (DVec2, DVec2)| if l.0.distance(corner) >= l.1.distance(corner) { (l.0, true) } else { (l.1, false) };
    let ((af, a_start), (bf, b_start)) = (far(a), far(b));
    let (d1, d2v) = ((af - corner).normalize_or_zero(), (bf - corner).normalize_or_zero());
    let theta = d1.dot(d2v).clamp(-1.0, 1.0).acos();
    if theta < 1e-3 || PI - theta < 1e-3 {
        return None;
    }
    let tan = r / (theta / 2.0).tan();
    if tan > af.distance(corner) || tan > bf.distance(corner) {
        return None;
    }
    let (t1, t2) = (corner + d1 * tan, corner + d2v * tan);
    let center = corner + (d1 + d2v).normalize() * (r / (theta / 2.0).sin());
    let through = center + (corner - center).normalize() * r;
    let cut = |keep_start: bool, far: DVec2, t: DVec2| if keep_start { (far, t) } else { (t, far) };
    Some(Fillet {
        a: cut(a_start, af, t1),
        b: cut(b_start, bf, t2),
        arc: json!({"type": "arc", "x1": t1.x, "y1": t1.y, "x2": t2.x, "y2": t2.y, "mx": through.x, "my": through.y}),
    })
}

/// A chamfer `d` back from the corner of two lines: each line cut to its bevel point, ends kept in order, and the bevel.
pub fn chamfer(a: (DVec2, DVec2), b: (DVec2, DVec2), d: f64) -> Option<((DVec2, DVec2), (DVec2, DVec2), Value)> {
    let corner = line_intersect(a.0, a.1, b.0, b.1)?;
    let far = |l: (DVec2, DVec2)| if l.0.distance(corner) >= l.1.distance(corner) { (l.0, true) } else { (l.1, false) };
    let ((af, a_start), (bf, b_start)) = (far(a), far(b));
    let (d1, d2v) = ((af - corner).normalize_or_zero(), (bf - corner).normalize_or_zero());
    let theta = d1.dot(d2v).clamp(-1.0, 1.0).acos();
    if theta < 1e-3 || PI - theta < 1e-3 || d > af.distance(corner) || d > bf.distance(corner) {
        return None;
    }
    let (t1, t2) = (corner + d1 * d, corner + d2v * d);
    let cut = |keep_start: bool, far: DVec2, t: DVec2| if keep_start { (far, t) } else { (t, far) };
    Some((cut(a_start, af, t1), cut(b_start, bf, t2), line_json(t1, t2)))
}

/// The line or arc split in two at the click, a circle or ellipse opened there into one near full curve, FundaCAD 1's
/// breakAt.
pub fn break_at(e: &Entity, click: DVec2) -> Vec<Value> {
    match e {
        Entity::Line { x1, y1, x2, y2, .. } => {
            let (p1, p2) = (d2(*x1, *y1), d2(*x2, *y2));
            let m = p1 + (p2 - p1) * param_on_seg(p1, p2, click).clamp(0.02, 0.98);
            vec![line_json(p1, m), line_json(m, p2)]
        }
        Entity::Circle { x, y, radius, .. } => {
            let c = d2(*x, *y);
            let gap = 1e-3;
            vec![arc_json(c, *radius, (click.y - c.y).atan2(click.x - c.x) + gap, TAU - 2.0 * gap)]
        }
        Entity::Ellipse { .. } => super::oval::Oval::of(e).map(|o| o.break_at(click)).into_iter().collect(),
        Entity::Arc { x1, y1, x2, y2, mx, my, .. } => {
            let Some(g) = arc_geom(d2(*x1, *y1), d2(*x2, *y2), d2(*mx, *my)) else { return Vec::new() };
            let s = ccw_delta(g.start, (click.y - g.c.y).atan2(click.x - g.c.x));
            // A click just before the start wraps to nearly TAU and would break at the far end.
            let s = if s > g.delta && s - g.delta > (TAU - g.delta) / 2.0 { 0.0 } else { s };
            let t = (s / g.delta).clamp(0.02, 0.98);
            vec![
                arc_json(g.c, g.r, g.start, t * g.delta),
                arc_json(g.c, g.r, g.start + t * g.delta, (1.0 - t) * g.delta),
            ]
        }
        _ => Vec::new(),
    }
}

fn num(e: &Value, k: &str) -> f64 {
    e.get(k).and_then(Value::as_f64).unwrap_or(0.0)
}

fn pt(e: &Value, kx: &str, ky: &str) -> DVec2 {
    d2(num(e, kx), num(e, ky))
}

fn pts(e: &Value, k: &str) -> Vec<DVec2> {
    e.get(k).and_then(Value::as_array).map_or_else(Vec::new, |a| a.iter().map(|p| pt(p, "x", "y")).collect())
}

fn ty(e: &Value) -> &str {
    e.get("type").and_then(Value::as_str).unwrap_or_default()
}

fn oval(e: &Value) -> super::oval::Oval {
    let u = DVec2::from_angle(num(e, "angle").to_radians());
    super::oval::Oval { c: pt(e, "x", "y"), u, rx: num(e, "rx"), ry: num(e, "ry") }
}

fn polygon_corners(e: &Value) -> Vec<DVec2> {
    let n = num(e, "sides").round().max(3.0) as usize;
    let (c, r, a) = (pt(e, "x", "y"), num(e, "radius"), num(e, "angle").to_radians());
    (0..n).map(|k| polar(c, r, a + k as f64 / n as f64 * TAU)).collect()
}

fn dist_to_seg(a: DVec2, b: DVec2, p: DVec2) -> f64 {
    (a + (b - a) * param_on_seg(a, b, p).clamp(0.0, 1.0)).distance(p)
}

fn left_of(a: DVec2, b: DVec2, p: DVec2) -> f64 {
    let d = b - a;
    let len = d.length();
    if len < 1e-9 {
        0.0
    } else {
        cross(d, p - a) / len
    }
}

/// The offset distance that puts the copy under `p`: positive outward for a closed shape, left of the stored direction
/// for a line or spline.
pub fn signed_offset_at(e: &Value, p: DVec2) -> Option<f64> {
    Some(match ty(e) {
        "line" => left_of(pt(e, "x1", "y1"), pt(e, "x2", "y2"), p),
        "circle" => pt(e, "x", "y").distance(p) - num(e, "radius"),
        "arc" => {
            let g = arc_geom(pt(e, "x1", "y1"), pt(e, "x2", "y2"), pt(e, "mx", "my"))?;
            g.c.distance(p) - g.r
        }
        "ellipse" => oval(e).signed_gap(p),
        "rectangle" => {
            let dx = (p.x - num(e, "x")).abs() - num(e, "width") / 2.0;
            let dy = (p.y - num(e, "y")).abs() - num(e, "height") / 2.0;
            if dx > 0.0 || dy > 0.0 {
                dx.max(0.0).hypot(dy.max(0.0))
            } else {
                dx.max(dy)
            }
        }
        "polygon" => {
            let c = polygon_corners(e);
            (0..c.len()).map(|i| -left_of(c[i], c[(i + 1) % c.len()], p)).fold(f64::NEG_INFINITY, f64::max)
        }
        "slot" => dist_to_seg(pt(e, "x1", "y1"), pt(e, "x2", "y2"), p) - num(e, "width") / 2.0,
        "spline" => {
            let line = pts(e, "points");
            line.windows(2)
                .map(|w| (dist_to_seg(w[0], w[1], p), left_of(w[0], w[1], p)))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(d, side)| if side < 0.0 { -d } else { d })?
        }
        _ => return None,
    })
}

/// The offset copy of a shape and whether the offset constraint can tie it to the source (rigid shapes cannot), None
/// when the distance collapses it or the type has no offset.
pub fn offset(e: &Value, dist: f64) -> Option<(Value, bool)> {
    match ty(e) {
        "rectangle" => {
            let (w, h) = (num(e, "width") + 2.0 * dist, num(e, "height") + 2.0 * dist);
            let mut c = json!({"type": "rectangle", "x": num(e, "x"), "y": num(e, "y"), "width": w, "height": h});
            let angle = num(e, "angle");
            if angle != 0.0 {
                c["angle"] = json!(angle);
            }
            (w > 1e-3 && h > 1e-3).then_some((c, angle == 0.0))
        }
        "circle" => {
            let r = num(e, "radius") + dist;
            (r > 1e-3).then(|| (json!({"type": "circle", "x": num(e, "x"), "y": num(e, "y"), "radius": r}), true))
        }
        "ellipse" => oval(e).offset(dist).map(|c| (c, false)),
        "line" => {
            let (a, b) = (pt(e, "x1", "y1"), pt(e, "x2", "y2"));
            let d = (b - a).normalize_or_zero();
            let n = d2(-d.y, d.x) * dist;
            Some((line_json(a + n, b + n), true))
        }
        "arc" => {
            let g = arc_geom(pt(e, "x1", "y1"), pt(e, "x2", "y2"), pt(e, "mx", "my"))?;
            (g.r + dist > 1e-3).then(|| (arc_json(g.c, g.r + dist, g.start, g.delta), true))
        }
        "spline" => {
            let points = shift_spline(pts(e, "points"), dist)?;
            Some((spline_json(&points), false))
        }
        "polygon" => {
            let n = num(e, "sides").round().max(3.0);
            let r = num(e, "radius") + dist / (PI / n).cos();
            let c = json!({"type": "polygon", "x": num(e, "x"), "y": num(e, "y"), "radius": r, "sides": e["sides"], "angle": num(e, "angle")});
            (r > 1e-3).then_some((c, false))
        }
        "slot" => {
            let mut c = e.clone();
            let w = num(e, "width") + 2.0 * dist;
            c["width"] = json!(w);
            (w > 1e-3).then_some((c, false))
        }
        _ => None,
    }
}

fn shift_spline(mut points: Vec<DVec2>, dist: f64) -> Option<Vec<DVec2>> {
    points.dedup_by(|a, b| a.distance(*b) < 1e-9);
    let n = points.len();
    if n < 2 {
        return None;
    }
    let closed = n > 3 && points[0].distance(points[n - 1]) < 1e-9;
    Some(
        (0..n)
            .map(|i| {
                let prev = if i == 0 && closed { n - 2 } else { i.saturating_sub(1) };
                let next = if i + 1 == n && closed { 1 } else { (i + 1).min(n - 1) };
                let d = (points[next] - points[prev]).normalize_or_zero();
                points[i] + d2(-d.y, d.x) * dist
            })
            .collect(),
    )
}

pub(super) fn spline_json(points: &[DVec2]) -> Value {
    let points: Vec<Value> = points.iter().map(|p| json!({"x":p.x,"y":p.y})).collect();
    json!({"type":"spline","points":points})
}

/// One curve of an offset chain: its source's index, the copy and whether the copy's radius moves by -value.
#[derive(Clone, Debug, PartialEq)]
pub struct ChainPiece {
    pub src: usize,
    pub shape: Value,
    pub flip: bool,
}

/// A chain member in walk order. `ccw` is for arcs: whether the walk runs along the arc's CCW sweep.
#[derive(Clone, Copy, Debug)]
struct Member {
    i: usize,
    from: DVec2,
    to: DVec2,
    ccw: bool,
    arc: Option<ArcGeom>,
}

#[derive(Debug)]
enum Off {
    Spline { src: usize, points: Vec<DVec2>, a: DVec2, b: DVec2, lo: f64, hi: f64 },
    Line { src: usize, a: DVec2, b: DVec2, dir: DVec2 },
    Arc { src: usize, a: DVec2, b: DVec2, c: DVec2, r: f64, ccw: bool, flip: bool },
}

#[path = "spline_join.rs"]
mod spline_join;

/// Past this multiple of the distance a corner is left butted, nearly collinear lines meet arbitrarily far away.
const MITER_LIMIT: f64 = 4.0;

fn ends(e: &Value) -> (DVec2, DVec2) {
    if let Some(ps) = e["points"].as_array().filter(|ps| !ps.is_empty()) {
        return (pt(&ps[0], "x", "y"), pt(&ps[ps.len() - 1], "x", "y"));
    }
    (pt(e, "x1", "y1"), pt(e, "x2", "y2"))
}

fn is_chain(e: &Value) -> bool {
    matches!(ty(e), "line" | "arc")
        || (ty(e) == "spline" && e["points"].as_array().is_some_and(|p| p.len() >= 2) && {
            let (a, b) = ends(e);
            key(a) != key(b)
        })
}

type Key = (i64, i64);

fn key(p: DVec2) -> Key {
    fundacad_sketch::geom::coinc_key(p.x, p.y)
}

/// Walk the chain through `index` and report whether it closes. Skip lone curves and junctions.
fn chain_walk(shapes: &[Value], index: usize) -> Option<(Vec<Member>, bool)> {
    if !shapes.get(index).is_some_and(is_chain) {
        return None;
    }
    let mut touch: HashMap<Key, Vec<usize>> = HashMap::new();
    for (i, e) in shapes.iter().enumerate().filter(|(_, e)| is_chain(e)) {
        let (a, b) = ends(e);
        for k in [key(a), key(b)] {
            touch.entry(k).or_default().push(i);
        }
    }
    let mut comp = BTreeSet::new();
    let mut stack = vec![index];
    while let Some(i) = stack.pop() {
        if !comp.insert(i) {
            continue;
        }
        let (a, b) = ends(&shapes[i]);
        for k in [key(a), key(b)] {
            let arr = &touch[&k];
            if arr.len() > 2 {
                return None;
            }
            stack.extend(arr.iter().filter(|&&j| j != i));
        }
    }
    if comp.len() < 2 {
        return None;
    }
    let free = |p: DVec2| touch[&key(p)].len() == 1;
    let start = comp.iter().find_map(|&i| {
        let (a, b) = ends(&shapes[i]);
        if free(a) {
            Some((i, key(a)))
        } else if free(b) {
            Some((i, key(b)))
        } else {
            None
        }
    });
    let closed = start.is_none();
    let (mut cur, mut cur_key) = start.unwrap_or_else(|| {
        let i = comp.first().copied().unwrap_or(index);
        (i, key(ends(&shapes[i]).0))
    });
    let mut path = Vec::new();
    let mut used = HashSet::new();
    while used.insert(cur) {
        let e = &shapes[cur];
        let (p1, p2) = ends(e);
        let (from, to) = if key(p1) == cur_key { (p1, p2) } else { (p2, p1) };
        let (mut ccw, mut arc) = (true, None);
        if ty(e) == "arc" {
            let g = arc_geom(p1, p2, pt(e, "mx", "my"))?;
            let s = polar(g.c, g.r, g.start);
            ccw = from.distance(s) <= to.distance(s);
            arc = Some(g);
        }
        path.push(Member { i: cur, from, to, ccw, arc });
        cur_key = key(to);
        match touch[&cur_key].iter().find(|&&j| j != cur && !used.contains(&j)) {
            Some(&j) => cur = j,
            None => break,
        }
    }
    (path.len() >= 2).then_some((path, closed))
}

/// The indices of the chain through `index`, or just `index` for a lone curve or a junction.
pub fn chain_members(shapes: &[Value], index: usize) -> Vec<usize> {
    chain_walk(shapes, index).map_or_else(|| vec![index], |(p, _)| p.iter().map(|m| m.i).collect())
}

fn line_circle_intersect(a: DVec2, b: DVec2, c: DVec2, r: f64) -> Vec<DVec2> {
    let d = b - a;
    let f = a - c;
    let (qa, qb, qc) = (d.dot(d), 2.0 * f.dot(d), f.dot(f) - r * r);
    let disc = qb * qb - 4.0 * qa * qc;
    if qa < 1e-18 || disc < 0.0 {
        return Vec::new();
    }
    let s = disc.sqrt();
    vec![a + d * ((-qb - s) / (2.0 * qa)), a + d * ((-qb + s) / (2.0 * qa))]
}

/// A CW sweep comes out as the same arc from the other end, an arc carries no direction.
fn arc_from_ends(c: DVec2, r: f64, a: DVec2, b: DVec2, ccw: bool) -> Option<Value> {
    let ang = |p: DVec2| (p.y - c.y).atan2(p.x - c.x);
    let (s, e) = (ang(a), ang(b));
    let delta = if ccw { ccw_delta(s, e) } else { ccw_delta(e, s) };
    (delta >= 1e-9).then(|| arc_json(c, r, if ccw { s } else { e }, delta))
}

/// Offset the whole chain, using the picked curve's sign for the distance.
/// A spline chain with a gap or a collapsed member has no safe offset.
pub fn offset_chain(shapes: &[Value], index: usize, dist: f64) -> Option<Vec<ChainPiece>> {
    let (path, closed) = chain_walk(shapes, index)?;
    let has_spline = path.iter().any(|m| ty(&shapes[m.i]) == "spline");
    let value = dist;
    let mut dist = dist;
    if let Some(m) = path.iter().find(|m| m.i == index) {
        let backwards = m.from.distance(ends(&shapes[m.i]).0) > 1e-9;
        if if m.arc.is_none() { backwards } else { m.ccw } {
            dist = -dist;
        }
    }
    // Members shift left of the walk, the left normal of a CCW arc points at its centre.
    let offset_one = |m: &Member| -> Option<Off> {
        if ty(&shapes[m.i]) == "spline" {
            let mut points = pts(&shapes[m.i], "points");
            if key(points[0]) != key(m.from) {
                points.reverse();
            }
            let points = shift_spline(points, dist)?;
            let last = points.len() - 1;
            return Some(Off::Spline { src: m.i, a: points[0], b: points[last], lo: 0., hi: last as f64, points });
        }
        let Some(g) = m.arc else {
            let dir = (m.to - m.from).normalize_or_zero();
            let n = d2(-dir.y, dir.x) * dist;
            return Some(Off::Line { src: m.i, a: m.from + n, b: m.to + n, dir });
        };
        let dr = if m.ccw { -dist } else { dist };
        let r = g.r + dr;
        if r < 1e-3 {
            return None;
        }
        let at = |p: DVec2| polar(g.c, r, (p.y - g.c.y).atan2(p.x - g.c.x));
        Some(Off::Arc { src: m.i, a: at(m.from), b: at(m.to), c: g.c, r, ccw: m.ccw, flip: (dr - value).abs() > 1e-12 })
    };
    let join = |a: &mut Off, b: &mut Off, corner: DVec2| {
        let ok = spline_join::join(a, b, corner, MITER_LIMIT * dist.abs() + 1e-9);
        (ok || !has_spline).then_some(())
    };
    // An inward offset past the smallest feature turns lines backwards, those are dropped and the gap joined again.
    let mut live = path.clone();
    let mut offs: Vec<Off> = Vec::new();
    for _ in 0..=path.len() {
        let built: Vec<Option<Off>> = live.iter().map(offset_one).collect();
        if has_spline && built.iter().any(Option::is_none) {
            return None;
        }
        live = live.iter().zip(&built).filter(|(_, o)| o.is_some()).map(|(m, _)| *m).collect();
        offs = built.into_iter().flatten().collect();
        if offs.is_empty() {
            return None;
        }
        let last = offs.len() - 1;
        for k in 0..last {
            let (l, r) = offs.split_at_mut(k + 1);
            join(&mut l[k], &mut r[0], live[k].to)?;
        }
        if closed && last > 0 {
            let (l, r) = offs.split_at_mut(last);
            join(&mut r[0], &mut l[0], live[last].to)?;
        }
        let reversed: Vec<usize> = offs
            .iter()
            .enumerate()
            .filter(|(_, o)| matches!(o, Off::Line { a, b, dir, .. } if (*b - *a).dot(*dir) < 0.0))
            .map(|(k, _)| k)
            .collect();
        if reversed.is_empty() {
            break;
        }
        if has_spline {
            return None;
        }
        live = live.iter().enumerate().filter(|(k, _)| !reversed.contains(k)).map(|(_, m)| *m).collect();
        if live.is_empty() {
            return None;
        }
    }
    let pieces: Vec<ChainPiece> =
        offs.into_iter()
            .filter_map(|o| match o {
                Off::Spline { src, points, a, b, lo, hi } => spline_join::trim(points, a, b, lo, hi)
                    .map(|p| ChainPiece { src, shape: spline_json(&p), flip: false }),
                Off::Line { src, a, b, .. } => Some(ChainPiece { src, shape: line_json(a, b), flip: false }),
                Off::Arc { src, a, b, c, r, ccw, flip } => {
                    arc_from_ends(c, r, a, b, ccw).map(|shape| ChainPiece { src, shape, flip })
                }
            })
            .collect();
    (!pieces.is_empty() && (!has_spline || pieces.len() == path.len())).then_some(pieces)
}

/// Every point of a shape through `f`, the angle of a rectangle, polygon or ellipse through `turn`.
fn map_points(e: &Value, f: impl Fn(DVec2) -> DVec2, turn: impl Fn(f64) -> f64) -> Value {
    let mut out = e.clone();
    for (kx, ky) in [("x1", "y1"), ("x2", "y2"), ("mx", "my"), ("x", "y")] {
        if e.get(kx).and_then(Value::as_f64).is_some() && e.get(ky).and_then(Value::as_f64).is_some() {
            let q = f(pt(e, kx, ky));
            out[kx] = json!(q.x);
            out[ky] = json!(q.y);
        }
    }
    for k in ["points", "poles"] {
        if e.get(k).is_some() {
            out[k] = Value::Array(pts(e, k).into_iter().map(&f).map(|q| json!({"x": q.x, "y": q.y})).collect());
        }
    }
    if matches!(ty(e), "rectangle" | "polygon" | "ellipse") {
        let a = turn(num(e, "angle"));
        if a == 0.0 && ty(e) != "polygon" {
            if let Some(o) = out.as_object_mut() {
                o.remove("angle");
            }
        } else {
            out["angle"] = json!(a);
        }
    }
    out
}

pub fn reflect_point(p: DVec2, a: DVec2, b: DVec2) -> DVec2 {
    let foot = a + (b - a) * param_on_seg(a, b, p);
    foot * 2.0 - p
}

/// The mirror image across the line through a and b.
pub fn reflect(e: &Value, a: DVec2, b: DVec2) -> Value {
    let theta = (b.y - a.y).atan2(b.x - a.x).to_degrees();
    let period = if matches!(ty(e), "rectangle" | "ellipse") { 180.0 } else { 360.0 };
    map_points(e, |p| reflect_point(p, a, b), |deg| (2.0 * theta - deg).rem_euclid(period))
}

pub fn translate(e: &Value, d: DVec2) -> Value {
    map_points(e, |p| p + d, |deg| deg)
}

pub fn rotate_point(p: DVec2, c: DVec2, deg: f64) -> DVec2 {
    c + DVec2::from_angle(deg.to_radians()).rotate(p - c)
}

/// The shape turned `deg` degrees counterclockwise about c. A rectangle, polygon or ellipse keeps an explicit angle so
/// writing the result over the old one replaces it.
pub fn rotate(e: &Value, c: DVec2, deg: f64) -> Value {
    let period = if ty(e) == "ellipse" { 180.0 } else { 360.0 };
    let mut out = map_points(e, |p| rotate_point(p, c, deg), |a| (a + deg).rem_euclid(period));
    if matches!(ty(e), "rectangle" | "polygon" | "ellipse") && out.get("angle").is_none() {
        out["angle"] = json!(0.0);
    }
    if ty(e) == "text" {
        out["angle"] = json!((num(e, "angle") + deg).rem_euclid(360.0));
    }
    out
}

/// The lengths a scale changes.
pub const SIZE_KEYS: [&str; 6] = ["radius", "width", "height", "boxWidth", "rx", "ry"];

/// The shape scaled by f about c, its lengths with it.
pub fn scale(e: &Value, c: DVec2, f: f64) -> Value {
    let mut out = map_points(e, |p| c + (p - c) * f, |a| a);
    for k in SIZE_KEYS {
        if let Some(v) = e.get(k).and_then(Value::as_f64) {
            out[k] = json!(v * f);
        }
    }
    out
}

/// sketchMoveTarget.ts Similarity2D about `pivot`: scaled by `f`, turned `angle` degrees, then slid by `t`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Similarity {
    pub pivot: DVec2,
    pub f: f64,
    pub angle: f64,
    pub t: DVec2,
}

impl Similarity {
    pub fn identity(pivot: DVec2) -> Self {
        Similarity { pivot, f: 1.0, angle: 0.0, t: DVec2::ZERO }
    }

    fn sized(&self) -> bool {
        (self.f - 1.0).abs() > 1e-9
    }

    fn turned(&self) -> bool {
        self.angle.abs() > 1e-9
    }

    pub fn is_identity(&self) -> bool {
        !self.sized() && !self.turned() && self.t.length() <= 1e-9
    }

    pub fn apply(&self, e: &Value) -> Value {
        let mut out = e.clone();
        if self.sized() {
            out = scale(&out, self.pivot, self.f);
        }
        if self.turned() {
            out = rotate(&out, self.pivot, self.angle);
        }
        if self.t.length() > 1e-9 {
            out = translate(&out, self.t);
        }
        out
    }

    /// The keys besides points it changes, all a commit writes back so links on the rest survive.
    pub fn keys(&self) -> Vec<&'static str> {
        let mut k = Vec::new();
        if self.turned() {
            k.push("angle");
        }
        if self.sized() {
            k.extend(SIZE_KEYS);
        }
        k
    }
}

#[cfg(test)]
#[path = "modify_tests.rs"]
mod tests;
