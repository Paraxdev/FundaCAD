//! What the announcer reads of the view, apart from what the status line joins (shell/announce.rs).

use super::Viewport;

impl Viewport {
    /// Why the last edit was not taken.
    pub fn refused(&self) -> Option<&str> {
        self.message.as_deref()
    }

    /// What was done just now, without a tool's own hint.
    pub fn told(&self) -> Option<&str> {
        self.said.as_deref().filter(|_| !self.hinted)
    }

    /// How many steps were ever made in this document.
    pub fn steps(&self) -> u64 {
        self.undo.made()
    }

    /// How many undos and redos were ever taken in this document.
    pub fn undos(&self) -> u64 {
        self.undo.walked()
    }

    /// The words of the last step when it was made after the first `made` ones, as "Fillet 2".
    pub fn step_since(&self, made: u64) -> Option<String> {
        let doc = self.doc().filter(|_| self.undo.newer(made))?;
        self.undo.label(true, doc)
    }

    /// What a pick without a prompt pill waits for.
    pub fn pick_prompt(&self) -> Option<String> {
        let plane = || self.sketch_ui.picking.then(|| self.sketch_status()).flatten();
        let hint = || self.said.clone().filter(|_| self.hinted);
        let own = self.point_pick_prompt().or_else(|| self.mechanism_prompt()).or_else(|| self.freeform_prompt());
        own.or_else(plane).or_else(hint)
    }

    /// Something follows the pointer now, what it ends at is told once it is let go.
    pub fn dragging(&self) -> bool {
        self.edits_held()
            || self.gizmo_dragging()
            || self.sketch.as_ref().is_some_and(crate::sketch::Editor::held)
            || self.freeform_pulled()
    }
}
