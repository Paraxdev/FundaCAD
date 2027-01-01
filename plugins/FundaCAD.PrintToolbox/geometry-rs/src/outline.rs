//! A flat loop of straight lines and round arcs, read from a wire, moved out or in, and built again.

use std::f64::consts::{PI, TAU};

use crate::fundacad::plugin::types::Curve;
use crate::g::{self, V};
use crate::{kernel, Shape};

pub type P = (f64, f64);

const SAME: f64 = 1e-4;
const ARC_STEPS: usize = 48;

fn sub(a: P, b: P) -> P {
    (a.0 - b.0, a.1 - b.1)
}

fn along(a: P, d: P, s: f64) -> P {
    (a.0 + d.0 * s, a.1 + d.1 * s)
}

fn cross(a: P, b: P) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

fn dot(a: P, b: P) -> f64 {
    a.0 * b.0 + a.1 * b.1
}

fn len(a: P) -> f64 {
    a.0.hypot(a.1)
}

fn dir(a: P, b: P) -> P {
    let d = sub(b, a);
    let l = len(d).max(1e-300);
    (d.0 / l, d.1 / l)
}

/// The right hand side of a direction, which is outward on a counterclockwise loop.
fn right(t: P) -> P {
    (t.1, -t.0)
}

/// A plane with its axes, `n` out of the material.
#[derive(Clone, Copy)]
pub struct Frame {
    pub o: V,
    pub x: V,
    pub y: V,
    pub n: V,
}

impl Frame {
    pub fn new(o: V, n: V) -> Frame {
        let (x, y) = g::perp_frame(n);
        Frame { o, x, y, n }
    }

    pub fn flat(&self, p: V) -> P {
        let d = g::sub(p, self.o);
        (g::dot(d, self.x), g::dot(d, self.y))
    }

    pub fn at(&self, p: P, h: f64) -> V {
        g::lin(self.o, &[(p.0, self.x), (p.1, self.y), (h, self.n)])
    }
}

#[derive(Clone, Copy, Debug)]
pub enum El {
    Line { a: P, b: P },
    Arc { c: P, r: f64, from: f64, sweep: f64 },
}

fn polar(c: P, r: f64, a: f64) -> P {
    (c.0 + r * a.cos(), c.1 + r * a.sin())
}

fn angle(c: P, p: P) -> f64 {
    (p.1 - c.1).atan2(p.0 - c.0)
}

impl El {
    pub fn start(&self) -> P {
        self.at(0.0)
    }

    pub fn end(&self) -> P {
        self.at(1.0)
    }

    fn at(&self, f: f64) -> P {
        match *self {
            El::Line { a, b } => along(a, sub(b, a), f),
            El::Arc { c, r, from, sweep } => polar(c, r, from + sweep * f),
        }
    }

    fn tangent(&self, f: f64) -> P {
        match *self {
            El::Line { a, b } => dir(a, b),
            El::Arc { from, sweep, .. } => {
                let a = from + sweep * f;
                let s = sweep.signum();
                (-a.sin() * s, a.cos() * s)
            }
        }
    }

    fn turned(&self) -> El {
        match *self {
            El::Line { a, b } => El::Line { a: b, b: a },
            El::Arc { c, r, from, sweep } => El::Arc { c, r, from: from + sweep, sweep: -sweep },
        }
    }

    fn steps(&self) -> usize {
        match self {
            El::Line { .. } => 1,
            El::Arc { sweep, .. } => ((sweep.abs() / TAU * ARC_STEPS as f64 * 2.0).ceil() as usize).max(4),
        }
    }

    fn distance(&self, p: P) -> f64 {
        match *self {
            El::Line { a, b } => {
                let d = sub(b, a);
                let f = (dot(sub(p, a), d) / dot(d, d).max(1e-300)).clamp(0.0, 1.0);
                len(sub(p, along(a, d, f)))
            }
            El::Arc { c, r, from, sweep } => {
                let turn = (angle(c, p) - from) * sweep.signum();
                if turn.rem_euclid(TAU) <= sweep.abs() {
                    (len(sub(p, c)) - r).abs()
                } else {
                    len(sub(p, self.start())).min(len(sub(p, self.end())))
                }
            }
        }
    }

