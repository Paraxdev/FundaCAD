//! FundaCAD 1's dimFlow.ts seedDimPicks: arming Dimension with shapes selected dimensions them at once, a length, a
//! radius or diameter for one shape, a distance or an angle for two.

use fundacad_sketch::Entity;
use glam::DVec2;
use serde_json::{json, Value};

use super::{dim_flow::start_of, dims, fresh_id, point_refs::Pick, r3, Editor};
use crate::i18n::tr;

/// Closer to parallel than sin(0.1 deg) gives a distance, not an angle, as FundaCAD 1's PARALLEL_EPS.
const PARALLEL_EPS: f64 = 0.001_745;
/// FundaCAD 1's MEASURE_EPS, a measure below it is nothing to drive.
const EPS: f64 = 1e-6;

pub(super) enum Op {
    Line(String, DVec2, DVec2),
    Point(String, i64, DVec2),
    Round(String, DVec2, f64),
}

fn perp(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let d = b - a;
    (d.perp_dot(p - a) / d.length().max(1e-12)).abs()
}

/// FundaCAD 1's signedAngleDeg, the angle from `l1` to `l2` in (-180, 180].
pub fn signed_angle(a: (DVec2, DVec2), b: (DVec2, DVec2)) -> f64 {
    let ang = |(p, q): (DVec2, DVec2)| (q.y - p.y).atan2(q.x - p.x);
    let mut d = (ang(b) - ang(a)).to_degrees();
    while d > 180.0 {
        d -= 360.0;
    }
    while d <= -180.0 {
        d += 360.0;
    }
    d
}

impl Editor {
    pub(super) fn dim_op(&self, pick: &Pick) -> Option<Op> {
        let id = match pick {
            Pick::Shape(id) => id.as_str(),
            Pick::Point(r) => return Some(Op::Point(r.0.clone(), r.1, self.ref_pos(r)?)),
        };
        if let Some((a, b)) = dims::span_of(&self.solved.entities, id) {
            return Some(Op::Line(id.to_string(), a, b));
        }
        match self.solved.entities.iter().find(|e| e.id() == id)? {
            Entity::Point { x, y, .. } => Some(Op::Point(id.to_string(), 0, DVec2::new(*x, *y))),
            e => e.as_round().map(|(c, r)| Op::Round(id.to_string(), DVec2::new(c.x, c.y), r)),
        }
    }

    /// Dimensions the `picks` that were selected as Dimension armed, the undo label when it added one.
    pub fn seed_dimension(&mut self, picks: &[Pick]) -> Option<String> {
        let side = |p: &Pick| matches!(p, Pick::Shape(id) if id.contains('~'));
        if picks.iter().any(side) && picks.iter().all(|p| matches!(p, Pick::Shape(_))) {
            return None;
        }
        match picks {
            [one] => self.dim_one(one),
            [a, b] => {
                if let Some(side) = self.side_of(a, b) {
                    return self.dim_one(&side);
                }
                let c = self.pair_dimension(self.dim_op(a)?, self.dim_op(b)?)?;
                let label = self.push_dimension(c, [a, b]);
                self.ask_new();
                label
            }
            _ => None,
        }
    }

