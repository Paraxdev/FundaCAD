use super::*;

/// What the shell's window tests read, see shell/mechanism_tool_tests.rs.
impl Viewport {
    pub(crate) fn stop_ends(&self, field: &str) -> Option<[(f64, End); 2]> {
        self.stop_search(field).filter(|s| s.over() && !s.failed).map(Search::ends)
    }
}
