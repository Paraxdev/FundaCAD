//! A Select press on the body of a shape drags the whole shape, sketchMode.ts's shape drag: joined ends stretch along
//! and the constraints hold.

use std::collections::HashMap;

use fundacad_sketch::geom::coinc_key;
use fundacad_sketch::{DragRefused, Entity};
use glam::DVec2;
use serde_json::{json, Value};

use super::snap::Snap;
use super::solve::{self, How, Solved};
use super::{selection::base, Drag, Editor, Tool};
use crate::i18n::{t, tr};

/// A press that stays within this many px is a click.
const START_PX: f64 = 4.0;

#[derive(Clone, Debug)]
enum Hold {
    Free,
    /// A line held at one end turns about it, this is its other end.
    End(DVec2),
    /// The notice saying why it stays.
    Fixed(String),
}

#[derive(Clone, Debug)]
pub struct Body {
    id: String,
    hold: Hold,
    /// 0 on an axis where a coordinate is a parameter, else 1.
    free: DVec2,
    started: bool,
}

/// The coordinate pairs of a stored shape.
fn pairs(e: &Value) -> Vec<(&Value, &Value)> {
    let flat = [("x", "y"), ("x1", "y1"), ("x2", "y2"), ("mx", "my")];
    let lists = ["points", "poles"].into_iter().filter_map(|k| e.get(k)?.as_array()).flatten();
    (flat.iter().filter_map(|(x, y)| Some((e.get(*x)?, e.get(*y)?))))
        .chain(lists.filter_map(|q| Some((q.get("x")?, q.get("y")?))))
        .collect()
}

fn shift(e: &mut Value, d: DVec2) {
    let add = |e: &mut Value, k: &str, by: f64| {
        if let Some(v) = e.get(k).and_then(Value::as_f64) {
            e[k] = json!(v + by);
        }
    };
    let both = |e: &mut Value, x: &str, y: &str| {
        add(e, x, d.x);
        add(e, y, d.y);
    };
    for (x, y) in [("x", "y"), ("x1", "y1"), ("x2", "y2"), ("mx", "my")] {
        both(e, x, y);
    }
    for k in ["points", "poles"] {
        e.get_mut(k).and_then(Value::as_array_mut).into_iter().flatten().for_each(|q| both(q, "x", "y"));
    }
}

/// The ends of `e` that lie on a moved point go to where that point went.
fn stretch(e: &mut Value, moved: &HashMap<(i64, i64), DVec2>) {
    let pull = |e: &mut Value, x: &str, y: &str| {
        let at = e.get(x).and_then(Value::as_f64).zip(e.get(y).and_then(Value::as_f64));
        if let Some(to) = at.and_then(|(a, b)| moved.get(&coinc_key(a, b))) {
            e[x] = json!(to.x);
            e[y] = json!(to.y);
        }
    };
    let list = match e.get("type").and_then(Value::as_str) {
        Some("line" | "arc") => {
            pull(e, "x1", "y1");
            pull(e, "x2", "y2");
            return;
        }
        Some("point") => return pull(e, "x", "y"),
        Some("spline") => "points",
        Some("bspline") if e.get("closed").and_then(Value::as_bool) != Some(true) => "poles",
        _ => return,
    };
    let Some(pts) = e.get_mut(list).and_then(Value::as_array_mut) else { return };
    if let Some(q) = pts.first_mut() {
        pull(q, "x", "y");
    }
    if let Some(q) = pts.last_mut() {
        pull(q, "x", "y");
    }
}

pub(super) fn refs(e: &Entity) -> Vec<(i64, DVec2)> {
    e.dim_ref_points().into_iter().map(|(k, q)| (k, DVec2::new(q.x, q.y))).collect()
}

