//! The point and curve constraint tools, FundaCAD 1's sketch/constraintTools.ts click flows for Coincident, Tangent,
//! Equal, Concentric, Midpoint, Symmetric and Fix, and its shortcut rule: a key applies to a fitting selection, else
//! arms the tool.

use fundacad_sketch::{Curve, Entity};
use glam::DVec2;
use serde_json::{json, Value};

use super::{dims, relations, snap, Editor, Tool};
use crate::i18n::{t, tr};

pub const KINDS: &[&str] = &["coincident", "tangent", "equal", "concentric", "midpoint", "symmetric", "fix"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Line,
    Circle,
    Arc,
}

pub fn label(kind: &str) -> &'static str {
    match kind {
        "coincident" => "tool.coincident",
        "tangent" => "tool.tangent",
        "equal" => "tool.equal",
        "concentric" => "tool.concentric",
        "midpoint" => "tool.midpoint",
        "symmetric" => "tool.symmetric",
        _ => "tool.fix",
    }
}

fn base(id: &str) -> &str {
    id.split('~').next().unwrap_or(id)
}

/// The .funda type the pair `a`, `b` makes with the `kind` tool, None when the tool refuses the pair.
pub fn pair_type(kind: &str, a: Kind, b: Kind) -> Option<&'static str> {
    let round = |k: Kind| k != Kind::Line;
    match kind {
        "tangent" if round(a) || round(b) => Some("tangent2"),
        "equal" if a == Kind::Line && b == Kind::Line => Some("equal"),
        "equal" if round(a) && round(b) => Some("equalRadius"),
        "concentric" if round(a) && round(b) => Some("concentric"),
        _ => None,
    }
}

/// The point index Fix takes for a whole shape picked with no click on it, FundaCAD 1's singleOptions: a circle's
/// or arc's centre, or the one point a point has.
pub fn whole_fix_point(e: &Entity) -> Option<i64> {
    match e {
        Entity::Arc { .. } => Some(2),
        Entity::Circle { .. } | Entity::Ellipse { .. } | Entity::Point { .. } => Some(0),
        _ => None,
    }
}

impl Editor {
    fn solved_entity(&self, id: &str) -> Option<&Entity> {
        self.solved.entities.iter().find(|e| e.id() == id)
    }

    /// What FundaCAD 1's curveKind reads `id` as, a rectangle side being a line.
    pub fn curve_kind(&self, id: &str) -> Option<Kind> {
        if id.contains('~') {
            return dims::span_of(&self.solved.entities, id).map(|_| Kind::Line);
        }
        match self.solved_entity(id)? {
            Entity::Line { .. } | Entity::Projected { curve: Curve::Line { .. }, .. } => Some(Kind::Line),
            Entity::Circle { .. } | Entity::Projected { curve: Curve::Circle { .. }, .. } => Some(Kind::Circle),
            Entity::Arc { .. } | Entity::Projected { curve: Curve::Arc { .. }, .. } => Some(Kind::Arc),
            _ => None,
        }
    }

    /// The named point nearest `p` within `tol`, FundaCAD 1's resolvePoint, projected shapes left out for Fix.
    pub fn point_at(&self, p: DVec2, tol: f64, skip_projected: bool) -> Option<(String, i64)> {
        let mut best: Option<((String, i64), f64)> = None;
        for e in &self.solved.entities {
            if skip_projected && matches!(e, Entity::Projected { .. }) {
                continue;
            }
            for (k, q) in e.dim_ref_points() {
                let d = DVec2::new(q.x, q.y).distance(p);
                if d <= tol && best.as_ref().is_none_or(|b| d <= b.1) {
                    best = Some(((e.id().to_string(), k), d));
                }
            }
        }
        best.map(|b| b.0)
    }

    /// The point a pending point pick would take at `p`, as a snap so the cursor marks it as FundaCAD 1's snap marker
    /// does, None when the armed tool waits for no point.
    pub fn pick_candidate(&self, p: DVec2, tol: f64) -> Option<snap::Snap> {
        let Tool::Constrain(kind) = self.tool else { return None };
        let waiting = match kind {
            "coincident" | "fix" => true,
            "midpoint" => self.points.is_empty(),
            "symmetric" => self.points.len() < 2,
            _ => false,
        };
        if !waiting {
            return None;
        }
        let (id, k) = self.point_at(p, tol, kind == "fix")?;
        let e = self.solved_entity(&id)?;
        let at = e.dim_ref_points().into_iter().find(|q| q.0 == k)?.1;
        let centre =
            matches!(e, Entity::Circle { .. } | Entity::Ellipse { .. }) || (matches!(e, Entity::Arc { .. }) && k == 2);
        Some(snap::Snap {
            p: DVec2::new(at.x, at.y),
            kind: if centre { snap::Kind::Center } else { snap::Kind::Endpoint },
            r: Some(snap::Ref::Point { entity: id, at: k }),
            guides: Vec::new(),
            label: None,
        })
    }

    /// A click with the `kind` tool armed, the undo label when it added a constraint.
    pub fn pick_click(&mut self, kind: &'static str, p: DVec2, tol: f64) -> Option<String> {
        match kind {
            "fix" => self.fix_click(p, tol),
            "coincident" | "midpoint" | "symmetric" => self.point_click(kind, p, tol),
            _ => {
                let id = self.nearest(p, tol)?;
                self.pair_pick(kind, id)
            }
        }
    }

