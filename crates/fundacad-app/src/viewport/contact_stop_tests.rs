use super::*;

/// What the shell's window tests read, see shell/mechanism_tool_tests.rs.
impl Viewport {
    pub(crate) fn stop_ends(&self, field: &str) -> Option<[(f64, End); 2]> {
        self.stop_search(field).filter(|s| s.over() && !s.failed).map(Search::ends)
    }

    /// Writes the drive's offset as a drag does.
    pub(crate) fn drive_to(&mut self, offset: f64, cx: &mut Context<Self>) {
        self.joint_write("offset", offset, cx);
    }
}
