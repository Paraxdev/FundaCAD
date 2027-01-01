//! What an iPhone or iPad needs set up before the app starts. The system gives each install a folder of its own, where
//! only Documents, Library and tmp can be written.

use std::path::PathBuf;

use crate::ios_folders::{folders, follow};

pub fn prepare() {
    let Some(home) = gpui_ios::files::home() else { return };
    for (key, dir) in folders(&home) {
        if key == crate::engine::SESSIONS_ENV {
            // An app that was killed left its own here.
            let _ = std::fs::remove_dir_all(&dir);
        }
        let _ = std::fs::create_dir_all(&dir);
        std::env::set_var(key, dir);
    }
    std::env::set_var("HOME", &home);
    if let Some(config) = crate::settings::config_dir() {
        let _ = follow(&config, &home);
    }
}

pub fn lasting_folder() -> Option<PathBuf> {
    Some(gpui_ios::files::home()?.join("Library/Application Support"))
}
