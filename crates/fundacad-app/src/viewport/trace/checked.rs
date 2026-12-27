//! What the self checks found, remembered until the adapter, its driver, the kernels or this build change: the
//! software tracers that passed, which later starts then skip, and the cards that only pass with the own BVH.

use fundacad_tracer::Tracer;
use std::path::Path;

const FILE: &str = "tracer-check.json";
/// Passes kept, so switching between a few builds or drivers does not check again each time.
const KEEP: usize = 8;

#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Stored {
    passed: Vec<String>,
    own_bvh: Vec<String>,
}

pub(super) type List = fn(&mut Stored) -> &mut Vec<String>;
pub(super) const PASSED: List = |s| &mut s.passed;
pub(super) const OWN_BVH: List = |s| &mut s.own_bvh;

pub fn key(t: &Tracer) -> String {
    full_key(&t.check_key())
}

pub(super) fn full_key(tracer: &str) -> String {
    key_of(tracer, env!("FUNDACAD_VERSION"), &build_stamp())
}

/// Dev builds share a version, so the executable's size and time tell one build from the next.
fn build_stamp() -> String {
    // Android runs every build inside the same system executable.
    #[cfg(target_os = "android")]
    let executable = std::env::var_os("FUNDACAD_APK").map(std::path::PathBuf::from);
    #[cfg(not(target_os = "android"))]
    let executable = std::env::current_exe().ok();
    let Some(m) = executable.and_then(|path| std::fs::metadata(path).ok()) else { return String::new() };
    let at = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    format!("{} {at}", m.len())
}

pub(super) fn key_of(tracer: &str, version: &str, stamp: &str) -> String {
    format!("{tracer} {version} {stamp}")
}

pub fn passed(key: &str) -> bool {
    crate::settings::user_dir().is_some_and(|d| passed_in(&d, key, PASSED))
}

pub fn remember(key: &str) {
    let Some(dir) = crate::settings::user_dir() else { return };
    if let Err(e) = remember_in(&dir, key, PASSED) {
        log::warn!("tracer: the passed self check was not saved, {e}");
    }
}

pub(super) fn passed_in(dir: &Path, key: &str, list: List) -> bool {
    list(&mut read(dir)).iter().any(|k| k == key)
}

pub(super) fn remember_in(dir: &Path, key: &str, list: List) -> std::io::Result<()> {
    let mut s = read(dir);
    let keys = list(&mut s);
    keys.retain(|k| k != key);
    keys.push(key.to_string());
    let extra = keys.len().saturating_sub(KEEP);
    keys.drain(..extra);
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{FILE}.tmp"));
    std::fs::write(&tmp, serde_json::to_vec_pretty(&s).map_err(std::io::Error::other)?)?;
    std::fs::rename(tmp, dir.join(FILE))
}

fn read(dir: &Path) -> Stored {
    std::fs::read(dir.join(FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
