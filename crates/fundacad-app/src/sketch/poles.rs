//! Pole edits on control point splines, FundaCAD 1's bsplineEdit.ts.

use fundacad_sketch::bspline::fit_within;
use fundacad_sketch::geom::{pole_of_ref, pole_ref, v};
use fundacad_sketch::Entity;
use glam::DVec2;
use serde_json::{json, Value};

use super::draw::spline_polyline_n;
use super::Editor;
use crate::i18n::t;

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

impl Editor {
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
}

#[cfg(test)]
#[path = "poles_tests.rs"]
mod tests;
