//! FundaCAD 1's dimFlow.ts seedDimPicks: arming Dimension with shapes selected dimensions them at once, a length, a
//! radius or diameter for one shape, a distance or an angle for two.

use fundacad_sketch::Entity;
use glam::DVec2;
use serde_json::{json, Value};

use super::{dims, fresh_id, r3, Editor};
use crate::i18n::tr;

/// Closer to parallel than sin(0.1 deg) gives a distance, not an angle, as FundaCAD 1's PARALLEL_EPS.
const PARALLEL_EPS: f64 = 0.001_745;

enum Op {
    Line(String, DVec2, DVec2),
    Point(String, DVec2),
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
    fn dim_op(&self, id: &str) -> Option<Op> {
        if let Some((a, b)) = dims::span_of(&self.solved.entities, id) {
            return Some(Op::Line(id.to_string(), a, b));
        }
        match self.solved.entities.iter().find(|e| e.id() == id)? {
            Entity::Point { x, y, .. } => Some(Op::Point(id.to_string(), DVec2::new(*x, *y))),
            e => e.as_round().map(|(c, r)| Op::Round(id.to_string(), DVec2::new(c.x, c.y), r)),
        }
    }

    /// Dimensions the shapes `ids` that were selected as Dimension armed, the undo label when it added one.
    pub fn seed_dimension(&mut self, ids: &[String]) -> Option<String> {
        if ids.iter().any(|i| i.contains('~')) {
            return None;
        }
        match ids {
            [one] => self.dimension(one),
            [a, b] => {
                let c = self.pair_dimension(self.dim_op(a)?, self.dim_op(b)?)?;
                self.push_dimension(c, &[a, b])
            }
            _ => None,
        }
    }

    fn pair_dimension(&self, a: Op, b: Op) -> Option<Vec<Value>> {
        let id = fresh_id("d", &self.taken());
        Some(match (a, b) {
            (Op::Line(l1, a1, a2), Op::Line(l2, b1, b2)) => {
                let (da, db) = ((a2 - a1).normalize_or_zero(), (b2 - b1).normalize_or_zero());
                if da.perp_dot(db).abs() >= PARALLEL_EPS {
                    let value = signed_angle((a1, a2), (b1, b2));
                    return Some(vec![json!({"type": "angle", "id": id, "l1": l1, "l2": l2, "value": r3(value)})]);
                }
                // The anchor line is chosen by id, so a dimension made the other way round is the same one.
                let ((pl, p0), (ll, q1, q2)) =
                    if l1 <= l2 { ((l1, a1), (l2, b1, b2)) } else { ((l2, b1), (l1, a1, a2)) };
                let gap = perp(p0, q1, q2);
                if gap < 1e-6 {
                    return None;
                }
                let mut out =
                    vec![json!({"type": "p2lDistance", "id": id, "e": pl, "p": 0, "line": ll, "value": r3(gap)})];
                let held = self.constraints.iter().any(|c| {
                    c["type"] == "parallel"
                        && [&c["l1"], &c["l2"]].iter().all(|v| *v == pl.as_str() || *v == ll.as_str())
                });
                if !held && !pl.contains('~') {
                    out.push(json!({"type": "parallel", "l1": pl, "l2": ll}));
                }
                out
            }
            (Op::Point(e, p), Op::Line(l, a, b)) | (Op::Line(l, a, b), Op::Point(e, p)) => {
                let gap = perp(p, a, b);
                (gap >= 1e-6).then_some(())?;
                vec![json!({"type": "p2lDistance", "id": id, "e": e, "p": 0, "line": l, "value": r3(gap)})]
            }
            (Op::Point(e1, p), Op::Point(e2, q)) => {
                (p.distance(q) >= 1e-6).then_some(())?;
                vec![
                    json!({"type": "p2pDistance", "id": id, "e1": e1, "p1": 0, "e2": e2, "p2": 0, "value": r3(p.distance(q))}),
                ]
            }
            (Op::Round(c1, p, r1), Op::Round(c2, q, r2)) => {
                let gap = p.distance(q) - r1 - r2;
                (gap >= 1e-6).then_some(())?;
                vec![json!({"type": "c2cDistance", "id": id, "c1": c1, "c2": c2, "value": r3(gap)})]
            }
            _ => return None,
        })
    }

    fn push_dimension(&mut self, mut cs: Vec<Value>, ids: &[&String]) -> Option<String> {
        if self.reference {
            cs[0]["driven"] = json!(true);
        }
        self.constraints.extend(cs);
        self.resolve(true);
        let names: Vec<String> = ids.iter().map(|i| dims::shape_name(&self.entities, i)).collect();
        let name = tr!("interference.pair", a = names[0].clone(), b = names[1].clone());
        Some(tr!("sketch.step.dimension", name = name))
    }
}

#[cfg(test)]
#[path = "dim_seed_tests.rs"]
mod tests;
