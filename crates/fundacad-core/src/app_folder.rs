//! FundaCAD 2's own folder and the session file in it. The app and fundacad-mcp both ask here, since a server that looks
//! in another place never finds the open window and says nothing about it.

use std::ffi::OsString;
use std::path::PathBuf;

#[cfg(test)]
#[path = "app_folder_tests.rs"]
mod tests;

pub const APP_DIR: &str = "FundaCAD 2";
/// Names the folder itself, for tests and runs that keep to themselves.
pub const DIR_ENV: &str = "FUNDA_CONFIG_DIR";
pub const SESSION_FILE: &str = "session.json";
pub const SESSION_FILE_ENV: &str = "FUNDACAD_SESSION_FILE";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Windows,
    MacOs,
    Linux,
}

impl Os {
    pub const HERE: Os = if cfg!(windows) {
        Os::Windows
    } else if cfg!(target_vendor = "apple") {
        Os::MacOs
    } else {
        Os::Linux
    };
}

/// The process's own environment, what `env` below is outside tests.
pub fn process_env(name: &str) -> Option<OsString> {
    std::env::var_os(name)
}

fn var(env: &dyn Fn(&str) -> Option<OsString>, name: &str) -> Option<PathBuf> {
    env(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// The folder the system keeps every app's settings under.
pub fn config_dir(os: Os, env: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    match os {
        Os::Windows => var(env, "APPDATA").or_else(|| Some(var(env, "USERPROFILE")?.join("AppData").join("Roaming"))),
        Os::MacOs => Some(var(env, "HOME")?.join("Library").join("Application Support")),
        // The XDG spec says to ignore a relative path.
        Os::Linux => {
            var(env, "XDG_CONFIG_HOME").filter(|p| p.has_root()).or_else(|| Some(var(env, "HOME")?.join(".config")))
        }
    }
}

/// Settings, plugins, recovery and the session file live here.
pub fn folder(os: Os, env: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    var(env, DIR_ENV).or_else(|| Some(config_dir(os, env)?.join(APP_DIR)))
}

pub fn session_file(env: &dyn Fn(&str) -> Option<OsString>, folder: Option<PathBuf>) -> Option<PathBuf> {
    var(env, SESSION_FILE_ENV).or_else(|| Some(folder?.join(SESSION_FILE)))
}
