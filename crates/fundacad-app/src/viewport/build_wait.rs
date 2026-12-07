use crate::i18n::tr;
use fundacad_client::build_phase as phase;

/// A `building` frame, -1 where the engine sent no value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuildReport {
    pub phase: i64,
    pub feature: i64,
    pub meshed: i64,
    pub mesh_total: i64,
}

impl Default for BuildReport {
    fn default() -> Self {
        Self { phase: -1, feature: -1, meshed: -1, mesh_total: -1 }
    }
}

/// What the viewport saw of the rebuilds of the document opened `opened`th.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BuildSeen {
    pub opened: u64,
    pub built: Option<u64>,
    pub failed: Option<(u64, String)>,
    /// The newest rebuild stopped with no mesh, cancelled or superseded.
    pub stopped: u64,
    pub report: Option<(u64, BuildReport)>,
    /// The steps History's Cancel left unbuilt, and the revision whose build it stopped, until a later build lands.
    pub unbuilt: Option<(u64, Vec<String>)>,
    /// The latest `importing` frame of a one-shot request, its label and percent.
    pub stage: Option<(String, i64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Waited {
    Building(BuildReport),
    Built,
    Failed(String),
    /// History's Cancel stopped it, the edit stays without its build.
    Stopped,
    // Another document took the view, its revisions say nothing of ours.
    Gone,
}

/// Waits for the rebuild of `revision`, as FundaCAD 1's import awaited `store.whenBuilt()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuildWait {
    pub opened: u64,
    pub revision: u64,
}

impl BuildWait {
    pub fn state(&self, seen: &BuildSeen) -> Waited {
        if seen.opened != self.opened {
            return Waited::Gone;
        }
        // A later revision's mesh or failure also ends it: undo or a further edit replaced the one we waited on.
        if seen.built.is_some_and(|r| r >= self.revision) {
            return Waited::Built;
        }
        if let Some((_, message)) = seen.failed.as_ref().filter(|(r, _)| *r >= self.revision) {
            return Waited::Failed(message.clone());
        }
        if seen.stopped >= self.revision {
            return Waited::Stopped;
        }
        match seen.report {
            Some((r, report)) if r >= self.revision => Waited::Building(report),
            _ => Waited::Building(BuildReport::default()),
        }
    }
}

/// The busy line's words and percent for a rebuild, ported from FundaCAD 1's buildProgress.ts.
pub fn build_progress(r: &BuildReport, steps: &[String]) -> (String, u8) {
    let total = steps.len() as i64;
    let pct = |n: i64, of: i64| if of <= 0 { 0 } else { ((n as f64 / of as f64) * 100.0).round() as u8 };
    match r.phase {
        phase::PREPARING => (tr!("history.build.preparing"), 0),
        phase::FEATURE if r.feature < 0 => (tr!("history.build.building"), 0),
        phase::FEATURE => {
            let n = (r.feature + 1).min(total);
            let name = steps.get(r.feature as usize).cloned().unwrap_or_else(|| tr!("history.build.fallback"));
            (tr!("history.build.step", name = name, n = n as f64, total = total as f64), pct(n, total))
        }
        phase::SAVING => (tr!("history.build.saving"), 0),
        phase::MESHING if r.meshed < 0 || r.mesh_total <= 0 => (tr!("history.build.meshing"), 0),
        phase::MESHING => {
            let done = r.meshed.min(r.mesh_total);
            let one = if r.mesh_total == 1 { "yes" } else { "no" };
            let label = tr!("history.build.parts", one = one, done = done as f64, total = r.mesh_total as f64);
            (label, pct(done, r.mesh_total))
        }
        phase::ASSEMBLING => (tr!("history.build.collecting"), 0),
        _ => (tr!("history.build.building"), 0),
    }
}
