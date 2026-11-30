//! FundaCAD 1's sketch selection, sketchMode.ts `selected`: a set of shapes. A click picks one, Shift+click toggles
//! one in or out, a click on empty space clears it unless Shift is held, and Esc clears it.

use super::Editor;

/// The shape id without a rectangle side's `~k`.
pub fn base(id: &str) -> &str {
    id.split('~').next().unwrap_or(id)
}

impl Editor {
    /// The selected shape when exactly one is selected, as the paths that act on a single shape need.
    pub fn single(&self) -> Option<String> {
        match self.selected.as_slice() {
            [one] => Some(one.clone()),
            _ => None,
        }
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
            (Some(h), false) => self.selected = vec![h],
            (None, true) => {}
            (None, false) => self.selected.clear(),
        }
    }
}

#[cfg(test)]
#[path = "selection_tests.rs"]
mod tests;
