//! Reset settings: the whole file is copied to `settings-backups` first, then everything that is a setting goes.

#[cfg(test)]
#[path = "reset_tests.rs"]
mod tests;

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::{Store, FILE};

pub const BACKUPS: &str = "settings-backups";
pub const KEEP: usize = 10;

/// What the settings file holds that is no setting: lists of the person's documents, what they have already seen, the
/// language they can read, and everything of the plugins, since a reset turns none of them on or off.
const KEPT: [&str; 14] = [
    crate::files::recent::SETTING,
    crate::home::folders::KEY,
    crate::i18n::SETTING,
    crate::home::welcome::SEEN_KEY,
    crate::home::welcome::CLOSED_KEY,
    crate::diag::update::LAST_KEY,
    crate::plugins::DISABLED_KEY,
    crate::plugins::SEEN_KEY,
    crate::plugins::NAVIGATION_MOVED_KEY,
    crate::plugins::catalog::INDEX_KEY,
    crate::plugins::spacemouse::SETTINGS_KEY,
    crate::plugins::gamepad::SETTINGS_KEY,
    crate::plugins::printing::ACTIVE_KEY,
    crate::shell::layout::SAVED_KEY,
];

/// Resets the file in `dir` and returns where its copy is. A copy that cannot be written leaves every setting alone.
pub fn reset_in(dir: &Path) -> Result<PathBuf, String> {
    let path = dir.join(FILE);
    let old = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => b"{}".to_vec(),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let backup = back_up(&dir.join(BACKUPS), &old, &crate::diag::crash::now_stamp())?;
    let text = String::from_utf8_lossy(&old);
    let mut values: Map<String, Value> = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default();
    values.retain(|key, _| KEPT.contains(&key.as_str()));
    Store { path: Some(path), values }.save()?;
    Ok(backup)
}

/// `settings 2026-12-29 18.42.07.json`, a second one of the same moment numbered, so names sort by age.
fn back_up(dir: &Path, text: &[u8], stamp: &str) -> Result<PathBuf, String> {
    let failed = |path: &Path, e: std::io::Error| format!("{}: {e}", path.display());
    std::fs::create_dir_all(dir).map_err(|e| failed(dir, e))?;
    let name = stamp.trim_end_matches(" UTC").replace(':', ".");
    let path = (1..)
        .map(|n| if n == 1 { format!("settings {name}.json") } else { format!("settings {name} {n:02}.json") })
        .map(|n| dir.join(n))
        .find(|p| !p.exists())
        .unwrap_or_default();
    std::fs::write(&path, text).map_err(|e| failed(&path, e))?;
    prune(dir);
    Ok(path)
}

fn prune(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let ours = |n: &str| n.starts_with("settings ") && n.ends_with(".json");
    let mut names: Vec<String> =
        entries.flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| ours(n)).collect();
    names.sort_by(|a, b| a.trim_end_matches(".json").cmp(b.trim_end_matches(".json")));
    for old in names.iter().rev().skip(KEEP) {
        if let Err(e) = std::fs::remove_file(dir.join(old)) {
            log::warn!("the old settings backup {old} was not removed: {e}");
        }
    }
}
