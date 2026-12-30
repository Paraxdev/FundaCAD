//! The line constraint tools, FundaCAD 1's sketch/constraintTools.ts click flows for Horizontal, Vertical, Parallel,
//! Perpendicular and Collinear, and its shortcut rule: a key applies to a fitting selection, else arms the tool.

use fundacad_sketch::Entity;
use glam::DVec2;
use serde_json::json;

use super::{dims, relations, Editor, Tool};
use crate::i18n::{t, tr};

pub const ONE_LINE: &[&str] = &["horizontal", "vertical"];
pub const TWO_LINES: &[&str] = &["parallel", "perpendicular", "collinear"];

/// The command label, the rail's tool name.
pub fn label(kind: &str) -> &'static str {
    match kind {
        "horizontal" => "tool.horizontal",
        "vertical" => "tool.vertical",
        "parallel" => "tool.parallel",
        "perpendicular" => "tool.perpendicular",
        _ => "tool.collinear",
    }
}

impl Editor {
    fn plain_line(&self, id: &str) -> bool {
        matches!(self.solved.entities.iter().find(|e| e.id() == id), Some(Entity::Line { .. }))
    }

    /// A line, a projected line or a rectangle side, what FundaCAD 1's lineOperand takes.
    fn line_operand(&self, id: &str) -> bool {
        dims::span_of(&self.solved.entities, id).is_some()
    }

    /// A click at `p` with the `kind` tool armed. Horizontal and Vertical also line up two points.
    pub fn rule_click(&mut self, kind: &'static str, p: DVec2, tol: f64) -> Option<String> {
        if let Some(b) = self.point_pick(p, tol) {
            let Some(a) = self.points.pop() else {
                self.points.push(b);
                self.notice = Some(t("sketch.constraint.pickSecond"));
                return None;
            };
            let ty = format!("{kind}Points");
            return Some(self.add_pick(json!({"type": ty, "e1": a.0, "p1": a.1, "e2": b.0, "p2": b.1})));
        }
        let id = self.nearest(p, tol)?;
        if ONE_LINE.contains(&kind) {
            self.points.clear();
        }
        self.rule_pick(kind, id)
    }

    /// A click on `id` with the `kind` tool armed, the undo label when it added a constraint.
    pub fn rule_pick(&mut self, kind: &'static str, id: String) -> Option<String> {
        if ONE_LINE.contains(&kind) {
            if self.plain_line(&id) {
                return Some(self.add_rule(json!({"type": kind, "line": id})));
            }
            if matches!(self.solved.entities.iter().find(|e| e.id() == id), Some(Entity::Projected { .. }))
                && self.line_operand(&id)
            {
                self.notice = Some(t("sketch.projectedFixed"));
            }
            return None;
        }
        if !self.line_operand(&id) {
            return None;
        }
        match self.first.take() {
            None => {
                self.first = Some(id);
                None
            }
            Some(a) if a == id => None,
            Some(a) => Some(self.add_rule(json!({"type": kind, "l1": a, "l2": id}))),
        }
    }

    /// The shortcut or rail button for `kind`: applied to the selected line when it fits and Select is the tool, as
    /// FundaCAD 1's applySelectedConstraint, else the tool armed with a selected line as its first pick.
    pub fn rule_key(&mut self, kind: &'static str) -> Option<String> {
        if let Some(done) = self.apply_pair_key(kind) {
            return done;
        }
        let (sel, pts) = (self.single(), self.selected_points());
        if self.tool == Tool::Select && ONE_LINE.contains(&kind) && sel.as_deref().is_some_and(|s| self.plain_line(s)) {
            return self.constrain(kind);
        }
        let kept = self.set_tool(Tool::Constrain(kind));
        if let Some(pts) = pts.filter(|p| ONE_LINE.contains(&kind) && p.len() == 1) {
            self.points = pts;
        }
        if TWO_LINES.contains(&kind) {
            self.first = sel.filter(|s| self.line_operand(s));
        }
        kept
    }

    fn add_rule(&mut self, c: serde_json::Value) -> String {
        self.constraints.push(c);
        self.resolve(true);
        let last = self.constraints.len() - 1;
        let kind = self.constraints[last]["type"].as_str().unwrap_or_default().to_string();
        if ONE_LINE.contains(&kind.as_str()) {
            let line = self.constraints[last]["line"].as_str().unwrap_or_default().to_string();
            return tr!("sketch.step.align", kind = kind, name = dims::shape_name(&self.entities, &line));
        }
        let rows = relations::constraint_rows(
            &self.entities,
            &self.constraints[last..],
            &Default::default(),
            &Default::default(),
        );
        tr!("step.label.add", step = rows.first().map(|r| r.name.clone()).unwrap_or(kind))
    }
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
