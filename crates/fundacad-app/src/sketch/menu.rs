//! FundaCAD 1's right click menus inside a sketch, sketchMode.ts onContextMenu, openDimensionMenu and modifyFlow.ts
//! openOffsetMenu: which rows show for the tool, the selection and the point clicked, and what each does.

use fundacad_sketch::Entity;
use glam::DVec2;
use serde_json::{json, Value};

use super::point_refs::PointRef;
use super::selection::base;
use super::{fresh_id, Editor, Tool};
use crate::i18n::{t, tr};

#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    /// Nothing under the cursor or selected, so a near miss followed by an idle Esc cannot close the sketch unwarned.
    Exit,
    BreakLink(usize),
    EditAsControlPoints,
    DeletePole,
    CloseCurve {
        enabled: bool,
    },
    OpenCurve,
    /// Horizontal or Vertical on the selected line.
    Rule(&'static str),
    /// A fix on point `p` of the selected shape, `label` its sketch.constraint key.
    Fix {
        p: i64,
        label: &'static str,
    },
    Radius,
    /// The Dimension tool's Radius or Diameter choice, checked when chosen.
    DimRound(&'static str, bool),
    /// A pair constraint on a multi-selection.
    Pair(super::pairs::Pair),
    Construction(bool),
    Delete(usize),
    Driven(bool),
    Chain(bool),
    Flip {
        enabled: bool,
    },
    Ok {
        enabled: bool,
    },
    Cancel {
        enabled: bool,
    },
    Separator,
}

impl Entry {
    pub fn label(&self) -> String {
        match self {
            Entry::Exit => t("rail.exitSketching"),
            Entry::BreakLink(n) => tr!("sketch.menu.breakLink", n = *n),
            Entry::EditAsControlPoints => t("sketch.menu.editAsControlPoints"),
            Entry::DeletePole => t("sketch.menu.deleteControlPoint"),
            Entry::CloseCurve { .. } => t("sketch.menu.closeCurve"),
            Entry::OpenCurve => t("sketch.menu.openCurve"),
            Entry::Rule(kind) => t(super::rules::label(kind)),
            Entry::Fix { label, .. } => t(&format!("sketch.constraint.{label}")),
            Entry::Radius => t("sketch.menu.radius"),
            Entry::DimRound(kind, _) => t(&format!("sketch.constraint.{kind}")),
            Entry::Pair(p) => t(&format!("sketch.constraint.{}", p.label)),
            Entry::Construction(_) => t("sketchPalette.toggle.construction"),
            Entry::Delete(n) => tr!("sketch.menu.delete", n = *n),
            Entry::Driven(_) => t("sketch.menu.driven"),
            Entry::Chain(_) => t("sketch.offset.chain"),
            Entry::Flip { .. } => t("sketch.offset.flip"),
            Entry::Ok { .. } => t("sketch.offset.ok"),
            Entry::Cancel { .. } => t("sketch.menu.cancel"),
            Entry::Separator => String::new(),
        }
    }

    /// The command whose key the row shows.
    pub fn command(&self) -> Option<&'static str> {
        Some(match self {
            Entry::Exit => "finish-sketch",
            Entry::BreakLink(_) => "break-link",
            Entry::Rule(kind) => kind,
            Entry::Pair(p) => p.tool,
            Entry::Fix { label: "fixCentre" | "fix", .. } => "fix",
            Entry::Construction(_) => "construction",
            Entry::Delete(_) | Entry::DeletePole => "delete",
            _ => return None,
        })
    }

    pub fn checked(&self) -> Option<bool> {
        match self {
            Entry::Construction(on) | Entry::Driven(on) | Entry::Chain(on) | Entry::DimRound(_, on) => Some(*on),
            _ => None,
        }
    }

    pub fn enabled(&self) -> bool {
        match self {
            Entry::CloseCurve { enabled }
            | Entry::Flip { enabled }
            | Entry::Ok { enabled }
            | Entry::Cancel { enabled } => *enabled,
            _ => true,
        }
    }
}

