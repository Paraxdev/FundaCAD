//! Where the iOS app keeps what it writes, and how its stored paths survive an update, which moves the app's folder.

#[cfg(test)]
#[path = "ios_folders_tests.rs"]
mod tests;

use std::io::Result;
use std::path::{Path, PathBuf};

const HOME_FILE: &str = "home.txt";

/// Each environment variable and its folder. The logs are in Documents, which the Files app shows.
pub fn folders(home: &Path) -> [(&'static str, PathBuf); 4] {
    let lasting = home.join("Library/Application Support");
    [
        ("XDG_DATA_HOME", lasting.clone()),
        ("XDG_CACHE_HOME", home.join("Library/Caches")),
        (crate::engine::SESSIONS_ENV, lasting.join("sessions")),
        (crate::diag::logfile::DIR_ENV, home.join("Documents/Logs")),
    ]
}

/// Puts `home` in place of the app's folder of the last start in every settings file of `config`.
pub fn follow(config: &Path, home: &Path) -> Result<()> {
    let note = config.join(HOME_FILE);
    let now = home.to_string_lossy();
    let last = std::fs::read_to_string(&note).unwrap_or_default();
    if last == now {
        return Ok(());
    }
    if !last.is_empty() {
        for file in std::fs::read_dir(config)?.flatten().map(|e| e.path()) {
            if file.extension().is_some_and(|e| e == "json") {
                let text = std::fs::read_to_string(&file)?;
                if text.contains(&last) {
                    crate::files::dialog::write_whole(&file, text.replace(&last, &now))?;
                }
            }
        }
    }
    std::fs::create_dir_all(config)?;
    std::fs::write(note, now.as_bytes())
}