impl Editor {
    /// Takes hold of the shape under a Select press at `p`, to move once the pointer leaves the click threshold.
    pub fn body_start(&mut self, p: DVec2, tol: f64) {
        if self.tool != Tool::Select || self.drag.is_some() {
            return;
        }
        let Some(id) = self.pick_at(p, tol).map(|h| base(&h).to_string()) else { return };
        let Some(doc) = self.entities.iter().find(|e| e["id"] == id) else { return };
        let bound = |k: fn(&(&Value, &Value)) -> bool| if pairs(doc).iter().any(k) { 0.0 } else { 1.0 };
        let free = DVec2::new(bound(|(x, _)| x.is_string()), bound(|(_, y)| y.is_string()));
        let name = pairs(doc).into_iter().find_map(|(x, y)| x.as_str().or(y.as_str()));
        let resolved = solve::resolve(&self.entities, &self.params);
        let shape = resolved.iter().find(|e| e.id() == id);
        let pinned = solve::pinned_at(&resolved, &solve::constraints(&self.constraints));
        let ends = shape.map(refs).unwrap_or_default();
        let held: Vec<Option<DragRefused>> =
            ends.iter().map(|(_, q)| pinned.get(&coinc_key(q.x, q.y)).copied()).collect();
        // A center or a slot's end is fixed, points no other constraint reaches.
        let inside = (self.constraints.iter())
            .any(|c| c["type"] == "fix" && c["e"] == id && ends.iter().all(|(k, _)| c["p"].as_i64() != Some(*k)));
        let hold = match (shape, held.iter().flatten().next()) {
            (Some(Entity::Projected { .. }), _) => Hold::Fixed(t("sketch.projectedFixed")),
            (Some(Entity::Line { .. }), Some(_)) if held.iter().flatten().count() == 1 => {
                Hold::End(ends[usize::from(held[0].is_some())].1)
            }
            (_, Some(DragRefused::Projected)) => Hold::Fixed(t("sketch.projectedFixed")),
            (_, Some(DragRefused::Fix)) => Hold::Fixed(t("sketch.mode.pointFixed")),
            _ if inside => Hold::Fixed(t("sketch.mode.pointFixed")),
            _ if free == DVec2::ZERO => {
                Hold::Fixed(tr!("sketch.problem.boundParameter", name = name.unwrap_or_default()))
            }
            _ => Hold::Free,
        };
        self.drag = Some(Drag {
            entities: self.entities.clone(),
            constraints: self.constraints.clone(),
            from: p,
            moved: false,
            told: false,
            anchors: Vec::new(),
            body: Some(Body { id, hold, free, started: false }),
            axis: None,
            tap: None,
        });
    }

    /// The held shape follows the pointer to `raw`.
    pub(super) fn body_to(&mut self, raw: DVec2, px_per_mm: f64) {
        let Some(d) = &mut self.drag else { return };
        let Some(b) = &mut d.body else { return };
        if !b.started && raw.distance(d.from) * px_per_mm < START_PX {
            return;
        }
        b.started = true;
        self.cursor = Some(Snap::free(raw));
        let slide = raw - d.from;
        match b.hold.clone() {
            Hold::Fixed(why) => {
                if !std::mem::replace(&mut d.told, true) {
                    self.notice = Some(why);
                }
            }
            Hold::End(end) => {
                d.moved = true;
                let how = How::Drag(end, end + slide, self.pick_tol);
                let (out, solved) = solve::solve(&d.entities, &self.constraints, &self.params, how, false);
                if solved.ok {
                    self.body_take(out, solved);
                }
            }
            Hold::Free => {
                d.moved = true;
                self.body_slide(slide);
            }
        }
    }

    fn body_slide(&mut self, slide: DVec2) {
        let Some((d, b)) = self.drag.as_ref().and_then(|d| Some((d, d.body.as_ref()?))) else { return };
        let slide = slide * b.free;
        let was = solve::resolve(&d.entities, &self.params);
        let ends = was.iter().find(|e| e.id() == b.id).map(refs).unwrap_or_default();
        let moved: HashMap<_, _> = ends.iter().map(|(_, q)| (coinc_key(q.x, q.y), *q + slide)).collect();
        let mut entities = d.entities.clone();
        for e in &mut entities {
            if e["id"] == b.id {
                shift(e, slide);
            } else {
                stretch(e, &moved);
            }
        }
        // Polygons, slots and texts are not in the solver.
        if ends.is_empty() {
            self.entities = entities;
            return;
        }
        let mut held = self.constraints.clone();
        held.extend(ends.iter().map(|(k, _)| json!({"type": "fix", "e": b.id, "p": k})));
        let (out, solved) = solve::solve(&entities, &held, &self.params, How::Plain, false);
        if solved.ok && solved.conflicts.is_empty() {
            return self.body_take(out, solved);
        }
        // The constraints do not let it sit there, so only its point nearest the press is pulled along.
        let near = ends.iter().map(|(_, q)| *q).min_by(|x, y| x.distance(d.from).total_cmp(&y.distance(d.from)));
        let to = near.unwrap_or(d.from) + slide;
        let how = How::Drag(to, to, self.pick_tol);
        let (out, solved) = solve::solve(&entities, &self.constraints, &self.params, how, false);
        if solved.ok {
            self.body_take(out, solved);
        }
    }

    /// Keeps what the held points of a body drag would misreport, the freedom and the redundant constraints.
    fn body_take(&mut self, out: Vec<Value>, solved: Solved) {
        let n = self.constraints.len();
        let was = std::mem::take(&mut self.solved);
        let mut next = Solved { over: was.over, dof: was.dof, freedom: was.freedom, ..solved };
        next.conflicts.retain(|i| *i < n);
        self.entities = out;
        self.let_go(&mut next);
        self.solved = next;
    }
}

#[cfg(test)]
#[path = "body_drag_tests.rs"]
mod tests;