    /// The dimension a pair takes and the relation it implies, FundaCAD 1's parallelPair or implyConcentric. None when
    /// the pair measures nothing to drive.
    pub(super) fn pair_dimension(&self, a: Op, b: Op) -> Option<(Value, Option<Value>)> {
        let id = fresh_id("d", &self.taken());
        Some(match (a, b) {
            (Op::Line(l1, a1, a2), Op::Line(l2, b1, b2)) => {
                let (da, db) = ((a2 - a1).normalize_or_zero(), (b2 - b1).normalize_or_zero());
                if da == DVec2::ZERO || db == DVec2::ZERO {
                    return None;
                }
                if da.perp_dot(db).abs() >= PARALLEL_EPS {
                    let value = signed_angle((a1, a2), (b1, b2));
                    // Two sides of one rectangle are square already, there is nothing to drive.
                    let base = |l: &str| dims::edge(l).map(|(r, _)| r.to_string());
                    if base(&l1).is_some() && base(&l1) == base(&l2) {
                        return None;
                    }
                    // A size is typed positive, so the angle is named the way round it is.
                    let (l1, l2, value) = if value < 0.0 { (l2, l1, -value) } else { (l1, l2, value) };
                    return Some((json!({"type": "angle", "id": id, "l1": l1, "l2": l2, "value": r3(value)}), None));
                }
                // The anchor line is chosen by id, so a dimension made the other way round is the same one.
                let ((pl, p0), (ll, q1, q2)) =
                    if l1 <= l2 { ((l1, a1), (l2, b1, b2)) } else { ((l2, b1), (l1, a1, a2)) };
                let gap = perp(p0, q1, q2);
                if gap < EPS {
                    return None;
                }
                let held = self.parallel_held(&pl, &ll);
                let (e, p) = start_of(&pl);
                let dim = json!({"type": "p2lDistance", "id": id, "e": e, "p": p, "line": ll, "value": r3(gap)});
                (dim, (!held).then(|| json!({"type": "parallel", "l1": pl, "l2": ll})))
            }
            (Op::Point(e, k, p), Op::Line(l, a, b)) | (Op::Line(l, a, b), Op::Point(e, k, p)) => {
                let gap = perp(p, a, b);
                (a.distance(b) >= EPS && gap >= EPS).then_some(())?;
                (json!({"type": "p2lDistance", "id": id, "e": e, "p": k, "line": l, "value": r3(gap)}), None)
            }
            (Op::Point(e1, k1, p), Op::Point(e2, k2, q)) => {
                let d = p.distance(q);
                (d >= EPS).then_some(())?;
                (json!({"type": "p2pDistance", "id": id, "e1": e1, "p1": k1, "e2": e2, "p2": k2, "value": r3(d)}), None)
            }
            (Op::Point(e, k, p), Op::Round(c, q, r)) | (Op::Round(c, q, r), Op::Point(e, k, p)) => {
                (e != c).then_some(())?;
                let gap = (p.distance(q) - r).abs();
                (p.distance(q) >= EPS && gap >= EPS).then_some(())?;
                (json!({"type": "p2cDistance", "id": id, "e": e, "p": k, "circle": c, "value": r3(gap)}), None)
            }
            (Op::Round(c, q, r), Op::Line(l, a, b)) | (Op::Line(l, a, b), Op::Round(c, q, r)) => {
                let d = perp(q, a, b);
                (a.distance(b) >= EPS && d >= EPS && d - r >= EPS).then_some(())?;
                (json!({"type": "c2lDistance", "id": id, "circle": c, "line": l, "value": r3(d - r)}), None)
            }
            (Op::Round(c1, p, r1), Op::Round(c2, q, r2)) => {
                let (d, sum, diff) = (p.distance(q), r1 + r2, (r1 - r2).abs());
                if c1 == c2 {
                    return None;
                }
                if d < EPS {
                    (diff >= EPS).then_some(())?;
                    let (inner, outer) = if r1 <= r2 { (c1, c2) } else { (c2, c1) };
                    let held = self.constraints.iter().any(|k| {
                        k["type"] == "concentric"
                            && ((k["c1"] == inner.as_str() && k["c2"] == outer.as_str())
                                || (k["c1"] == outer.as_str() && k["c2"] == inner.as_str()))
                    });
                    let dim = json!({"type": "radialGap", "id": id, "inner": inner, "outer": outer, "value": r3(diff)});
                    return Some((dim, (!held).then(|| json!({"type": "concentric", "c1": inner, "c2": outer}))));
                }
                if (d - sum).abs() < EPS || (d - diff).abs() < EPS || (d > diff && d < sum) {
                    return None;
                }
                let gap = if d < diff { diff - d } else { d - sum };
                // Ordered by id, so the pair dimensioned the other way round replaces it.
                let (o1, o2) = if c1 <= c2 { (c1, c2) } else { (c2, c1) };
                (json!({"type": "c2cDistance", "id": id, "c1": o1, "c2": o2, "value": r3(gap)}), None)
            }
        })
    }

