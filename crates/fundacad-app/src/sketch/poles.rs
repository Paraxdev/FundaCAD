//! Pole edits on control point splines, FundaCAD 1's bsplineEdit.ts.

use fundacad_sketch::bspline::{fit_within, Bspline};
use fundacad_sketch::geom::{pole_of_ref, pole_ref, v};
use fundacad_sketch::Entity;
use glam::DVec2;
use serde_json::{json, Value};

use super::draw::spline_polyline_n;
use super::Editor;
use crate::i18n::{t, tr};

/// Every point ref pair a constraint or dimension can carry.
const REFS: [(&str, &str); 3] = [("e1", "p1"), ("e2", "p2"), ("e", "p")];

/// `map` sends an old pole index to its new one; None drops every constraint naming that pole.
pub fn remap_pole_refs(
    cs: &mut Vec<Value>,
    id: &str,
    old_n: usize,
    new_n: usize,
    map: impl Fn(usize) -> Option<usize>,
) {
    cs.retain_mut(|c| {
        let mut refs = Vec::new();
        for (e, p) in REFS {
            if c.get(e).and_then(Value::as_str) != Some(id) {
                continue;
            }
            let Some(r) = c.get(p).and_then(Value::as_f64) else { continue };
            match pole_of_ref(r.round() as i64, old_n).and_then(&map) {
                Some(k) => refs.push((p, pole_ref(k, new_n))),
                None => return false,
            }
        }
        for (p, r) in refs {
            c[p] = json!(r);
        }
        true
    });
}

