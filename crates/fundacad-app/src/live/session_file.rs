//! `session.json`, where fundacad-mcp (crates/fundacad-mcp/src/app_session.rs) finds the window's live engine. The
//! folder, the name and the keys must match what it reads.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

/// fundacad-mcp's `APP_IDENTIFIER`, the folder it looks in under the app data directory.
pub const APP_IDENTIFIER: &str = "dev.fundacad.app";
pub const FILE: &str = "session.json";
/// fundacad-mcp's `SESSION_FILE_ENV`, honoured here too so a test run never writes the real one.
pub const PATH_ENV: &str = "FUNDACAD_SESSION_FILE";

/// The roaming app data folder on Windows, as fundacad-mcp resolves it.
pub fn path() -> PathBuf {
    path_from(std::env::var_os(PATH_ENV).filter(|v| !v.is_empty()).map(PathBuf::from), data_dir())
}

pub(crate) fn path_from(env: Option<PathBuf>, data: PathBuf) -> PathBuf {
    env.unwrap_or_else(|| data.join(APP_IDENTIFIER).join(FILE))
}

fn data_dir() -> PathBuf {
    let home = || {
        std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map_or_else(|| PathBuf::from("."), PathBuf::from)
    };
    if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| home().join("AppData").join("Roaming"))
    } else if cfg!(target_os = "macos") {
        home().join("Library").join("Application Support")
    } else {
        std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| home().join(".local").join("share"))
    }
}

pub fn contents(port: u16, token: &str, pid: u32) -> Value {
    json!({"port": port, "token": token, "pid": pid})
}

/// Through a temp file, so a reader never sees half of it. User only on Unix: the token reaches the open document.
pub fn write(path: &Path, port: u16, token: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let tmp = path.with_extension("json.tmp");
    let text = contents(port, token, std::process::id()).to_string();
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Only a file still naming `token`: another window may have written its own over ours since.
pub fn remove(path: &Path, token: &str) -> bool {
    let ours = std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .is_some_and(|v| v.get("token").and_then(Value::as_str) == Some(token));
    ours && std::fs::remove_file(path).is_ok()
}

/// 32 random bytes as hex.
pub fn mint_token() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

pub fn socket_url(port: u16, token: &str) -> String {
    format!("ws://127.0.0.1:{port}/?token={token}")
}
