//! An ellipse's geometry: a shape the solver moves by its center only, sampled to draw and exact to cut against.

use std::f64::consts::{FRAC_PI_2, TAU};

use fundacad_sketch::Entity;
use glam::DVec2;
use serde_json::{json, Value};

use super::modify::Cutter;
use super::snap::Snap;
use super::{draw, r3, solve, Editor};

const SEGS: usize = 96;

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
        super::modify::seg_circle_intersect(ua, ub, DVec2::ZERO, 1.0)
            .into_iter()
            .map(|q| self.c + self.u * (q.x * self.rx) + self.u.perp() * (q.y * self.ry))
            .collect()
    }

    pub fn crosses(&self, c: &Cutter) -> bool {
        match c {
            Cutter::Circle(o, r) => !self.circle_hits(*o, *r).is_empty(),
            Cutter::Poly(p) => p.windows(2).any(|w| !self.seg_hits(w[0], w[1]).is_empty()),
            Cutter::Ellipse(o) => {
                let inside = |t: usize| o.unit(self.at(t as f64 / SEGS as f64 * TAU)).length() < 1.0;
                (0..SEGS).any(|t| inside(t) != inside(t + 1))
            }
        }
    }

    pub fn circle_hits(&self, o: DVec2, r: f64) -> Vec<DVec2> {
        let f = |t: f64| self.at(t).distance(o) - r;
        let n = 4 * SEGS;
        let step = TAU / n as f64;
        (0..n)
            .filter_map(|k| {
                let (mut lo, mut hi) = (k as f64 * step, (k + 1) as f64 * step);
                let below = f(lo) < 0.0;
                if below == (f(hi) < 0.0) {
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