/// The sorted pole indices of `id` that a constraint or dimension names.
pub fn held_poles(cs: &[Value], id: &str, n: usize) -> Vec<usize> {
    let mut out: Vec<usize> = cs
        .iter()
        .flat_map(|c| REFS.iter().map(move |(e, p)| (c.get(e), c.get(p))))
        .filter(|(e, _)| e.and_then(Value::as_str) == Some(id))
        .filter_map(|(_, p)| pole_of_ref(p?.as_f64()?.round() as i64, n))
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// What the viewport paints for one spline.
#[derive(Debug, Clone, PartialEq)]
pub struct PoleMarks {
    /// The control polygon, a closed curve's back on its first pole; only on a selected curve.
    pub polygon: Option<Vec<DVec2>>,
    /// Each pole shown and whether it is the picked one.
    pub poles: Vec<(DVec2, bool)>,
}

fn seg_dist(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let d = b - a;
    let s = if d.length_squared() > 0.0 { ((p - a).dot(d) / d.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
    p.distance(a + d * s)
}

/// The poles fitted to a fit point spline and whether it closes (first point on the last, four points or more).
pub fn control_points(pts: &[DVec2]) -> Option<(Vec<DVec2>, bool)> {
    if pts.len() < 2 {
        return None;
    }
    if pts.len() == 2 {
        return Some((pts.to_vec(), false));
    }
    let closed = pts.len() > 3 && pts[0].distance(pts[pts.len() - 1]) < 1e-9;
    let mut samples: Vec<_> = spline_polyline_n(pts, 24).iter().map(|p| v(p.x, p.y)).collect();
    if closed {
        samples.pop();
    }
    let fit = fit_within(&samples, closed, if closed { pts.len() - 1 } else { pts.len() })?;
    Some((fit.poles.iter().map(|p| DVec2::new(p.x, p.y)).collect(), closed))
}

/// The parameter a click on the control polygon stands for, between the leg's poles' Greville abscissae, from the
/// nearest leg within `tol`.
pub fn polygon_param(curve: &Bspline, click: DVec2, tol: f64) -> Option<f64> {
    let g = curve.greville();
    let (a, b) = curve.range();
    let n = curve.poles.len();
    let pole = |i: usize| DVec2::new(curve.poles[i % n].x, curve.poles[i % n].y);
    let legs = if curve.closed { n } else { n.saturating_sub(1) };
    let mut best: Option<(f64, f64)> = None;
    for i in 0..legs.min(g.len()) {
        let (p, q) = (pole(i), pole(i + 1));
        let d = seg_dist(click, p, q);
        if d > tol || best.is_some_and(|(bd, _)| d >= bd) {
            continue;
        }
        let leg = q - p;
        let s = if leg.length_squared() > 0.0 {
            ((click - p).dot(leg) / leg.length_squared()).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (g0, mut g1) = (g[i], g[(i + 1) % n]);
        if curve.closed && g1 <= g0 {
            g1 += b - a;
        }
        let mut t = g0 + (g1 - g0) * s;
        // A closed curve's first Greville abscissae fall before the range, the same point one period on.
        if curve.closed && t >= b {
            t -= b - a;
        } else if curve.closed && t < a {
            t += b - a;
        }
        best = Some((d, t));
    }
    best.map(|(_, t)| t)
}

impl Editor {
    fn bspline_poles(&self, id: &str) -> Option<(Vec<DVec2>, bool)> {
        match self.solved.entities.iter().find(|e| e.id() == id)? {
            Entity::Bspline { poles, closed, .. } => {
                Some((poles.iter().map(|q| DVec2::new(q.x, q.y)).collect(), *closed))
            }
            _ => None,
        }
    }

    fn selected_bsplines(&self) -> Vec<(String, Vec<DVec2>, bool)> {
        let ids = self.selected_bases();
        ids.into_iter().filter_map(|id| self.bspline_poles(&id).map(|(ps, c)| (id, ps, c))).collect()
    }

    /// The pole of a selected control point spline nearest `p`, within `tol`.
    pub fn pole_at(&self, p: DVec2, tol: f64) -> Option<(String, usize)> {
        let near = self
            .selected_bsplines()
            .into_iter()
            .flat_map(|(id, ps, _)| ps.into_iter().enumerate().map(move |(k, q)| (id.clone(), k, q.distance(p))));
        let (id, k, d) = near.min_by(|a, b| a.2.total_cmp(&b.2))?;
        (d <= tol).then_some((id, k))
    }

    /// The picked pole while its curve is selected and still has that many poles.
    pub fn selected_pole(&self) -> Option<(String, usize)> {
        let (id, k) = self.pole.clone()?;
        let n = self.bspline_poles(&id)?.0.len();
        (self.is_selected(&id) && k < n).then_some((id, k))
    }

    /// Whether `p` lies within `tol` of a leg of a selected curve's control polygon.
    pub fn on_polygon(&self, p: DVec2, tol: f64) -> bool {
        self.selected_bsplines().into_iter().any(|(_, mut ps, closed)| {
            if closed && ps.len() > 2 {
                ps.push(ps[0]);
            }
            ps.windows(2).any(|w| seg_dist(p, w[0], w[1]) <= tol)
        })
    }

    /// A selected curve shows its polygon and every pole, any other only the poles a constraint holds. A selected fit
    /// point spline shows its points.
    pub fn pole_marks(&self) -> Vec<PoleMarks> {
        let picked = self.selected_pole();
        let mut out = Vec::new();
        for e in &self.solved.entities {
            if let Entity::Spline { id, points } = e {
                if self.is_selected(id) {
                    let poles = points.iter().map(|q| (DVec2::new(q.x, q.y), false)).collect();
                    out.push(PoleMarks { polygon: None, poles });
                }
                continue;
            }
            let Entity::Bspline { id, .. } = e else { continue };
            let Some((ps, closed)) = self.bspline_poles(id) else { continue };
            if !self.is_selected(id) {
                let held = held_poles(&self.constraints, id, ps.len());
                if !held.is_empty() {
                    out.push(PoleMarks { polygon: None, poles: held.iter().map(|&k| (ps[k], false)).collect() });
                }
                continue;
            }
            let poles = ps.iter().enumerate().map(|(k, q)| (*q, picked.as_ref() == Some(&(id.clone(), k)))).collect();
            let mut ring = ps;
            if closed && ring.len() > 2 {
                ring.push(ring[0]);
            }
            out.push(PoleMarks { polygon: Some(ring), poles });
        }
        out
    }

    /// Every selected fit point spline becomes a control point spline. An open one keeps its constraints, its end
    /// refs stay on the end poles; a closed one loses those on its points.
    pub fn edit_as_control_points(&mut self) -> Option<String> {
        let mut changed = false;
        for id in self.selected_bases() {
            let Some(Entity::Spline { points, .. }) = self.solved.entities.iter().find(|e| e.id() == id) else {
                continue;
            };
            let pts: Vec<DVec2> = points.iter().map(|p| DVec2::new(p.x, p.y)).collect();
            let Some((poles, closed)) = control_points(&pts) else { continue };
            let Some(slot) = self.entities.iter_mut().find(|e| e.get("id").and_then(Value::as_str) == Some(&id)) else {
                continue;
            };
            let poles: Vec<Value> = poles.iter().map(|p| json!({"x": p.x, "y": p.y})).collect();
            let mut b = json!({"id": id, "type": "bspline", "poles": poles});
            if closed {
                b["closed"] = json!(true);
            }
            if slot.get("construction").and_then(Value::as_bool) == Some(true) {
                b["construction"] = json!(true);
            }
            *slot = b;
            if closed {
                remap_pole_refs(&mut self.constraints, &id, pts.len(), poles.len(), |_| None);
            }
            changed = true;
        }
        if !changed {
            return None;
        }
        self.resolve(false);
        Some(t("sketch.menu.editAsControlPoints"))
    }

    /// Removes the picked pole, down to the fewest its degree allows; a refusal says why and changes nothing.
    /// Later poles' constraints follow them, the removed pole's go.
    pub fn delete_pole(&mut self) -> Option<String> {
        let (id, k) = self.selected_pole()?;
        self.pole = None;
        let curve = Bspline::of(self.solved_entity_of(&id)?)?;
        let Some(next) = curve.remove_pole(k) else {
            self.notice = Some(tr!("sketch.mode.minPoles", degree = curve.degree(), n = curve.min_poles()));
            return None;
        };
        let slot = self.entities.iter_mut().find(|e| e.get("id").and_then(Value::as_str) == Some(&id))?;
        let poles = slot.get_mut("poles").and_then(Value::as_array_mut).filter(|ps| k < ps.len())?;
        poles.remove(k);
        let o = slot.as_object_mut()?;
        match next.knots {
            Some(u) => o.insert("knots".into(), json!(u)),
            None => o.remove("knots"),
        };
        let n = curve.poles.len();
        remap_pole_refs(&mut self.constraints, &id, n, n - 1, |i| match i.cmp(&k) {
            std::cmp::Ordering::Less => Some(i),
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => Some(i - 1),
        });
        self.resolve(false);
        Some(t("sketch.menu.deleteControlPoint"))
    }

    /// Adds a pole where `p` lands on a control point spline, or on a selected one's control polygon, without moving
    /// the curve. Selected curves go first. The curve ends up selected with the new pole nearest `p` picked; poles
    /// the insertion blended lose their constraints, copied ones keep them.
    pub fn insert_pole_at(&mut self, p: DVec2, tol: f64) -> Option<String> {
        let mut order: Vec<(String, bool)> = self
            .solved
            .entities
            .iter()
            .filter(|e| matches!(e, Entity::Bspline { .. }))
            .map(|e| (e.id().to_string(), self.is_selected(e.id())))
            .collect();
        order.sort_by_key(|(_, sel)| !sel);
        let (id, curve, next, from) = order.into_iter().find_map(|(id, sel)| {
            let curve = Bspline::of(self.solved_entity_of(&id)?)?;
            if !curve.valid() {
                return None;
            }
            let on_curve = || {
                let x = curve.nearest_param(v(p.x, p.y));
                let c = curve.point(x);
                (DVec2::new(c.x, c.y).distance(p) <= tol).then_some(x)
            };
            let x = sel.then(|| polygon_param(&curve, p, tol)).flatten().or_else(on_curve)?;
            let (next, from) = curve.insert_knot(x)?;
            Some((id, curve, next, from))
        })?;
        let slot = self.entities.iter_mut().find(|e| e.get("id").and_then(Value::as_str) == Some(&id))?;
        let old = slot.get("poles").and_then(Value::as_array).filter(|ps| ps.len() == curve.poles.len())?.clone();
        let poles: Vec<Value> = next
            .poles
            .iter()
            .zip(&from)
            .map(|(q, f)| f.map_or_else(|| json!({"x": q.x, "y": q.y}), |j| old[j].clone()))
            .collect();
        let o = slot.as_object_mut()?;
        o.insert("poles".into(), Value::Array(poles));
        o.insert("knots".into(), json!(next.knots));
        if next.degree != curve.degree {
            o.insert("degree".into(), json!(next.degree));
        }
        let to: Vec<Option<usize>> = (0..curve.poles.len()).map(|j| from.iter().position(|f| *f == Some(j))).collect();
        remap_pole_refs(&mut self.constraints, &id, curve.poles.len(), next.poles.len(), |j| {
            to.get(j).copied().flatten()
        });
        let k = (0..next.poles.len())
            .min_by(|&a, &b| {
                let d = |i: usize| DVec2::new(next.poles[i].x, next.poles[i].y).distance(p);
                d(a).total_cmp(&d(b))
            })
            .unwrap_or(0);
        self.select_only(vec![id.clone()]);
        self.pole = Some((id, k));
        self.resolve(false);
        Some(t("sketch.step.addControlPoint"))
    }
}

#[cfg(test)]
#[path = "poles_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "poles_delete_tests.rs"]
mod delete_tests;

#[cfg(test)]
#[path = "poles_insert_tests.rs"]
mod insert_tests;
