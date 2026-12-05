//! The disk cache of rendered previews. It holds nothing a document needs, so the folder can be deleted at any time.

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use super::key::{file_name, version_of};

/// Tests and harness runs point this at a temp folder, so they never touch the real cache.
pub const DIR_ENV: &str = "FUNDACAD_PREVIEW_DIR";
pub const CAP: u64 = 8 << 20;
pub const FLOOR: u64 = 6 << 20;
// A writer that crashed between write and rename leaves its temp file; one this old is not in flight.
const STALE_TMP: Duration = Duration::from_secs(60 * 60);

pub fn dir() -> Option<PathBuf> {
    match crate::settings::portable_root() {
        Some(root) if std::env::var_os(DIR_ENV).is_none_or(|v| v.is_empty()) => Some(root.join("previews")),
        _ => dir_from(std::env::var_os(DIR_ENV), dirs::data_local_dir()),
    }
}

fn dir_from(over: Option<OsString>, local: Option<PathBuf>) -> Option<PathBuf> {
    match over.filter(|v| !v.is_empty()) {
        Some(d) => Some(PathBuf::from(d)),
        None => local.map(|d| d.join(crate::diag::logfile::APP_DIR).join("previews")),
    }
}

pub fn read(dir: &Path, key: &str) -> Option<Vec<u8>> {
    fs::read(dir.join(file_name(key))).ok()
}

// Written beside the target and renamed over it, so a reader never sees half a file.
pub fn write(dir: &Path, key: &str, bytes: &[u8]) -> io::Result<()> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    fs::create_dir_all(dir)?;
    let name = file_name(key);
    let tmp = dir.join(format!("{name}.{}-{}.tmp", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, dir.join(name)).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

/// Marks a preview as just used, so pruning keeps it over older ones.
pub fn touch(dir: &Path, key: &str) -> io::Result<()> {
    fs::OpenOptions::new().write(true).open(dir.join(file_name(key)))?.set_modified(SystemTime::now())
}

struct Entry {
    path: PathBuf,
    size: u64,
    modified: SystemTime,
    rank: u8,
}

/// Once the previews pass `cap` bytes, drops every other render version and stale temp file,
/// then the least recently used until at most `floor` bytes are left. Returns the files removed.
pub fn prune(dir: &Path, cap: u64, floor: u64, version: u32) -> io::Result<usize> {
    let now = SystemTime::now();
    let mut entries = Vec::new();
    for item in fs::read_dir(dir)? {
        let item = item?;
        let meta = item.metadata()?;
        if !meta.is_file() {
            continue;
        }
        let name = item.file_name().to_string_lossy().into_owned();
        let modified = meta.modified()?;
        let rank = if name.ends_with(".tmp") {
            let age = now.duration_since(modified).unwrap_or_default();
            if age < STALE_TMP {
                continue;
            }
            0
        } else {
            match version_of(&name) {
                Some(v) if v == version => 1,
                Some(_) => 0,
                None => continue,
            }
        };
        entries.push(Entry { path: item.path(), size: meta.len(), modified, rank });
    }
    let mut total: u64 = entries.iter().map(|e| e.size).sum();
    if total <= cap {
        return Ok(0);
    }
    entries.sort_by_key(|e| (e.rank, e.modified));
    let mut removed = 0;
    for e in entries {
        if e.rank == 1 && total <= floor {
            break;
        }
        match fs::remove_file(&e.path) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => return Err(err),
            _ => {}
        }
        total -= e.size;
        removed += 1;
    }
    Ok(removed)
}
