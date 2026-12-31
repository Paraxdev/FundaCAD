//! FundaCAD 1's sketch selection, sketchMode.ts `selected`: a set of shapes. A click picks one, Shift+click toggles
//! one in or out, a click on empty space clears it unless Shift is held, and Esc clears it.

use fundacad_sketch::Entity;
use glam::DVec2;

use super::{point_refs::PointRef, Editor};

/// The shape id without a rectangle side's `~k`.
pub fn base(id: &str) -> &str {
    id.split('~').next().unwrap_or(id)
}

impl Editor {
    /// The selected shape when exactly one is selected, as the paths that act on a single shape need.
    pub fn single(&self) -> Option<String> {
        match self.selected.as_slice() {
            [one] if self.sel_points.is_empty() => Some(one.clone()),
            _ => None,
        }
    }

    pub fn select_only(&mut self, ids: Vec<String>) {
        self.selected = ids;
        self.sel_points.clear();
    }

    /// The selection as points, when it holds nothing else.
    pub(super) fn selected_points(&self) -> Option<Vec<PointRef>> {
        let entity = |id: &String| matches!(self.solved_entity_of(id), Some(Entity::Point { .. }));
        let any = !self.selected.is_empty() || !self.sel_points.is_empty();
        (any && self.selected.iter().all(entity))
            .then(|| self.selected.iter().map(|id| (id.clone(), 0)).chain(self.sel_points.iter().cloned()).collect())
    }

    /// The selected shapes by id, each once, a rectangle side standing for its rectangle.
    pub fn selected_bases(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for s in &self.selected {
            let b = base(s);
            if !out.iter().any(|o| o == b) {
                out.push(b.to_string());
            }
        }
        out
    }

    pub fn is_selected(&self, id: &str) -> bool {
        self.selected.iter().any(|s| base(s) == base(id))
    }

    /// The shape a Select click or right click at `p` takes: a point entity within `tol` first, as it has no extent
    /// a curve through it could otherwise always win, then the nearest curve, then the text whose block holds `p`.
    pub fn pick_at(&self, p: DVec2, tol: f64) -> Option<String> {
        let point = self
            .solved
            .entities
            .iter()
            .filter_map(|e| match e {
                Entity::Point { id, x, y, .. } => Some((id, DVec2::new(*x, *y).distance(p))),
                _ => None,
            })
            .filter(|(_, d)| *d <= tol)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        point
            .map(|(id, _)| id.clone())
            .or_else(|| self.nearest(p, tol))
            .or_else(|| self.text_at(p, tol)?["id"].as_str().map(str::to_string))
    }

    /// A Select click on `hit`, the shape under the cursor if any.
    pub fn select_click(&mut self, hit: Option<String>, shift: bool) {
        match (hit, shift) {
            (Some(h), true) => {
                let before = self.selected.len();
                self.selected.retain(|s| base(s) != base(&h));
                if self.selected.len() == before {
                    self.selected.push(h);
                }
            }
            (Some(h), false) => self.select_only(vec![h]),
            (None, true) => {}
            (None, false) => self.select_only(Vec::new()),
        }
    }
}

#[cfg(test)]
#[path = "selection_tests.rs"]
mod tests;
