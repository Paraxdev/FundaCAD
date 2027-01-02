use super::*;

/// What the shell's window tests read, see shell/mechanism_tool_tests.rs.
impl Viewport {
    pub(crate) fn stop_ends(&self, field: &str) -> Option<[(f64, End); 2]> {
        self.stop_search(field).filter(|s| s.over() && !s.failed).map(Search::ends)
    }

    /// As while the engine is busy with the first turn of the search, until `stops_go`.
    pub(crate) fn stops_stall(&mut self) {
        let (field, start) = self.stop_values()[0];
        let (feature, doc) = (self.tool.as_ref().unwrap().feature.clone(), self.doc().unwrap().clone());
        let asked = Search { feature, field, param: None, doc, start, reply: Map::new(), failed: false };
        self.joint.stops = Stops { searches: vec![asked], running: true, ..Stops::default() };
    }

    pub(crate) fn stops_go(&mut self, cx: &mut Context<Self>) {
        self.joint.stops.running = false;
        self.stops_look(cx);
    }

    /// Writes the drive's offset as a drag does.
    pub(crate) fn drive_to(&mut self, offset: f64, cx: &mut Context<Self>) {
        self.joint_write("offset", offset, cx);
    }
}
