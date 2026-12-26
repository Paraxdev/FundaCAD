//! A software tracer's passed self check, remembered so later starts skip it until the adapter, its driver, the
//! kernels or this build change.

use fundacad_tracer::Tracer;
use std::path::Path;

const FILE: &str = "tracer-check.json";
/// Passes kept, so switching between a few builds or drivers does not check again each time.
const KEEP: usize = 8;

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Stored {
    passed: Vec<String>,
}

pub fn key(t: &Tracer) -> String {
    key_of(&t.check_key(), env!("FUNDACAD_VERSION"), &build_stamp())
}

/// Dev builds share a version, so the executable's size and time tell one build from the next.
fn build_stamp() -> String {
    let meta = std::env::current_exe().and_then(std::fs::metadata);
    let Ok(m) = meta else { return String::new() };
    let at = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    format!("{} {at}", m.len())
}

pub(super) fn key_of(tracer: &str, version: &str, stamp: &str) -> String {
    format!("{tracer} {version} {stamp}")
}

pub fn passed(key: &str) -> bool {
    crate::settings::user_dir().is_some_and(|d| passed_in(&d, key))
}

pub fn remember(key: &str) {
    let Some(dir) = crate::settings::user_dir() else { return };
    if let Err(e) = remember_in(&dir, key) {
        log::warn!("tracer: the passed self check was not saved, {e}");
    }
}

pub(super) fn passed_in(dir: &Path, key: &str) -> bool {
    read(dir).passed.iter().any(|k| k == key)
}

pub(super) fn remember_in(dir: &Path, key: &str) -> std::io::Result<()> {
    let mut s = read(dir);
    s.passed.retain(|k| k != key);
    s.passed.push(key.to_string());
    let extra = s.passed.len().saturating_sub(KEEP);
    s.passed.drain(..extra);
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{FILE}.tmp"));
    std::fs::write(&tmp, serde_json::to_vec_pretty(&s).map_err(std::io::Error::other)?)?;
    std::fs::rename(tmp, dir.join(FILE))
}

fn read(dir: &Path) -> Stored {
    std::fs::read(dir.join(FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