    /// Twice the area between this element and the origin.
    fn swept_area(&self) -> f64 {
        match *self {
            El::Line { a, b } => cross(a, b),
            El::Arc { r, sweep, .. } => cross(self.start(), self.end()) + r * r * (sweep - sweep.sin()),
        }
    }
}

pub enum Unread {
    /// An edge that is neither straight nor round.
    Curved,
    /// Edges that do not close into one loop.
    Open,
}

/// A closed loop, its elements end to end and counterclockwise about the frame's normal.
#[derive(Clone, Debug)]
pub struct Loop {
    pub els: Vec<El>,
}

fn element(e: &Shape, f: &Frame) -> Result<El, Unread> {
    let p = |t: f64| e.point_at(t).map(|p| f.flat(p)).ok_or(Unread::Curved);
    let (a, m, b) = (p(0.0)?, p(0.5)?, p(1.0)?);
    match e.curve() {
        Curve::Line(_) => Ok(El::Line { a, b }),
        Curve::Circle(k) => {
            let c = f.flat(k.center);
            let from = angle(c, a);
            let half = (angle(c, m) - from).rem_euclid(TAU);
            let whole = if len(sub(a, b)) < SAME { TAU } else { (angle(c, b) - from).rem_euclid(TAU) };
            let ccw = if whole == TAU { half <= PI + 1e-9 } else { half <= whole };
            Ok(El::Arc { c, r: k.radius, from, sweep: if ccw { whole } else { whole - TAU } })
        }
        Curve::Other(_) => Err(Unread::Curved),
    }
}

impl Loop {
    pub fn read(wire: &Shape, f: &Frame) -> Result<Loop, Unread> {
        let mut left = wire.edges().iter().map(|e| element(e, f)).collect::<Result<Vec<El>, Unread>>()?;
        let Some(first) = left.pop() else { return Err(Unread::Open) };
        let mut els = vec![first];
        while !left.is_empty() {
            let end = els[els.len() - 1].end();
            let next = left.iter().enumerate().find_map(|(i, e)| {
                if len(sub(e.start(), end)) < SAME * 10.0 {
                    Some((i, *e))
                } else if len(sub(e.end(), end)) < SAME * 10.0 {
                    Some((i, e.turned()))
                } else {
                    None
                }
            });
            let Some((i, e)) = next else { return Err(Unread::Open) };
            left.swap_remove(i);
            els.push(e);
        }
        if len(sub(els[els.len() - 1].end(), els[0].start())) > SAME * 10.0 {
            return Err(Unread::Open);
        }
        let l = Loop { els };
        Ok(if l.area() < 0.0 { Loop { els: l.els.iter().rev().map(El::turned).collect() } } else { l })
    }

    /// Signed, above zero once read.
    pub fn area(&self) -> f64 {
        self.els.iter().map(El::swept_area).sum::<f64>() / 2.0
    }

    pub fn samples(&self) -> Vec<P> {
        let mut out = Vec::new();
        for e in &self.els {
            let n = e.steps().max(8);
            out.extend((0..n).map(|k| e.at(k as f64 / n as f64)));
        }
        out
    }

    /// The straight pieces in order, each with a point on it and its direction.
    pub fn straight(&self) -> Vec<(P, P)> {
        self.els.iter().filter(|e| matches!(e, El::Line { .. })).map(|e| (e.start(), e.tangent(0.0))).collect()
    }

    /// How far `p` is from the nearest straight side.
    pub fn from_straight(&self, p: P) -> f64 {
        let straight = self.els.iter().filter(|e| matches!(e, El::Line { .. }));
        straight.map(|e| e.distance(p)).fold(f64::INFINITY, f64::min)
    }

