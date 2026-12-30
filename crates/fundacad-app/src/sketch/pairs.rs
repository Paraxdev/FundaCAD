//! FundaCAD 1's constraintTools.ts `applicable` for two or more selected shapes: the pair constraints the selection
//! takes, chained to the first shape for three or more, as the right click menu rows and the constraint keys apply.

use fundacad_sketch::Entity;
use glam::DVec2;
use serde_json::{json, Value};

use super::picks::Kind;
use super::selection::base;
use super::{Editor, Tool};
use crate::i18n::{t, tr};

#[derive(Clone, Debug, PartialEq)]
pub struct Pair {
    /// Its sketch.constraint key.
    pub label: &'static str,
    /// The tool whose key applies it.
    pub tool: &'static str,
    pub cs: Vec<Value>,
}

struct Op {
    id: String,
    kind: Option<Kind>,
    /// A whole plain line, the one shape Horizontal and Vertical take.
    line: bool,
    round_centre: Option<i64>,
    point: Option<i64>,
    explicit: bool,
}

impl Editor {
    fn op(&self, id: &str, clicked: Option<&(String, i64)>) -> Option<Op> {
        if id.contains('~') {
            return (self.curve_kind(id) == Some(Kind::Line)).then(|| Op {
                id: id.to_string(),
                kind: Some(Kind::Line),
                line: false,
                round_centre: None,
                point: None,
                explicit: false,
            });
        }
        let e = self.solved.entities.iter().find(|e| e.id() == id)?;
        let pts = e.dim_ref_points();
        let explicit = clicked.filter(|c| c.0 == id).map(|c| c.1);
        let point = explicit.or(match pts.as_slice() {
            [(k, _)] => Some(*k),
            _ => None,
        });
        Some(Op {
            id: id.to_string(),
            kind: self.curve_kind(id),
            line: matches!(e, Entity::Line { .. }),
            round_centre: Some(if matches!(e, Entity::Arc { .. }) { 2 } else { 0 }),
            point,
            explicit: explicit.is_some(),
        })
    }

    /// The pair constraints for the selection when it holds two or more shapes, `at` the point right clicked.
    pub fn pair_options(&self, at: Option<DVec2>, tol: f64) -> Vec<Pair> {
        if self.selected.len() + self.sel_points.len() < 2 {
            return Vec::new();
        }
        let clicked = at.and_then(|p| self.point_at(p, tol, false));
        let mut ops: Vec<Op> = Vec::new();
        for id in &self.selected {
            match self.op(id, clicked.as_ref()) {
                Some(o) if !ops.iter().any(|x| x.id == o.id) => ops.push(o),
                _ => return Vec::new(),
            }
        }
        for (id, k) in &self.sel_points {
            if ops.iter().any(|x| base(&x.id) == id) {
                return Vec::new();
            }
            let point = Some(*k);
            ops.push(Op { id: id.clone(), kind: None, line: false, round_centre: None, point, explicit: true });
        }
        options(&ops)
    }

    /// FundaCAD 1's applySelectedConstraint for a multi-selection, None when `tool` does not fit it, else the undo
    /// label when it added something.
    pub fn apply_pair_key(&mut self, tool: &str) -> Option<Option<String>> {
        if self.tool != Tool::Select {
            return None;
        }
        let opt = self.pair_options(None, 0.0).into_iter().find(|o| o.tool == tool)?;
        Some(self.apply_pair(&opt))
    }

    pub fn apply_pair(&mut self, opt: &Pair) -> Option<String> {
        let mut cs = opt.cs.clone();
        cs.retain(|c| !self.already_fixed(c));
        if cs.is_empty() {
            return None;
        }
        for mut c in cs {
            self.settle_origin(&mut c);
            self.constraints.push(c);
        }
        self.resolve(true);
        Some(tr!("step.label.add", step = t(&format!("sketch.constraint.{}", opt.label))))
    }
}

