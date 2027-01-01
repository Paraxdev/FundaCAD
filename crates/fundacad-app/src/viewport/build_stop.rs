//! History's busy chip and its Cancel, as TimelineBar.vue's timeline-busy: what the running build is at, and the stop
//! that leaves the edit in the document and the last good build on screen.

use gpui::Context;

use super::build_wait::BuildReport;
use super::Viewport;
use crate::i18n;
use crate::timeline::build_busy::not_built;

impl Viewport {
    /// The newest revision whose build has answered, with a mesh, a failure or a stop.
    pub(super) fn build_done(&self) -> u64 {
        let seen = &self.build_seen;
        seen.built.unwrap_or(0).max(seen.failed.as_ref().map_or(0, |(r, _)| *r)).max(seen.stopped)
    }

    /// A rebuild is under way: an edit not yet on screen, or Compute All.
    pub fn building(&self) -> bool {
        self.engine_behind() || self.computing.is_some()
    }

    #[cfg(test)]
    pub fn set_building(&mut self, on: bool) {
        self.computing = on.then_some(u64::MAX);
    }

    #[cfg(test)]
    pub fn forget_stop(&mut self) {
        self.stop_asked = None;
    }

    /// The running build's latest frame, None before it has sent one.
    pub fn build_report(&self) -> Option<BuildReport> {
        let done = self.build_done();
        let (r, report) = self.build_seen.report?;
        (r > done || self.computing.is_some_and(|c| r >= c)).then_some(report)
    }

    /// Cancel was asked and the engine has yet to answer.
    pub fn build_stopping(&self) -> bool {
        self.stop_asked.is_some()
    }

    /// The steps the last stopped build left unbuilt.
    pub fn unbuilt_steps(&self) -> &[String] {
        self.build_seen.unbuilt.as_ref().map_or(&[], |(_, ids)| ids.as_slice())
    }

    /// History's Cancel. The edit stays in the document and in undo as FC1 kept it, the view keeps the last build.
    pub fn stop_build(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session.as_ref().filter(|_| self.building() && self.stop_asked.is_none()) else { return };
        s.client.cancel_build();
        self.stop_asked = Some(s.sent);
        cx.notify();
    }

    /// A mesh or a failure of `revision` came in. A mesh of the revision Compute All rebuilds may still be the edit's
    /// own build, only `all` ends Compute All there.
    pub(super) fn build_settled(&mut self, revision: u64, all: bool) {
        if self.computing.is_some_and(|c| revision > c || (revision == c && all)) {
            self.computing = None;
        }
        if self.stop_asked.is_some_and(|r| revision >= r) {
            self.stop_asked = None;
        }
        if self.build_seen.unbuilt.as_ref().is_some_and(|(r, _)| revision >= *r) {
            self.build_seen.unbuilt = None;
        }
    }

    /// The engine stopped the build of `revision`, for History's Cancel or for an import that was cancelled.
    pub(super) fn build_stopped(&mut self, revision: u64, cx: &mut Context<Self>) {
        if self.computing.is_some_and(|c| revision >= c) {
            self.computing = None;
        }
        // An older build that ended stopped while the newest still runs leaves Cancel waiting on the newest.
        if self.stop_asked.take_if(|asked| revision >= *asked).is_none() {
            return;
        }
        let report = self.build_seen.report.filter(|(r, _)| *r >= revision).map(|(_, report)| report);
        let ids = self.doc().map(|d| crate::timeline::ids(&fundacad_client::built(d))).unwrap_or_default();
        self.build_seen.unbuilt = Some((revision, not_built(report.as_ref(), &ids)));
        self.say(i18n::t("history.build.cancelled"), cx);
    }
}