    pub fn distance(&self, p: P) -> f64 {
        self.els.iter().map(|e| e.distance(p)).fold(f64::INFINITY, f64::min)
    }

    pub fn contains(&self, p: P) -> bool {
        let pts: Vec<P> =
            self.els.iter().flat_map(|e| (0..e.steps()).map(move |k| e.at(k as f64 / e.steps() as f64))).collect();
        let mut inside = false;
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 {
                inside = !inside;
            }
        }
        inside
    }

    /// How far a point lies outside the loop, below zero inside it.
    pub fn outside(&self, p: P) -> f64 {
        let d = self.distance(p);
        if self.contains(p) {
            -d
        } else {
            d
        }
    }

    /// The loop moved outward by `d`, inward below zero. None where it no longer follows itself.
    pub fn moved(&self, d: f64) -> Option<Loop> {
        if d.abs() < 1e-12 {
            return Some(self.clone());
        }
        // The arcs whose radius does not run out, with the radius each gets.
        let kept: Vec<(usize, Option<f64>)> = self
            .els
            .iter()
            .enumerate()
            .filter_map(|(i, e)| match e {
                El::Line { .. } => Some((i, None)),
                El::Arc { r, sweep, .. } => {
                    let r = r + d * sweep.signum();
                    (r > 1e-6).then_some((i, Some(r)))
                }
            })
            .collect();
        let n = kept.len();
        if n == 0 {
            return None;
        }
        if n == 1 {
            let El::Arc { c, from, sweep, .. } = self.els[kept[0].0] else { return None };
            return (self.els.len() == 1)
                .then(|| Loop { els: vec![El::Arc { c, r: kept[0].1.unwrap_or(0.0), from, sweep }] });
        }
        // The point where each kept element meets the one after it.
        let mut meets = Vec::with_capacity(n);
        for k in 0..n {
            let (i, ri) = kept[k];
            let (j, rj) = kept[(k + 1) % n];
            let (a, b) = (&self.els[i], &self.els[j]);
            let (ta, tb) = (a.tangent(1.0), b.tangent(0.0));
            let near = along(a.end(), right(ta), d);
            let adjacent = (i + 1) % self.els.len() == j;
            if adjacent && cross(ta, tb).abs() < 1e-5 && dot(ta, tb) > 0.0 {
                meets.push(near);
                continue;
            }
            let other = along(b.start(), right(tb), d);
            let middle = ((near.0 + other.0) / 2.0, (near.1 + other.1) / 2.0);
            meets.push(meet(&carrier(a, ri, d), &carrier(b, rj, d), middle)?);
        }
        let mut els = Vec::with_capacity(n);
        for k in 0..n {
            let (a, b) = (meets[(k + n - 1) % n], meets[k]);
            let old = &self.els[kept[k].0];
            match (*old, kept[k].1) {
                (El::Arc { c, sweep, .. }, Some(r)) => {
                    let from = angle(c, a);
                    let s = ((angle(c, b) - from) * sweep.signum()).rem_euclid(TAU) * sweep.signum();
                    if (s - sweep).abs() > PI {
                        return None;
                    }
                    els.push(El::Arc { c, r, from, sweep: s });
                }
                _ => {
                    if len(sub(a, b)) < 1e-9 || dot(dir(a, b), old.tangent(0.0)) < 0.0 {
                        return None;
                    }
                    els.push(El::Line { a, b });
                }
            }
        }
        let l = Loop { els };
        (!l.crosses_itself()).then_some(l)
    }

    fn crosses_itself(&self) -> bool {
        let runs: Vec<Vec<P>> =
            self.els.iter().map(|e| (0..=e.steps()).map(|k| e.at(k as f64 / e.steps() as f64)).collect()).collect();
        let bounds: Vec<[f64; 4]> = runs
            .iter()
            .map(|r| {
                r.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, p| {
                    [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]
                })
            })
            .collect();
        let n = runs.len();
        for i in 0..n {
            for j in i + 2..n {
                let (a, b) = (bounds[i], bounds[j]);
                if (i == 0 && j == n - 1) || a[0] > b[2] || b[0] > a[2] || a[1] > b[3] || b[1] > a[3] {
                    continue;
                }
                if runs[i].windows(2).any(|s| runs[j].windows(2).any(|t| cross_over(s[0], s[1], t[0], t[1]))) {
                    return true;
                }
            }
        }
        false
    }

    /// A face with this outline, `h` above the frame.
    pub fn face(&self, f: &Frame, h: f64) -> Result<Shape, String> {
        let mut edges = Vec::with_capacity(self.els.len());
        for e in &self.els {
            edges.push(match *e {
                El::Line { a, b } => kernel::line_edge(f.at(a, h), f.at(b, h))?,
                El::Arc { c, r, sweep, .. } if sweep.abs() > TAU - 1e-9 => kernel::circle_edge(f.at(c, h), f.n, r)?,
                El::Arc { .. } => kernel::arc_edge(f.at(e.start(), h), f.at(e.at(0.5), h), f.at(e.end(), h))?,
            });
        }
        let refs: Vec<&Shape> = edges.iter().collect();
        kernel::face_from_wire(&kernel::wire_from_edges(&refs)?)
    }

    /// The solid with this outline from `from` to `to` above the frame.
    pub fn solid(&self, f: &Frame, from: f64, to: f64) -> Result<Shape, String> {
        kernel::prism(&self.face(f, from)?, g::mul(f.n, to - from))
    }
}

