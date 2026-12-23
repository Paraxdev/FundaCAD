use fundacad_client::Doc;

const LIMIT: usize = 200;

struct Step {
    /// The document as it was before the step.
    doc: Doc,
    key: Option<String>,
    /// What the step did, when its maker knows better than a diff of the two documents.
    label: Option<String>,
}

/// Undo and redo of whole documents. Steps with the same merge key in a row are one step, so repeated drags of one
/// face undo together, until something else is picked.
#[derive(Default)]
pub struct UndoStack {
    done: Vec<Step>,
    undone: Vec<Step>,
    /// The key the last step can still take more changes under.
    open: Option<String>,
    mark: Option<Mark>,
}

/// How deep both lists were when a session began, neither undo nor redo goes past it.
struct Mark {
    done: usize,
    undone: usize,
}

impl UndoStack {
    /// The document changed from `before`. A `key` equal to the open one folds the change into the last step.
    pub fn record(&mut self, before: Doc, key: Option<String>, label: Option<String>) {
        if key.is_some() && key == self.open && !self.done.is_empty() {
            return;
        }
        if self.done.len() == LIMIT {
            self.done.remove(0);
            if let Some(m) = &mut self.mark {
                m.done = m.done.saturating_sub(1);
            }
        }
        self.done.push(Step { doc: before, key: key.clone(), label });
        self.undone.clear();
        if let Some(m) = &mut self.mark {
            m.undone = 0;
        }
        self.open = key;
    }

    /// Starts a session undo cannot leave.
    pub fn hold(&mut self) {
        self.mark = Some(Mark { done: self.done.len(), undone: self.undone.len() });
        self.open = None;
    }

    pub fn release(&mut self) {
        self.mark = None;
    }

    /// The key the last step still folds changes into.
    pub fn open_key(&self) -> Option<&str> {
        self.open.as_deref()
    }

    /// Ends the merge window.
    pub fn close(&mut self) {
        self.open = None;
    }

    /// Drops the step still open under `key` and gives back the document from before it, for a gesture cancelled
    /// midway. None when no step is open under that key.
    pub fn take_open(&mut self, key: &str) -> Option<Doc> {
        if self.open.as_deref() != Some(key) {
            return None;
        }
        self.open = None;
        self.done.pop().map(|s| s.doc)
    }

    /// The document to go back to, given the one shown now.
    pub fn undo(&mut self, now: Doc) -> Option<Doc> {
        if !self.can_undo() {
            return None;
        }
        let step = self.done.pop()?;
        self.undone.push(Step { doc: now, key: step.key, label: step.label });
        self.open = None;
        Some(step.doc)
    }

    pub fn redo(&mut self, now: Doc) -> Option<Doc> {
        if !self.can_redo() {
            return None;
        }
        let step = self.undone.pop()?;
        self.done.push(Step { doc: now, key: step.key, label: step.label });
        self.open = None;
        Some(step.doc)
    }

    /// The words of the step an undo or a redo would take, given the document shown now, as "Fillet 2".
    pub fn label(&self, undo: bool, now: &Doc) -> Option<String> {
        let step = if undo {
            self.done.last().filter(|_| self.can_undo())
        } else {
            self.undone.last().filter(|_| self.can_redo())
        }?;
        Some(step.label.clone().unwrap_or_else(|| {
            let (before, after) = if undo { (&step.doc, now) } else { (now, &step.doc) };
            crate::timeline::labels::step_label(before, after)
        }))
    }

    pub fn can_undo(&self) -> bool {
        self.done.len() > self.mark.as_ref().map_or(0, |m| m.done)
    }

    pub fn can_redo(&self) -> bool {
        self.undone.len() > self.mark.as_ref().map_or(0, |m| m.undone)
    }
}

#[cfg(test)]
#[path = "undo_tests.rs"]
mod tests;
