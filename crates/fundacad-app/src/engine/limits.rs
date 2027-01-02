//! What Preferences, Experimental raises or lowers beside the path tracer's own limits: an object in settings.json that
//! holds only the values that are not the default. The engine takes its share as environment variables.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use fundacad_client::{Client, WorkerCommand};
use serde_json::{json, Map, Value};

use crate::i18n::{t, tr};
use crate::settings::{self, Store};

#[cfg(test)]
#[path = "limits_tests.rs"]
mod tests;

const KEY: &str = "limits";
/// Set by a change until a start with it went well, so only a change that was never proven is taken back.
const UNPROVEN: &str = "limitsUnproven";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    Triangles,
    Faces,
    FileSize,
    RebuildTime,
    UndoSteps,
    /// 0 leaves the size to the engine, which goes by the free space.
    CacheSize,
}

impl Limit {
    pub const ALL: [Limit; 6] =
        [Limit::Triangles, Limit::Faces, Limit::FileSize, Limit::RebuildTime, Limit::UndoSteps, Limit::CacheSize];

    /// Its name in settings.json, also the i18n key's.
    pub fn id(self) -> &'static str {
        match self {
            Limit::Triangles => "importTriangles",
            Limit::Faces => "importFaces",
            Limit::FileSize => "importMegabytes",
            Limit::RebuildTime => "rebuildSeconds",
            Limit::UndoSteps => "undoSteps",
            Limit::CacheSize => "cacheGigabytes",
        }
    }

    pub fn title(self) -> String {
        t(&format!("prefs.limits.{}.title", self.id()))
    }

    pub fn default(self) -> u64 {
        match self {
            Limit::Triangles => 150_000,
            Limit::Faces => 60_000,
            Limit::FileSize => 256,
            Limit::RebuildTime => 60,
            Limit::UndoSteps => 200,
            Limit::CacheSize => 0,
        }
    }

    pub fn range(self) -> (u64, u64) {
        match self {
            Limit::Triangles => (1_000, 5_000_000),
            Limit::Faces => (1_000, 1_000_000),
            Limit::FileSize => (1, 4_096),
            Limit::RebuildTime => (10, 3_600),
            Limit::UndoSteps => (10, 2_000),
            Limit::CacheSize => (1, 500),
        }
    }

    fn allows(self, v: u64) -> bool {
        let (lo, hi) = self.range();
        (lo..=hi).contains(&v) || v == self.default()
    }

    /// None for one the app itself keeps.
    fn env(self) -> Option<&'static str> {
        match self {
            Limit::Triangles => Some("FUNDACAD_IMPORT_TRIANGLES"),
            Limit::Faces => Some("FUNDACAD_IMPORT_FACES"),
            Limit::FileSize => Some("FUNDACAD_IMPORT_MB"),
            Limit::RebuildTime => Some("FUNDACAD_STALL_TIMEOUT"),
            Limit::CacheSize => Some("FUNDACAD_CACHE_MAX_GB"),
            Limit::UndoSteps => None,
        }
    }

    pub fn text(self, v: u64) -> String {
        match (self, v) {
            (Limit::CacheSize, 0) => t("prefs.experimental.auto"),
            _ => v.to_string(),
        }
    }

    /// What was typed, or what is wrong with it.
    pub fn parse(self, typed: &str) -> Result<u64, String> {
        let typed = typed.trim();
        let auto = self == Limit::CacheSize;
        if auto && (typed.is_empty() || typed.to_lowercase() == t("prefs.experimental.auto").to_lowercase()) {
            return Ok(0);
        }
        whole(typed).filter(|v| self.allows(*v)).ok_or_else(|| {
            let (min, max) = self.range();
            let (min, max) = (min.to_string(), max.to_string());
            if auto {
                let auto = t("prefs.experimental.auto");
                tr!("prefs.limits.invalidAuto", min = min.as_str(), max = max.as_str(), auto = auto)
            } else {
                tr!("prefs.limits.invalid", min = min.as_str(), max = max.as_str())
            }
        })
    }

    pub fn current(self) -> u64 {
        self.of(&settings::read(KEY).unwrap_or_default())
    }

    fn of(self, stored: &Map<String, Value>) -> u64 {
        stored.get(self.id()).and_then(Value::as_u64).filter(|v| self.allows(*v)).unwrap_or(self.default())
    }

    fn passed(self) -> Option<(&'static str, Option<String>)> {
        let v = self.current();
        // The worker shares the app's environment, so omitting a reset would leave its previous value there.
        Some((self.env()?, (cfg!(feature = "one-process") || v != self.default()).then(|| v.to_string())))
    }
}