    /// FundaCAD 1's addParallelPair skip: a parallel or collinear on the pair, or both held horizontal or vertical.
    fn parallel_held(&self, l1: &str, l2: &str) -> bool {
        // The solver keeps an unturned rectangle's sides level and upright, and a turned one rigid.
        if let (Some((r1, _)), Some((r2, _))) = (dims::edge(l1), dims::edge(l2)) {
            if r1 == r2 {
                return true;
            }
        }
        let orient = |id: &str| {
            if let Some((r, k)) = dims::edge(id) {
                let flat = |e: &&Entity| matches!(e, Entity::Rectangle { angle, .. } if e.id() == r && *angle == 0.0);
                let ty = if k % 2 == 0 { "horizontal" } else { "vertical" };
                return self.solved.entities.iter().find(flat).map(|_| json!(ty));
            }
            self.constraints.iter().find_map(|c| {
                (c["line"] == id && (c["type"] == "horizontal" || c["type"] == "vertical")).then(|| c["type"].clone())
            })
        };
        let o1 = orient(l1);
        if o1.is_some() && o1 == orient(l2) {
            return true;
        }
        self.constraints.iter().any(|c| {
            (c["type"] == "parallel" || c["type"] == "collinear")
                && ((c["l1"] == l1 && c["l2"] == l2) || (c["l1"] == l2 && c["l2"] == l1))
        })
    }

    /// FundaCAD 1's placeDim: the implied relation goes first unless the dimension is a reference one, and a dimension
    /// on the same target is replaced, its id kept.
    pub(super) fn push_dimension(
        &mut self,
        (mut dim, implied): (Value, Option<Value>),
        picks: [&Pick; 2],
    ) -> Option<String> {
        let [a, b] = picks.map(|p| self.pick_name(p));
        self.settle_origin(&mut dim);
        if let Some(i) = self.constraints.iter().position(|k| same_target(&dim, k)) {
            let old = self.constraints.remove(i);
            if let Some(id) = old.get("id").filter(|v| v.is_string()) {
                dim["id"] = id.clone();
            }
        }
        if self.reference {
            dim["driven"] = json!(true);
        } else if let Some(c) = implied {
            self.constraints.push(c);
        }
        self.constraints.push(dim);
        // The measured value is rounded, held sizes keep a circle from taking up the difference.
        self.resolve_how(true, super::solve::How::Typed(None));
        let name = tr!("interference.pair", a = a, b = b);
        Some(tr!("sketch.step.dimension", name = name))
    }
}

/// FundaCAD 1's setDrivingDimension sameTarget, for the dimensions a pair seeds.
pub(super) fn same_target(c: &Value, k: &Value) -> bool {
    fn rim(v: &Value) -> Option<(&str, &str)> {
        let (a, b) = match v["type"].as_str() {
            Some("radialGap") => (&v["inner"], &v["outer"]),
            Some("c2cDistance") => (&v["c1"], &v["c2"]),
            _ => return None,
        };
        let (a, b) = (a.as_str().unwrap_or(""), b.as_str().unwrap_or(""));
        Some(if a <= b { (a, b) } else { (b, a) })
    }
    if let Some(pair) = rim(c) {
        return rim(k) == Some(pair);
    }
    if k["type"] != c["type"] {
        return false;
    }
    let same = |keys: &[&str]| keys.iter().all(|key| k[*key] == c[*key]);
    let swapped = |pairs: &[(&str, &str)]| pairs.iter().all(|(a, b)| k[*a] == c[*b] && k[*b] == c[*a]);
    match c["type"].as_str() {
        Some("p2pDistance") => same(&["e1", "p1", "e2", "p2"]) || swapped(&[("e1", "e2"), ("p1", "p2")]),
        Some("p2lDistance") => same(&["e", "p", "line"]),
        Some("angle") => same(&["l1", "l2"]) || swapped(&[("l1", "l2")]),
        Some("c2lDistance") => same(&["circle", "line"]),
        Some("p2cDistance") => same(&["e", "p", "circle"]),
        _ => false,
    }
}

#[cfg(test)]
#[path = "dim_seed_tests.rs"]
mod tests;
