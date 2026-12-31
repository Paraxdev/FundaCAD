//! An ellipse's geometry: a shape the solver moves by its center only, sampled to draw and exact to cut against.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use fundacad_sketch::Entity;
use glam::DVec2;
use serde_json::{json, Value};

use super::modify::{self, Cutter};
use super::snap::Snap;
use super::{draw, r3, solve, Editor};

const SEGS: usize = 96;

/// Between the fit points of a piece, on average.
const FIT_STEP: f64 = TAU / 90.0;

/// What a break leaves open on each side, as on a circle.
const BREAK_GAP: f64 = 1e-3;

/// `rx` runs along the unit direction `u`, `ry` a quarter turn on from it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Oval {
    pub c: DVec2,
    pub u: DVec2,
    pub rx: f64,
    pub ry: f64,
}

impl Oval {
    pub fn of(e: &Entity) -> Option<Self> {
        let Entity::Ellipse { x, y, rx, ry, angle, .. } = e else { return None };
        Some(Self { c: DVec2::new(*x, *y), u: DVec2::from_angle(angle.to_radians()), rx: *rx, ry: *ry })
    }

    pub fn at(&self, t: f64) -> DVec2 {
        self.c + self.u * (self.rx * t.cos()) + self.u.perp() * (self.ry * t.sin())
    }

    pub fn outline(&self) -> Vec<DVec2> {
        (0..SEGS).map(|k| self.at(k as f64 / SEGS as f64 * TAU)).collect()
    }

    /// Both ends of the first axis and of the second, going round.
    pub fn quadrants(&self) -> [DVec2; 4] {
        [0, 1, 2, 3].map(|k| self.at(f64::from(k) * FRAC_PI_2))
    }

    /// `p` where the ellipse is the unit circle.
    fn unit(&self, p: DVec2) -> DVec2 {
        let d = p - self.c;
        DVec2::new(d.dot(self.u) / self.rx, d.dot(self.u.perp()) / self.ry)
    }

    /// How far `p` is from the curve, exact on it and good near it.
    pub fn gap(&self, p: DVec2) -> f64 {
        let q = self.unit(p);
        let len = q.length();
        if len < 1e-9 {
            return self.rx.min(self.ry);
        }
        let slope = DVec2::new(q.x / self.rx, q.y / self.ry).length() / len;
        (len - 1.0).abs() / slope
    }

    pub fn seg_hits(&self, a: DVec2, b: DVec2) -> Vec<DVec2> {
        let (ua, ub) = (self.unit(a), self.unit(b));
        modify::seg_circle_intersect(ua, ub, DVec2::ZERO, 1.0)
            .into_iter()
            .map(|q| self.c + self.u * (q.x * self.rx) + self.u.perp() * (q.y * self.ry))
            .collect()
    }

    /// The angle of `at` in `p`'s direction, 0 to a turn.
    fn turn_of(&self, p: DVec2) -> f64 {
        self.unit(p).to_angle().rem_euclid(TAU)
    }

    fn hits(&self, c: &Cutter) -> Vec<DVec2> {
        match c {
            Cutter::Circle(o, r) => self.circle_hits(*o, *r),
            Cutter::Poly(p) => p.windows(2).flat_map(|w| self.seg_hits(w[0], w[1])).collect(),
            Cutter::Ellipse(o) => self.crossings(|p| o.unit(p).length() - 1.0),
        }
    }

    /// Halfway between `t` and the direction the curve faces there, equal steps of which crowd where it bends most.
    fn facing(&self, t: f64) -> f64 {
        let normal = (self.rx * t.sin()).atan2(self.ry * t.cos());
        t + ((normal - t + PI).rem_euclid(TAU) - PI) / 2.0
    }

