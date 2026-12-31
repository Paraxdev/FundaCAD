//! Is FundaCAD open? The app's session file is only a hint, stale after
//! any kill, so the answer is a dial to its port with its token.

use std::path::{Path, PathBuf};
use std::time::Duration;

use fundacad_core::app_folder;
use serde_json::Value;

/// A "the file is stale" timeout, not a slow network one: loopback and already listening.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(4);

#[derive(Debug, Clone)]
pub struct AppSession {
    pub port: u16,
    pub token: String,
    pub pid: Option<i64>,
    /// The `build` of its engine's `ping` reply (docs/PROTOCOL.md), None before the probe.
    pub build: Option<Value>,
    /// Where its engine may write an export, None from an app that keeps its engine's rights whole.
    pub export_dir: Option<PathBuf>,
}

/// FundaCAD 2's own folder, by the definition the app uses.
pub fn app_data_dir() -> PathBuf {
    app_folder::folder(app_folder::Os::HERE, &app_folder::process_env)
        .unwrap_or_else(|| PathBuf::from(".").join(app_folder::APP_DIR))
}

/// FundaCAD 1's data folders, its development build's too. Named only to keep an assistant's files out of them.
pub fn v1_data_dirs(home: Option<&Path>) -> Vec<PathBuf> {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = if cfg!(windows) {
        env("APPDATA").or_else(|| home.map(|h| h.join("AppData").join("Roaming")))
    } else if cfg!(target_os = "macos") {
        home.map(|h| h.join("Library").join("Application Support"))
    } else {
        env("XDG_DATA_HOME").or_else(|| home.map(|h| h.join(".local").join("share")))
    };
    base.map_or_else(Vec::new, |b| vec![b.join("dev.fundacad.app"), b.join("dev.fundacad.app.dev")])
}

/// Its own function so a log line can name it: when nothing is found, APPDATA usually differed
/// between the app and whatever launched this server.
pub fn session_file_path(path: Option<&Path>) -> PathBuf {
    path.map(Path::to_path_buf)
        .or_else(|| app_folder::session_file(&app_folder::process_env, Some(app_data_dir())))
        .unwrap_or_default()
}

/// Every failure is None and ordinary: no file, someone else's, or a half written one that lost the rename race.
pub fn read_session_file(path: Option<&Path>) -> Option<AppSession> {
    let path = session_file_path(path);
    let text = std::fs::read_to_string(path).ok()?;
    let data: Value = serde_json::from_str(&text).ok()?;
    let port = data.get("port").and_then(Value::as_u64)?;
    if port == 0 || port > 65535 {
        return None;
    }
    let token = data.get("token").and_then(Value::as_str)?;
    if token.is_empty() {
        return None;
    }
    Some(AppSession {
        port: port as u16,
        token: token.to_string(),
        pid: data.get("pid").and_then(Value::as_i64),
        build: None,
        export_dir: data.get("exportDir").and_then(Value::as_str).filter(|d| !d.is_empty()).map(PathBuf::from),
    })
}

/// Whether the process that wrote `pid` into the session file still runs. An app this process cannot see, as from
/// inside a sandbox, counts as closed.
#[cfg(windows)]
pub fn runs(pid: i64) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
    let Ok(pid) = u32::try_from(pid) else { return false };
    // SAFETY: plain handle calls, the handle is closed before returning.
    unsafe {
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if h.is_null() {
            return false;
        }
        let running = WaitForSingleObject(h, 0) == WAIT_TIMEOUT;
        CloseHandle(h);
        running
    }
}

#[cfg(unix)]
pub fn runs(pid: i64) -> bool {
    // SAFETY: signal 0 only asks whether the process exists.
    libc::pid_t::try_from(pid).is_ok_and(|p| p > 0 && unsafe { libc::kill(p, 0) } == 0)
}

/// `ping` rather than a bare connect: a connect only proves SOMETHING accepted it, one round trip
/// proves it speaks this protocol. The reply, when it is one.
pub async fn probe(info: &AppSession, timeout: Duration) -> Option<Value> {
    let call = async {
        let mut ws = crate::link::Socket::connect(info.port, &info.token).await.ok()?;
        let reply = ws.request("probe", &serde_json::json!({"op": "ping"})).await.ok()?;
        let _ = ws.close().await;
        let result = reply.get("result")?;
        (result.get("pong") == Some(&Value::Bool(true))).then(|| result.clone())
    };
    tokio::time::timeout(timeout, call).await.ok().flatten()
}

/// The file alone is never enough to act on and the probe alone has nowhere to dial.
pub async fn find_running_app(path: Option<&Path>, timeout: Duration) -> Option<AppSession> {
    let mut info = read_session_file(path)?;
    let pong = probe(&info, timeout).await?;
    info.build = pong.get("build").cloned();
    Some(info)
}