enum Carrier {
    Line(P, P),
    Circle(P, f64),
}

fn carrier(e: &El, r: Option<f64>, d: f64) -> Carrier {
    match (*e, r) {
        (El::Arc { c, .. }, Some(r)) => Carrier::Circle(c, r),
        _ => Carrier::Line(along(e.start(), right(e.tangent(0.0)), d), e.tangent(0.0)),
    }
}

fn nearest(ps: impl IntoIterator<Item = P>, near: P) -> Option<P> {
    ps.into_iter().min_by(|a, b| len(sub(*a, near)).total_cmp(&len(sub(*b, near))))
}

fn meet(a: &Carrier, b: &Carrier, near: P) -> Option<P> {
    match (a, b) {
        (Carrier::Line(p, t), Carrier::Line(q, u)) => {
            let k = cross(*t, *u);
            if k.abs() > 1e-9 {
                return Some(along(*p, *t, cross(sub(*q, *p), *u) / k));
            }
            // Two pieces of one straight line.
            (cross(sub(*q, *p), *t).abs() < 1e-6 && dot(*t, *u) > 0.0).then_some(near)
        }
        (Carrier::Line(p, t), Carrier::Circle(c, r)) | (Carrier::Circle(c, r), Carrier::Line(p, t)) => {
            let s = dot(sub(*c, *p), *t);
            let foot = along(*p, *t, s);
            let h2 = r * r - dot(sub(foot, *c), sub(foot, *c));
            if h2 < -1e-9 {
                return None;
            }
            let h = h2.max(0.0).sqrt();
            nearest([along(foot, *t, h), along(foot, *t, -h)], near)
        }
        (Carrier::Circle(c, r), Carrier::Circle(e, q)) => {
            let d = len(sub(*e, *c));
            if d < 1e-9 {
                return ((r - q).abs() < 1e-6).then_some(near);
            }
            let s = (d * d + r * r - q * q) / (2.0 * d);
            let h2 = r * r - s * s;
            if h2 < -1e-9 {
                return None;
            }
            let (t, h) = (dir(*c, *e), h2.max(0.0).sqrt());
            let foot = along(*c, t, s);
            nearest([along(foot, right(t), h), along(foot, right(t), -h)], near)
        }
    }
}

fn cross_over(a: P, b: P, c: P, d: P) -> bool {
    let side = |p: P, q: P, r: P| cross(sub(q, p), sub(r, p));
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}
