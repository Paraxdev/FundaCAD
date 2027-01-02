use fundacad_client::Doc;

use crate::home::versions::{carry_history, lighten};

struct Step {
    /// The document as it was before the step.
    doc: Doc,
    replacement: Option<String>,
    key: Option<String>,
    /// What the step did, when its maker knows better than a diff of the two documents.
    label: Option<String>,
    /// How far the built in room was turned on the other side of the step, for one that turned it. It is a view
    /// setting, so the documents hold nothing of it.
    turn: Option<f32>,
    /// Which step ever made it is, 0 once an undo or a redo brought it back.
    no: u64,
}

/// Undo and redo of whole documents. Steps with the same merge key in a row are one step, so repeated drags of one
/// face undo together, until something else is picked.
#[derive(Default)]
pub struct UndoStack {
    /// The proposal that opened this document, None for the original document of the session.
    pub(super) replacement: Option<String>,
    done: Vec<Step>,
    undone: Vec<Step>,
    /// The key the last step can still take more changes under.
    open: Option<String>,
    mark: Option<Mark>,
    /// The redo the last step dropped and how much of it was out of reach, until anything else happens.
    dropped: Option<(Vec<Step>, usize)>,
    /// Counts up with every step made, undo and redo leave it alone.
    made: u64,
    /// Counts up with every undo and redo.
    walked: u64,
}

/// How deep both lists were when a session began, neither undo nor redo goes past it.
struct Mark {
    done: usize,
    undone: usize,
    /// The redo from before the session, once a step in it dropped the list.
    redo: Vec<Step>,
}

fn limit() -> usize {
    crate::engine::limits::Limit::UndoSteps.current() as usize
}

impl UndoStack {
    /// The document changed from `before`. A `key` equal to the open one folds the change into the last step.
    pub fn record(&mut self, before: Doc, key: Option<String>, label: Option<String>) {
        self.push(Step { doc: before, replacement: None, key, label, turn: None, no: 0 });
    }

    /// The built in room was turned from `turn`, the document stays `doc`.
    pub fn record_turn(&mut self, doc: Doc, turn: f32, key: String, label: String) {
        self.push(Step { doc, replacement: None, key: Some(key), label: Some(label), turn: Some(turn), no: 0 });
    }

    fn push(&mut self, mut step: Step) {
        let key = step.key.clone();
        if key.is_some() && key == self.open && !self.done.is_empty() {
            return;
        }
        let own = self.mark.as_ref().map_or(0, |m| m.done);
        let over = (self.done.len() - own).saturating_sub(limit() - 1);
        self.done.drain(own..own + over);
        // Only a replacement crosses between histories. Keep both sides whole for undo and redo.
        if key.as_deref() != Some(super::REPLACED) {
            lighten(&mut step.doc);
        }
        self.made += 1;
        step.no = self.made;
        self.done.push(step);
        let mut undone = std::mem::take(&mut self.undone);
        let below = self.mark.as_mut().map_or(0, |m| std::mem::take(&mut m.undone));
        if let Some(m) = self.mark.as_mut().filter(|_| below > 0) {
            m.redo = undone.drain(..below).collect();
        }
        self.dropped = Some((undone, below));
        self.open = key;
    }

    /// Starts a session undo cannot leave.
    pub fn hold(&mut self) {
        self.mark = Some(Mark { done: self.done.len(), undone: self.undone.len(), redo: Vec::new() });
        self.dropped = None;
        self.open = None;
    }

    pub fn release(&mut self) {
        self.mark = None;
        self.done.drain(..self.done.len().saturating_sub(limit()));
        self.dropped = None;
    }

    /// Drops every step since `hold`, for a session given up.
    pub fn rewind(&mut self) {
        if let Some(m) = &mut self.mark {
            self.done.truncate(m.done);
            self.undone.truncate(m.undone);
            if !m.redo.is_empty() {
                self.undone = std::mem::take(&mut m.redo);
                m.undone = self.undone.len();
            }
        }
        self.dropped = None;
        self.open = None;
    }

    /// The key the last step still folds changes into.
    pub fn open_key(&self) -> Option<&str> {
        self.open.as_deref()
    }

    /// Lets the next change under `key` join the last step, whatever made it.
    pub fn join_last(&mut self, key: &str) {
        self.undone.truncate(self.mark.as_ref().map_or(0, |m| m.undone));
        self.dropped = None;
        self.open = Some(key.to_string());
    }

    /// Ends the merge window.
    pub fn close(&mut self) {
        self.open = None;
    }

    /// Drops the step still open under `key` and gives back the document from before it, for a gesture cancelled
    /// midway. None when no step is open under that key. It has no saved versions, see `carry_history`.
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
            if let Some(m) = self.mark.as_mut().filter(|_| below > 0) {
                self.undone.splice(0..0, std::mem::take(&mut m.redo));
                m.undone = below;
            }
        }
    }

    /// Changes what the last step under `key` left behind, in every step made after it. `gone` drops that step, which
    /// then changed nothing.
    pub fn amend(&mut self, key: &str, gone: bool, f: impl Fn(&mut Doc)) {
        let Some(at) = self.done.iter().rposition(|s| s.key.as_deref() == Some(key)) else { return };
        let outside = self.mark.iter_mut().flat_map(|m| &mut m.redo);
        self.done[at + 1..].iter_mut().chain(&mut self.undone).chain(outside).for_each(|s| f(&mut s.doc));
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
    pub fn undo(&mut self, mut now: Doc) -> Option<Doc> {
        if !self.can_undo() {
            return None;
        }
        let step = self.done.pop()?;
        self.dropped = None;
        let mut doc = step.doc;
        if step.key.as_deref() != Some(super::REPLACED) {
            carry_history(&mut doc, &now);
            lighten(&mut now);
        }
        self.undone.push(Step { doc: now, no: 0, ..step });
        self.open = None;
        self.walked += 1;
        Some(doc)
    }

    pub fn redo(&mut self, mut now: Doc) -> Option<Doc> {
        if !self.can_redo() {
            return None;
        }
        let step = self.undone.pop()?;
        self.dropped = None;
        let mut doc = step.doc;
        if step.key.as_deref() != Some(super::REPLACED) {
            carry_history(&mut doc, &now);
            lighten(&mut now);
        }
        self.done.push(Step { doc: now, no: 0, ..step });
        self.open = None;
        self.walked += 1;
        Some(doc)
    }

    pub fn swap_replacement(&mut self, undo: bool) {
        let step = if undo { self.undone.last_mut() } else { self.done.last_mut() };
        if let Some(step) = step {
            std::mem::swap(&mut self.replacement, &mut step.replacement);
        }
    }

    /// The key of the step the undo or redo right before this took.
    pub fn stepped_key(&self, undo: bool) -> Option<&str> {
        if undo { self.undone.last() } else { self.done.last() }?.key.as_deref()
    }

    /// Lets the step a redo just brought back be taken back again under its own key, see `take_open`.
    pub fn reopen_last(&mut self) {
        self.open = self.done.last().and_then(|s| s.key.clone());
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

    pub fn made(&self) -> u64 {
        self.made
    }

    pub fn walked(&self) -> u64 {
        self.walked
    }

    /// Whether the step an undo would take was made after the first `made` ones.
    pub fn newer(&self, made: u64) -> bool {
        self.can_undo() && self.done.last().is_some_and(|s| s.no > made)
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
