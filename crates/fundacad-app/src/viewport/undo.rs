use fundacad_client::Doc;

const LIMIT: usize = 200;

struct Step {
    /// The document as it was before the step.
    doc: Doc,
    key: Option<String>,
    /// What the step did, when its maker knows better than a diff of the two documents.
    label: Option<String>,
    /// How far the built in room was turned on the other side of the step, for one that turned it. It is a view
    /// setting, so the documents hold nothing of it.
    turn: Option<f32>,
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
    /// The redo the last step dropped and how much of it was out of reach, until anything else happens.
    dropped: Option<(Vec<Step>, usize)>,
}

/// How deep both lists were when a session began, neither undo nor redo goes past it.
struct Mark {
    done: usize,
    undone: usize,
}

impl UndoStack {
    /// The document changed from `before`. A `key` equal to the open one folds the change into the last step.
    pub fn record(&mut self, before: Doc, key: Option<String>, label: Option<String>) {
        self.push(Step { doc: before, key, label, turn: None });
    }

    /// The built in room was turned from `turn`, the document stays `doc`.
    pub fn record_turn(&mut self, doc: Doc, turn: f32, key: String, label: String) {
        self.push(Step { doc, key: Some(key), label: Some(label), turn: Some(turn) });
    }

    fn push(&mut self, step: Step) {
        let key = step.key.clone();
        if key.is_some() && key == self.open && !self.done.is_empty() {
            return;
        }
        if self.done.len() == LIMIT {
            self.done.remove(0);
            if let Some(m) = &mut self.mark {
                m.done = m.done.saturating_sub(1);
            }
        }
        self.done.push(step);
        let below = self.mark.as_mut().map_or(0, |m| std::mem::take(&mut m.undone));
        self.dropped = Some((std::mem::take(&mut self.undone), below));
        self.open = key;
    }

    /// Starts a session undo cannot leave.
    pub fn hold(&mut self) {
        self.mark = Some(Mark { done: self.done.len(), undone: self.undone.len() });
        self.dropped = None;
        self.open = None;
    }

    pub fn release(&mut self) {
        self.mark = None;
        self.dropped = None;
    }

    /// Drops every step since `hold`, for a session given up.
    pub fn rewind(&mut self) {
        if let Some(m) = &self.mark {
            self.done.truncate(m.done);
            self.undone.truncate(m.undone);
        }
        self.dropped = None;
        self.open = None;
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
        let step = self.done.pop()?;
        self.bring_back_redo();
        Some(step.doc)
    }

    fn bring_back_redo(&mut self) {
        if let Some((undone, below)) = self.dropped.take() {
            self.undone = undone;
            if let Some(m) = &mut self.mark {
                m.undone = below;
            }
        }
    }

    /// Changes what the last step under `key` left behind, in every step made after it. `gone` drops that step, which
    /// then changed nothing.
    pub fn amend(&mut self, key: &str, gone: bool, f: impl Fn(&mut Doc)) {
        let Some(at) = self.done.iter().rposition(|s| s.key.as_deref() == Some(key)) else { return };
        self.done[at + 1..].iter_mut().chain(&mut self.undone).for_each(|s| f(&mut s.doc));
        if !gone {
            return;
        }
        self.done.remove(at);
        if let Some(m) = self.mark.as_mut().filter(|m| at < m.done) {
            m.done -= 1;
        }
        if at == self.done.len() {
            self.open = None;
            self.bring_back_redo();
        }
    }

    /// The document to go back to, given the one shown now.
    pub fn undo(&mut self, now: Doc) -> Option<Doc> {
        if !self.can_undo() {
            return None;
        }
        let step = self.done.pop()?;
        self.dropped = None;
        self.undone.push(Step { doc: now, key: step.key, label: step.label, turn: step.turn });
        self.open = None;
        Some(step.doc)
    }

    pub fn redo(&mut self, now: Doc) -> Option<Doc> {
        if !self.can_redo() {
            return None;
        }
        let step = self.undone.pop()?;
        self.dropped = None;
        self.done.push(Step { doc: now, key: step.key, label: step.label, turn: step.turn });
        self.open = None;
        Some(step.doc)
    }

    /// Called before an undo or a redo that can go: the turn the room goes to when that step turned it. The step then
    /// holds `now` for the way back.
    pub fn swap_turn(&mut self, undo: bool, now: f32) -> Option<f32> {
        let step = if undo { self.done.last_mut() } else { self.undone.last_mut() };
        step?.turn.as_mut().map(|t| std::mem::replace(t, now))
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
