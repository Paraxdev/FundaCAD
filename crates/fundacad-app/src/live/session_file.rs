//! `session.json`, where fundacad-mcp (crates/fundacad-mcp/src/app_session.rs) finds the window's live engine. The
//! keys must match what it reads.

use std::path::{Path, PathBuf};

use fundacad_core::app_folder;
use serde_json::{json, Value};

/// None when the system names no folder, and in tests that name none.
pub fn path() -> Option<PathBuf> {
    app_folder::session_file(&app_folder::process_env, crate::settings::config_dir())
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
    let _ = std::fs::remove_file(&tmp);
    let mut open = std::fs::OpenOptions::new();
    open.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    let mut file = open.open(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::io::Write::write_all(&mut file, text.as_bytes()).map_err(|e| format!("{}: {e}", tmp.display()))?;
    drop(file);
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