impl Editor {
    /// The rows a right click at `at` opens, empty for a tool FundaCAD 1 gives none. In Select the shape under the
    /// cursor becomes the selection first, as FundaCAD 1 does.
    pub fn menu(&mut self, at: Option<DVec2>, tol: f64) -> Vec<Entry> {
        match self.tool {
            Tool::Offset => self.offset_menu(),
            Tool::Dimension => vec![
                Entry::DimRound("radius", self.dim_round == Some("radius")),
                Entry::DimRound("diameter", self.dim_round == Some("diameter")),
                Entry::Separator,
                Entry::Driven(self.reference),
            ],
            Tool::Select => self.select_menu(at, tol),
            _ => Vec::new(),
        }
    }

    fn offset_menu(&self) -> Vec<Entry> {
        let picked = self.offset.is_some();
        vec![
            Entry::Chain(self.offset_chain),
            Entry::Flip { enabled: picked },
            Entry::Separator,
            Entry::Ok { enabled: picked },
            Entry::Cancel { enabled: picked },
        ]
    }

    fn select_menu(&mut self, at: Option<DVec2>, tol: f64) -> Vec<Entry> {
        let near = |r: &PointRef, p: DVec2| self.ref_pos(r).is_some_and(|q| q.distance(p) <= tol);
        let on_point = self.selected.len() + self.sel_points.len() > 1
            && at.is_some_and(|p| self.sel_points.iter().any(|r| near(r, p)));
        if let Some(hit) = at.filter(|_| !on_point).and_then(|p| self.pick_at(p, tol)) {
            if !self.is_selected(&hit) {
                self.select_only(vec![hit]);
            }
        }
        if let Some(pole) = at.and_then(|p| self.pole_at(p, tol)) {
            self.pole = Some(pole);
        }
        if self.selected.is_empty() && self.sel_points.len() < 2 {
            return vec![Entry::Exit];
        }
        let ids = self.selected_bases();
        let mut out = Vec::new();
        let linked = self.linked_selection().len();
        if linked > 0 {
            out.push(Entry::BreakLink(linked));
        }
        if ids.iter().any(|id| matches!(self.solved_entity_of(id), Some(Entity::Spline { .. }))) {
            out.push(Entry::EditAsControlPoints);
        }
        let bsplines: Vec<(usize, bool)> = ids
            .iter()
            .filter_map(|id| match self.solved_entity_of(id) {
                Some(Entity::Bspline { poles, closed, .. }) => Some((poles.len(), *closed)),
                _ => None,
            })
            .collect();
        if !bsplines.is_empty() {
            out.push(match bsplines.iter().all(|b| b.1) {
                true => Entry::OpenCurve,
                false => Entry::CloseCurve { enabled: bsplines.iter().all(|b| b.0 >= 3) },
            });
            if self.selected_pole().is_some() {
                out.push(Entry::DeletePole);
            }
            out.push(Entry::Separator);
        }
        let rules = match self.single() {
            Some(sel) => self.single_options(&sel, at, tol),
            None => self.pair_options(at, tol).into_iter().map(Entry::Pair).collect(),
        };
        if !rules.is_empty() {
            out.extend(rules);
            if !ids.is_empty() {
                out.push(Entry::Separator);
            }
        }
        if ids.is_empty() {
            return if out.is_empty() { vec![Entry::Exit] } else { out };
        }
        out.push(Entry::Construction(ids.iter().all(|id| self.is_construction(id))));
        out.push(Entry::Separator);
        out.push(Entry::Delete(ids.len()));
        out
    }

    pub(super) fn solved_entity_of(&self, id: &str) -> Option<&Entity> {
        self.solved.entities.iter().find(|e| e.id() == id)
    }

    /// FundaCAD 1's constraintTools singleOptions for the one selected shape, `at` naming the point clicked on it.
    fn single_options(&self, sel: &str, at: Option<DVec2>, tol: f64) -> Vec<Entry> {
        let clicked = at.and_then(|p| self.point_at(p, tol, false)).filter(|(id, _)| id == base(sel)).map(|(_, k)| k);
        if sel.contains('~') {
            // A rectangle side offers nothing, but a click on one of its corners still offers Fix there.
            return clicked.map(|p| Entry::Fix { p, label: "fix" }).into_iter().collect();
        }
        let Some(e) = self.solved_entity_of(sel) else { return Vec::new() };
        let mut out = Vec::new();
        match e {
            Entity::Line { .. } => out.extend([Entry::Rule("horizontal"), Entry::Rule("vertical")]),
            Entity::Projected { .. } => return out,
            Entity::Circle { .. } | Entity::Arc { .. } => {
                let arc = matches!(e, Entity::Arc { .. });
                out.push(Entry::Fix { p: if arc { 2 } else { 0 }, label: "fixCentre" });
                if arc {
                    out.push(Entry::Fix { p: 0, label: "fixStart" });
                    out.push(Entry::Fix { p: 1, label: "fixEnd" });
                }
                if !self.sized(sel) {
                    out.push(Entry::Radius);
                }
                return out;
            }
            Entity::Ellipse { .. } => {
                out.push(Entry::Fix { p: 0, label: "fixCentre" });
                return out;
            }
            _ => {}
        }
        let only = match e.dim_ref_points().as_slice() {
            [(k, _)] => Some(*k),
            _ => None,
        };
        if let Some(p) = clicked.or(only) {
            out.push(Entry::Fix { p, label: "fix" });
        }
        out
    }