    /// The angle whose `facing` is `f`.
    fn faced(&self, f: f64) -> f64 {
        let (mut lo, mut hi) = (f - PI / 4.0, f + PI / 4.0);
        for _ in 0..50 {
            let mid = (lo + hi) / 2.0;
            if self.facing(mid) < f {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        (lo + hi) / 2.0
    }

    /// `sweep` of the curve from `t0` as a fit spline `out` mm outside it, closed over a whole turn. The points crowd
    /// towards the ends too, a spline is loosest there.
    fn piece(&self, t0: f64, sweep: f64, out: f64) -> Value {
        let n = ((sweep / FIT_STEP).ceil() as usize).max(12);
        let (from, to) = (self.facing(t0), self.facing(t0 + sweep));
        let angle = |k: usize| match k as f64 / n as f64 {
            0.0 => t0,
            1.0 => t0 + sweep,
            x => self.faced(from + (to - from) * (x - 0.8 * (TAU * x).sin() / TAU)),
        };
        let point = |t: f64| {
            let away = self.u * (t.cos() / self.rx) + self.u.perp() * (t.sin() / self.ry);
            self.at(t) + away.normalize_or_zero() * out
        };
        let mut points: Vec<DVec2> = (0..=n).map(|k| point(angle(k))).collect();
        if sweep >= TAU {
            points[n] = points[0];
        }
        modify::spline_json(&points)
    }

    /// The curve without the clicked span between its nearest crossings, nothing while fewer than two cross it.
    pub fn trim(&self, cut: &[Cutter], click: DVec2) -> Vec<Value> {
        let ts = cut.iter().flat_map(|c| self.hits(c)).map(|p| self.turn_of(p)).collect();
        let kept = modify::keep_round(ts, self.turn_of(click));
        kept.map(|(from, sweep)| self.piece(from, sweep, 0.0)).into_iter().collect()
    }

    pub fn break_at(&self, click: DVec2) -> Value {
        self.piece(self.turn_of(click) + BREAK_GAP, TAU - 2.0 * BREAK_GAP, 0.0)
    }

    /// The curve `dist` outside, or inside where negative, none past where it would cross itself.
    pub fn offset(&self, dist: f64) -> Option<Value> {
        let (small, big) = (self.rx.min(self.ry), self.rx.max(self.ry));
        (small > 0.0 && small * small / big + dist > 1e-3).then(|| self.piece(0.0, TAU, dist))
    }

    /// How far `p` lies from the curve, negative inside.
    pub fn signed_gap(&self, p: DVec2) -> f64 {
        let far = |t: f64| self.at(t).distance(p);
        let step = TAU / SEGS as f64;
        let near = (0..SEGS).map(|k| k as f64 * step).min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap_or(0.0);
        let (mut lo, mut hi) = (near - step, near + step);
        for _ in 0..50 {
            let (a, b) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
            if far(a) < far(b) {
                hi = b;
            } else {
                lo = a;
            }
        }
        far((lo + hi) / 2.0).copysign(self.unit(p).length() - 1.0)
    }

    pub fn circle_hits(&self, o: DVec2, r: f64) -> Vec<DVec2> {
        self.crossings(|p| p.distance(o) - r)
    }

    /// Where `side` of the point going round changes its sign, never along a curve that lies on this one.
    fn crossings(&self, side: impl Fn(DVec2) -> f64) -> Vec<DVec2> {
        let f = |t: f64| side(self.at(t));
        let n = 4 * SEGS;
        let step = TAU / n as f64;
        (0..n)
            .filter_map(|k| {
                let (mut lo, mut hi) = (k as f64 * step, (k + 1) as f64 * step);
                let (a, b) = (f(lo), f(hi));
                let below = a < 0.0;
                if below == (b < 0.0) || a.abs().max(b.abs()) < 1e-9 {
                    return None;
                }
                for _ in 0..50 {
                    let m = (lo + hi) / 2.0;
                    if (f(m) < 0.0) == below {
                        lo = m;
                    } else {
                        hi = m;
                    }
                }
                Some(self.at((lo + hi) / 2.0))
            })
            .collect()
    }
}

/// The second radius the cursor sets, its distance from the axis `a` to `b`.
pub fn second_radius(a: DVec2, b: DVec2, cursor: DVec2) -> f64 {
    (cursor - a).dot((b - a).normalize_or(DVec2::X).perp()).abs()
}

/// `deg` within the half turn after which an ellipse looks the same.
fn degrees(deg: f64) -> f64 {
    let a = r3(deg.rem_euclid(180.0));
    if a >= 180.0 {
        0.0
    } else {
        a
    }
}

impl Editor {
    fn second_held(&self) -> Option<f64> {
        self.dims_in.as_ref()?.held(super::dim_fields::Name::SecondRadius)
    }

    /// The ellipse in flight, its first axis as a line until the second radius is known.
    pub fn ellipse_to(&self, a: DVec2, end: DVec2) -> Value {
        let b = self.clicks.get(1).map_or(end, |c| c.p);
        let drawn = (self.clicks.len() > 1).then(|| second_radius(a, b, end));
        match self.second_held().or(drawn) {
            Some(ry) => {
                let d = b - a;
                json!({"type": "ellipse", "x": a.x, "y": a.y, "rx": d.length(), "ry": ry, "angle": d.to_angle().to_degrees()})
            }
            None => json!({"type": "line", "x1": a.x, "y1": a.y, "x2": b.x, "y2": b.y}),
        }
    }

    /// The clicks after the center: the end of the first axis, then the second radius, unless that one is typed.
    pub(super) fn ellipse_click(&mut self, at: Snap) -> Option<String> {
        let (a, b) = (self.clicks[0].clone(), self.clicks.get(1).map_or(at.p, |c| c.p));
        let last = self.clicks.len() > 1;
        if a.p.distance(b) < draw::SMALLEST {
            self.too_small();
            return None;
        }
        let Some(ry) = self.second_held().or(last.then(|| second_radius(a.p, b, at.p))) else {
            self.clicks.push(at);
            return None;
        };
        if ry < draw::SMALLEST {
            self.too_small();
            return None;
        }
        self.clicks.clear();
        let d = b - a.p;
        let mut e = json!({"type": "ellipse", "x": r3(a.p.x), "y": r3(a.p.y), "rx": r3(d.length()), "ry": r3(ry)});
        let angle = degrees(d.to_angle().to_degrees());
        if angle != 0.0 {
            e["angle"] = json!(angle);
        }
        let id = self.add_entity("ellipse", e);
        self.relate(&id, 0, &a);
        self.finish(&id)
    }

    /// The ellipse with an axis end at `p` and which end, 0 to 3 going round, None when a named point is there too.
    pub(super) fn axis_end_at(&self, p: DVec2) -> Option<(String, usize)> {
        let named = |e: &Entity| e.dim_ref_points().iter().any(|(_, q)| DVec2::new(q.x, q.y).distance(p) <= 1e-9);
        if self.solved.entities.iter().any(named) {
            return None;
        }
        self.solved.entities.iter().find_map(|e| {
            let k = Oval::of(e)?.quadrants().iter().position(|q| q.distance(p) <= 1e-9)?;
            Some((e.id().to_string(), k))
        })
    }

    /// The dragged axis end at `p`, turning the ellipse and sizing that axis. What a parameter holds stays.
    pub(super) fn drag_axis(&mut self, id: &str, k: usize, p: DVec2) {
        let Some(d) = &mut self.drag else { return };
        let mut entities = d.entities.clone();
        let Some(e) = entities.iter_mut().find(|e| e["id"] == id) else { return };
        let was = solve::resolve(std::slice::from_ref(e), &self.params);
        let Some(o) = was.first().and_then(Oval::of) else { return };
        let to = p - o.c;
        let field = if k % 2 == 0 { "rx" } else { "ry" };
        if to.length() < draw::SMALLEST {
            return;
        }
        let bound = [field, "angle"].into_iter().find_map(|f| e[f].as_str());
        if let (Some(name), false) = (bound, d.told) {
            d.told = true;
            self.notice = Some(crate::i18n::tr!("sketch.problem.boundParameter", name = name));
        }
        let turned = degrees(to.to_angle().to_degrees() - 90.0 * k as f64);
        let long =
            if e["angle"].is_string() { to.dot((o.at(k as f64 * FRAC_PI_2) - o.c).normalize()) } else { to.length() };
        d.moved = true;
        if !e[field].is_string() && long.abs() >= draw::SMALLEST {
            e[field] = json!(r3(long.abs()));
        }
        if !e["angle"].is_string() && (turned != 0.0 || !e["angle"].is_null()) {
            e["angle"] = json!(turned);
        }
        let (_, solved) = solve::solve(&entities, &self.constraints, &self.params, solve::How::Plain, false);
        self.entities = entities;
        let freedom = self.solved.freedom.take();
        self.solved = solve::Solved { freedom, ..solved };
    }
}

#[cfg(test)]
#[path = "oval_tests.rs"]
mod tests;