fn options(ops: &[Op]) -> Vec<Pair> {
    let mut out = Vec::new();
    let mut add = |label: &'static str, tool: &'static str, cs: Vec<Value>| {
        if !cs.is_empty() {
            out.push(Pair { label, tool, cs });
        }
    };
    let (first, rest) = (&ops[0], &ops[1..]);
    let all = |f: &dyn Fn(&Op) -> bool| ops.iter().all(f);
    let chain = |f: &dyn Fn(&Op, &Op) -> Value| rest.iter().map(|o| f(first, o)).collect::<Vec<_>>();
    let is_line = |o: &Op| o.kind == Some(Kind::Line);
    let is_rnd = |o: &Op| matches!(o.kind, Some(Kind::Circle | Kind::Arc));
    let has_pt = |o: &Op| o.point.is_some();
    let two = ops.len() == 2;

    if all(&|o| o.line) {
        add("horizontal", "horizontal", ops.iter().map(|o| json!({"type": "horizontal", "line": o.id})).collect());
        add("vertical", "vertical", ops.iter().map(|o| json!({"type": "vertical", "line": o.id})).collect());
    }
    if all(&is_line) {
        add("parallel", "parallel", chain(&|a, b| json!({"type": "parallel", "l1": a.id, "l2": b.id})));
        if two {
            add(
                "perpendicular",
                "perpendicular",
                chain(&|a, b| json!({"type": "perpendicular", "l1": a.id, "l2": b.id})),
            );
        }
        add("equal", "equal", chain(&|a, b| json!({"type": "equal", "l1": a.id, "l2": b.id})));
        add("collinear", "collinear", chain(&|a, b| json!({"type": "collinear", "l1": a.id, "l2": b.id})));
    } else if all(&is_rnd) {
        add("concentric", "concentric", chain(&|a, b| json!({"type": "concentric", "c1": a.id, "c2": b.id})));
        add("equal", "equal", chain(&|a, b| json!({"type": "equalRadius", "a": a.id, "b": b.id})));
        if two {
            add("tangent", "tangent", chain(&|a, b| json!({"type": "tangent2", "a": a.id, "b": b.id})));
        }
    } else if two && all(&|o| o.kind.is_some()) {
        add("tangent", "tangent", chain(&|a, b| json!({"type": "tangent2", "a": a.id, "b": b.id})));
    }

    // A curve picked whole offers point on curve before Coincident, a curve picked by a clicked point the other way.
    let curve_options = |clicked: bool, add: &mut dyn FnMut(&'static str, &'static str, Vec<Value>)| {
        if !two {
            return;
        }
        for (pt, cv) in [(first, &rest[0]), (&rest[0], first)] {
            let Some(p) = pt.point else { continue };
            if cv.explicit != clicked || cv.kind.is_none() || base(&cv.id) == pt.id {
                continue;
            }
            let centre = is_rnd(pt) && Some(p) == pt.round_centre;
            if centre && !pt.explicit && cv.kind != Some(Kind::Line) {
                continue;
            }
            let on_line = cv.kind == Some(Kind::Line);
            let label = match (centre, on_line) {
                (true, true) => "centreOnLine",
                (true, false) => "centreOnCurve",
                _ => "onCurve",
            };
            add(label, "coincident", vec![json!({"type": "pointOnCurve", "e": pt.id, "p": p, "curve": cv.id})]);
            if on_line {
                let label = if centre { "centreAtMidpoint" } else { "midpoint" };
                add(label, "midpoint", vec![json!({"type": "midpoint", "e": pt.id, "p": p, "line": cv.id})]);
            }
        }
    };
    curve_options(false, &mut add);

    if all(&has_pt) {
        let pts =
            |ty: &'static str| chain(&|a, b| json!({"type": ty, "e1": a.id, "p1": a.point, "e2": b.id, "p2": b.point}));
        if !all(&is_rnd) {
            add("coincident", "coincident", pts("coincident"));
        }
        curve_options(true, &mut add);
        add("alignHorizontally", "horizontal", pts("horizontalPoints"));
        add("alignVertically", "vertical", pts("verticalPoints"));
    }

    if ops.len() == 3 {
        let axis: Vec<&Op> = ops.iter().filter(|o| is_line(o) && !has_pt(o)).collect();
        let pts: Vec<&Op> = ops.iter().filter(|o| has_pt(o)).collect();
        if let ([ax], [a, b]) = (axis.as_slice(), pts.as_slice()) {
            add(
                "symmetric",
                "symmetric",
                vec![json!({"type": "symmetric", "e1": a.id, "p1": a.point, "e2": b.id, "p2": b.point, "line": ax.id})],
            );
        }
    }
    out
}

#[cfg(test)]
#[path = "pairs_tests.rs"]
mod tests;