    fn sized(&self, id: &str) -> bool {
        self.constraints.iter().any(|c| {
            let ty = c.get("type").and_then(Value::as_str);
            (ty == Some("radius") && c.get("e").and_then(Value::as_str) == Some(id))
                || (ty == Some("diameter") && c.get("circle").and_then(Value::as_str) == Some(id))
        })
    }

    /// Runs a row on the editor, the undo label when it changed the sketch. Exit and Driven belong to the viewport.
    pub fn menu_run(&mut self, entry: &Entry) -> Option<String> {
        let sel = self.single();
        match entry {
            Entry::BreakLink(_) => self.break_link(),
            Entry::EditAsControlPoints => self.edit_as_control_points(),
            Entry::DeletePole => self.delete_pole(),
            Entry::CloseCurve { .. } | Entry::OpenCurve => {
                let ids = self.selected_bases();
                let closed = matches!(entry, Entry::CloseCurve { .. });
                let curves = self.entities.iter_mut().filter(|e| {
                    e.get("type").and_then(Value::as_str) == Some("bspline")
                        && e.get("id").and_then(Value::as_str).is_some_and(|id| ids.iter().any(|i| i == id))
                });
                let mut n = 0;
                for e in curves {
                    e["closed"] = json!(closed);
                    // The knot count depends on closure, so stored knots no longer fit, as in FundaCAD 1.
                    if let Some(o) = e.as_object_mut() {
                        o.remove("knots");
                    }
                    n += 1;
                }
                if n == 0 {
                    return None;
                }
                self.resolve(false);
                Some(entry.label())
            }
            Entry::Rule(kind) => self.constrain(kind),
            Entry::Pair(p) => self.apply_pair(p),
            Entry::DimRound(kind, on) => {
                self.dim_round = (!on).then_some(*kind);
                None
            }
            Entry::Fix { p, .. } => Some(self.add_pick(json!({"type": "fix", "e": base(sel.as_deref()?), "p": p}))),
            Entry::Radius => {
                let id = sel?;
                let r = self.solved_entity_of(&id)?.as_round()?.1;
                let c = json!({"type": "radius", "id": fresh_id("d", &self.taken()), "e": id, "value": (r * 1e6).round() / 1e6});
                Some(self.add_pick(c))
            }
            Entry::Construction(_) => self.toggle_construction(),
            Entry::Delete(_) => self.delete_shapes(),
            Entry::Chain(_) => {
                self.toggle_offset_chain();
                None
            }
            Entry::Flip { .. } => {
                self.flip_offset();
                None
            }
            Entry::Ok { .. } => self.commit_offset(),
            Entry::Cancel { .. } => {
                self.cancel_modify();
                None
            }
            Entry::Exit | Entry::Driven(_) | Entry::Separator => None,
        }
    }

    /// Puts the offset on the other side of its curve. A typed distance owns the side through its sign, so its sign
    /// turns with it.
    pub fn flip_offset(&mut self) {
        let signed = self.typed().is_some_and(|v| v.is_ok_and(|v| v != 0.0));
        let Some(o) = &mut self.offset else { return };
        o.side = -o.side;
        if let Some(text) = &mut self.entry {
            if signed {
                *text = match text.trim().strip_prefix('-') {
                    Some(rest) => rest.to_string(),
                    None => format!("-{}", text.trim()),
                };
            }
        }
    }
}

#[cfg(test)]
#[path = "menu_tests.rs"]
mod tests;
