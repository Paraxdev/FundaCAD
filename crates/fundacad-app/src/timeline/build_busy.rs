//! The busy chip History shows while a long rebuild runs, ported from TimelineBar.vue's busy line and Cancel.

use std::time::{Duration, Instant};

use fundacad_client::build_phase as phase;

use crate::i18n::tr;
use crate::viewport::build_wait::BuildReport;

/// A fast rebuild must not flash the chip, a slow one must offer Cancel early, as FC1's CANCEL_DELAY_MS.
pub const DELAY: Duration = Duration::from_millis(700);

/// When the running build began. Timed from the start of a busy run, not each progress frame, as a build reports
/// all through and re-arming on each one would never let the delay pass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BuildClock {
    /// The start, and which opened document the build is of, so opening another restarts the clock.
    since: Option<(Instant, u64)>,
}

impl BuildClock {
    /// `building` names the opened document a build runs for, None while idle. True when a build has just begun.
    pub fn observe(&mut self, building: Option<u64>, now: Instant) -> bool {
        match (building, self.since) {
            (None, _) => {
                self.since = None;
                false
            }
            (Some(doc), Some((_, of))) if doc == of => false,
            (Some(doc), _) => {
                self.since = Some((now, doc));
                true
            }
        }
    }

    /// How long the build has run, None while it is idle or younger than the delay.
    pub fn shown(&self, now: Instant) -> Option<Duration> {
        self.since.map(|(s, _)| now.saturating_duration_since(s)).filter(|e| *e >= DELAY)
    }
}

/// "12 s", "2 min 05 s".
pub fn elapsed_text(d: Duration) -> String {
    let all = d.as_secs();
    let (m, s) = (all / 60, all % 60);
    if m == 0 {
        tr!("history.build.elapsed", s = s)
    } else {
        tr!("history.build.elapsedLong", m = m, s = format!("{s:02}"))
    }
}

/// The steps of `ids` a build stopped at `report` did not reach. The engine names the step it is starting, so that
/// one and every later one did not build; a build stopped before its first step built none, one stopped past them
/// all only had the view left to fill.
pub fn not_built(report: Option<&BuildReport>, ids: &[String]) -> Vec<String> {
    let from = match report {
        Some(r) if r.phase == phase::FEATURE && r.feature >= 0 => r.feature as usize,
        Some(r) if r.phase > phase::FEATURE => return Vec::new(),
        _ => 0,
    };
    ids.iter().skip(from).cloned().collect()
}

#[cfg(test)]
#[path = "build_busy_tests.rs"]
mod tests;