/// A whole number, its thousands apart by a space, a comma, a point or an apostrophe or not at all.
fn whole(typed: &str) -> Option<u64> {
    let mut groups = typed.split([' ', '\u{a0}', '\u{202f}', ',', '.', '\'', '\u{2019}']);
    let first = groups.next().filter(|g| !g.is_empty() && g.bytes().all(|b| b.is_ascii_digit()))?;
    let mut digits = first.to_string();
    for g in groups {
        if first.len() > 3 || g.len() != 3 || !g.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        digits.push_str(g);
    }
    digits.parse().ok()
}

pub fn changed() -> Vec<Limit> {
    Limit::ALL.into_iter().filter(|l| l.current() != l.default()).collect()
}

pub fn names(limits: &[Limit]) -> String {
    limits.iter().map(|l| l.title()).collect::<Vec<_>>().join(", ")
}

/// True when that changed it.
pub fn set(limit: Limit, v: u64) -> bool {
    if limit.current() == v {
        return false;
    }
    let mut stored: Map<String, Value> = settings::read(KEY).unwrap_or_default();
    if v == limit.default() {
        stored.remove(limit.id());
    } else {
        stored.insert(limit.id().into(), json!(v));
    }
    if stored.is_empty() {
        settings::remove(&[KEY, UNPROVEN]);
    } else {
        settings::write(KEY, &stored);
        settings::write(UNPROVEN, &true);
    }
    pass_on();
    true
}

pub fn reset() {
    settings::remove(&[KEY, UNPROVEN]);
    pass_on();
}

/// A start with these limits went well.
pub fn proven() {
    if settings::is_set(UNPROVEN) {
        settings::remove(&[UNPROVEN]);
    }
}

/// Takes the limits in `dir` back when they were never proven, before the settings are first read, and says which.
pub fn take_back(dir: &Path) -> Vec<Limit> {
    let mut store = Store::load(Some(dir));
    if store.get::<bool>(UNPROVEN) != Some(true) {
        return Vec::new();
    }
    let stored: Map<String, Value> = store.get(KEY).unwrap_or_default();
    let raised = Limit::ALL.into_iter().filter(|l| l.of(&stored) != l.default()).collect();
    match store.remove(&[KEY, UNPROVEN]) {
        Ok(()) => raised,
        Err(e) => {
            log::warn!("the limits were not reset: {e}");
            Vec::new()
        }
    }
}

static OPEN: Mutex<Vec<Weak<Client>>> = Mutex::new(Vec::new());

/// The engine of an open document, which takes a changed limit too.
pub fn follow(client: &Arc<Client>) {
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    open.retain(|c| c.strong_count() > 0);
    open.push(Arc::downgrade(client));
}

/// Hands the limits as they are now to every engine that runs.
pub fn pass_on() {
    let env: Vec<_> = Limit::ALL.into_iter().filter_map(Limit::passed).collect();
    let open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    for client in open.iter().filter_map(Weak::upgrade) {
        client.set_env(env.clone());
    }
}

pub fn worker(command: WorkerCommand) -> WorkerCommand {
    let env = Limit::ALL.into_iter().filter_map(Limit::passed).filter_map(|(name, v)| Some((name, v?)));
    env.fold(command, |command, (name, v)| command.env(name, v))
}
