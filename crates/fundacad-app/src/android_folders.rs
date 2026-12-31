//! Android gives an app no home folder and no temp folder it can write to, so the app's own folders stand in for them.

#[cfg(test)]
#[path = "android_folders_tests.rs"]
mod tests;

use std::path::{Path, PathBuf};

/// Each environment variable and its folder. `files` is the app's lasting folder.
pub fn folders(files: &Path) -> [(&'static str, PathBuf); 7] {
    let cache = files.parent().unwrap_or(files).join("cache");
    [
        ("HOME", files.to_path_buf()),
        ("XDG_CONFIG_HOME", files.join("config")),
        ("XDG_DATA_HOME", files.join("data")),
        ("XDG_CACHE_HOME", cache.clone()),
        // The system empties this one while the app runs, so nothing that is needed later goes here.
        ("TMPDIR", cache),
        (crate::engine::SESSIONS_ENV, files.join("sessions")),
        (crate::diag::logfile::DIR_ENV, files.join("logs")),
    ]
}