    /// The second half of FundaCAD 1's tangentClick, equalClick and concentricClick, `id` being the shape clicked.
    pub fn pair_pick(&mut self, kind: &'static str, id: String) -> Option<String> {
        let k = self.curve_kind(&id)?;
        if kind == "concentric" && k == Kind::Line {
            return None;
        }
        let Some(a) = self.first.take() else {
            self.first = Some(id);
            return None;
        };
        if a == id {
            return None;
        }
        let ka = self.curve_kind(&a)?;
        if kind == "tangent" && ka == Kind::Line && k == Kind::Line {
            self.notice = Some(t("sketch.constraint.lineTangent"));
            return None;
        }
        Some(match pair_type(kind, ka, k)? {
            "equal" => self.add_pick(json!({"type": "equal", "l1": a, "l2": id})),
            "concentric" => self.add_pick(json!({"type": "concentric", "c1": a, "c2": id})),
            ty => self.add_pick(json!({"type": ty, "a": a, "b": id})),
        })
    }

    fn point_click(&mut self, kind: &str, p: DVec2, tol: f64) -> Option<String> {
        let ep = self.point_at(p, tol, false);
        let need = if kind == "symmetric" { 2 } else { 1 };
        if self.points.len() < need {
            let ep = ep?;
            if self.points.iter().any(|q| q.0 == ep.0) {
                return None;
            }
            self.points.push(ep);
            return None;
        }
        let picked = std::mem::take(&mut self.points);
        let (a, ai) = picked[0].clone();
        if kind == "coincident" {
            if let Some((b, bi)) = ep {
                return (b != a)
                    .then(|| self.add_pick(json!({"type": "coincident", "e1": a, "p1": ai, "e2": b, "p2": bi})));
            }
            let curve = self.nearest(p, tol).filter(|c| base(c) != a && self.curve_kind(c).is_some())?;
            return Some(self.add_pick(json!({"type": "pointOnCurve", "e": a, "p": ai, "curve": curve})));
        }
        let line = self.nearest(p, tol).filter(|l| self.curve_kind(l) == Some(Kind::Line))?;
        if kind == "midpoint" {
            return (base(&line) != a)
                .then(|| self.add_pick(json!({"type": "midpoint", "e": a, "p": ai, "line": line})));
        }
        let (b, bi) = picked[1].clone();
        Some(self.add_pick(json!({"type": "symmetric", "e1": a, "p1": ai, "e2": b, "p2": bi, "line": line})))
    }

    fn fix_click(&mut self, p: DVec2, tol: f64) -> Option<String> {
        if let Some((e, k)) = self.point_at(p, tol, true) {
            return Some(self.add_pick(json!({"type": "fix", "e": e, "p": k})));
        }
        let hit = self.nearest(p, tol)?;
        if matches!(self.solved_entity(base(&hit)), Some(Entity::Projected { .. })) {
            self.notice = Some(t("sketch.projectedFixed"));
        }
        None
    }

    /// The shortcut or rail button for `kind`. With Select the tool and the selection fitting, FundaCAD 1's
    /// applySelectedConstraint applies it at once, which for one shape is only Fix on a circle, arc or point. Else the
    /// tool is armed, a fitting selection kept as its first pick.
    pub fn pick_key(&mut self, kind: &'static str) -> Option<String> {
        if let Some(done) = self.apply_pair_key(kind) {
            return Some(done);
        }
        let sel = self.single();
        if self.tool == Tool::Select && kind == "fix" {
            let at = sel
                .as_deref()
                .and_then(|s| self.solved_entity(s))
                .and_then(|e| whole_fix_point(e).map(|k| (e.id().to_string(), k)));
            if let Some((e, k)) = at {
                return Some(self.add_pick(json!({"type": "fix", "e": e, "p": k})));
            }
        }
        let kept = self.set_tool(Tool::Constrain(kind));
        let Some(s) = sel else { return kept };
        match kind {
            "tangent" | "equal" => self.first = self.curve_kind(&s).map(|_| s),
            "concentric" => self.first = self.curve_kind(&s).filter(|k| *k != Kind::Line).map(|_| s),
            "coincident" | "midpoint" | "symmetric" => {
                let pts = self.solved_entity(&s).map(Entity::dim_ref_points).unwrap_or_default();
                if let [(k, _)] = pts.as_slice() {
                    self.points.push((s, *k));
                }
            }
            _ => {}
        }
        kept
    }

    pub(super) fn add_pick(&mut self, c: Value) -> String {
        self.constraints.push(c);
        self.resolve(true);
        let last = self.constraints.len() - 1;
        let rows = relations::constraint_rows(
            &self.entities,
            &self.constraints[last..],
            &Default::default(),
            &Default::default(),
        );
        let kind = self.constraints[last]["type"].as_str().unwrap_or_default().to_string();
        tr!("step.label.add", step = rows.first().map(|r| r.name.clone()).unwrap_or(kind))
    }
}

#[cfg(test)]
#[path = "constraint_picks_tests.rs"]
mod tests;
