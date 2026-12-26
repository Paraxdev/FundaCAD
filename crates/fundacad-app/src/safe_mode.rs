//! FundaCAD 1's safe_mode.rs: after `THRESHOLD` starts in a row that never mount the interface, the app comes up with
//! defaults, no plugins and no work recovery, and a banner says why. Each start leaves a locked marker that goes once the
//! main window has drawn, so a marker whose lock is free is an unfinished start.

#[cfg(test)]
#[path = "safe_mode_tests.rs"]
mod tests;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

use crate::i18n::{t, tr};

pub const MARKER: &str = "launch-pending";
const HELD: &str = "launch-held";
pub const THRESHOLD: u32 = 2;
pub const FLAG: &str = "--safe-mode";
pub const ENV: &str = "FUNDACAD_SAFE_MODE";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    FailedStarts(u32),
    Flag,
    Env,
}

impl Reason {
    /// English, for the log and the problem report.
    pub fn describe(self) -> String {
        match self {
            Reason::FailedStarts(n) => format!("the last {n} starts did not finish"),
            Reason::Flag => format!("it was started with {FLAG}"),
            Reason::Env => format!("{ENV} is set"),
        }
    }

    /// The banner's reason, in the language.
    pub fn why(self) -> String {
        match self {
            Reason::FailedStarts(n) => tr!("safeMode.why.failedStarts", n = n as i64),
            Reason::Flag => t("safeMode.why.flag"),
            Reason::Env => t("safeMode.why.env"),
        }
    }

    /// What a restart cannot undo for the person.
    pub fn leave_note(self) -> Option<String> {
        match self {
            Reason::FailedStarts(_) => None,
            Reason::Flag => Some(t("safeMode.leave.flag")),
            Reason::Env => Some(t("safeMode.leave.env")),
        }
    }
}

pub fn env_on(value: Option<&str>) -> bool {
    matches!(value.map(|v| v.trim().to_ascii_lowercase()).as_deref(), Some("1" | "true" | "yes" | "on"))
}

/// An explicit request is preferred over the count, so the banner names what the person can actually undo.
pub fn decide(prev_misses: u32, flag: bool, env: Option<&str>) -> Option<Reason> {
    if flag {
        Some(Reason::Flag)
    } else if env_on(env) {
        Some(Reason::Env)
    } else if prev_misses >= THRESHOLD {
        Some(Reason::FailedStarts(prev_misses))
    } else {
        None
    }
}

pub fn has_flag<I: IntoIterator<Item = OsString>>(args: I) -> bool {
    args.into_iter().skip(1).any(|a| a == FLAG)
}

/// The arguments a normal restart is given, and the ones the app reads a file from: these, without the switch.
pub fn restart_args(args: Vec<OsString>) -> Vec<OsString> {
    args.into_iter().filter(|a| a != FLAG).collect()
}

/// The markers of starts that never mounted: their process is gone, so their lock is free. A start still running holds
/// its own, which keeps launches opened together from counting each other as failures.
fn abandoned(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    entries
        .flatten()
        .filter(|e| e.file_name().to_str().is_some_and(|n| n.starts_with(MARKER) && n.len() > MARKER.len()))
        .map(|e| e.path())
        .filter(|p| std::fs::OpenOptions::new().write(true).open(p).is_ok_and(|f| f.try_lock().is_ok()))
        .collect()
}

/// How many starts in a row did not finish.
pub fn misses(dir: &Path) -> u32 {
    abandoned(dir).len().try_into().unwrap_or(u32::MAX)
}

/// This start's marker, locked while the process lives and removed once it mounts.
pub struct Pending {
    path: PathBuf,
    _lock: std::fs::File,
}

impl Pending {
    fn finish(self) {
        let Pending { path, _lock } = self;
        drop(_lock);
        let _ = std::fs::remove_file(path);
    }
}

/// Counts this start as pending and returns how many were pending before it.
pub fn begin(dir: &Path) -> std::io::Result<(u32, Pending)> {
    let prev = misses(dir);
    std::fs::create_dir_all(dir)?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    let path = dir.join(format!("{MARKER}-{}-{stamp}", std::process::id()));
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&path)?;
    lock.try_lock().map_err(std::io::Error::from)?;
    Ok((prev, Pending { path, _lock: lock }))
}

/// A finished start breaks the run of unfinished ones.
pub fn cleared(dir: &Path) {
    for p in abandoned(dir) {
        let _ = std::fs::remove_file(p);
    }
}

struct Session {
    reason: Option<Reason>,
    dir: Option<PathBuf>,
    pending: Mutex<Option<Pending>>,
}

static SESSION: OnceLock<Session> = OnceLock::new();
static LEAVING: AtomicBool = AtomicBool::new(false);

/// Decides before any window exists, and counts a normal start as pending. A safe session keeps the count, so closing
/// it and starting again comes back safe instead of failing twice more.
pub fn start() {
    let dir = crate::settings::config_dir();
    let flag = has_flag(std::env::args_os());
    let env = std::env::var(ENV).ok();
    let reason = decide(dir.as_deref().map_or(0, misses), flag, env.as_deref());
    let mut pending = None;
    match (reason, &dir) {
        (Some(r), _) => log::warn!(
            "[safe-mode] starting in safe mode because {}: no plugins, default preferences, no work recovery.              Restart normally from the banner to leave it.",
            r.describe()
        ),
        (None, Some(d)) => match begin(d) {
            Ok((_, p)) => pending = Some(p),
            Err(e) => log::warn!("[safe-mode] could not count this start in {}: {e}", d.display()),
        },
        (None, None) => {}
    }
    let _ = SESSION.set(Session { reason, dir, pending: Mutex::new(pending) });
}

pub fn active() -> Option<Reason> {
    SESSION.get().and_then(|s| s.reason)
}

/// The interface is up: a normal start is finished.
pub fn mounted() {
    let Some(Session { reason: None, dir: Some(dir), pending }) = SESSION.get() else { return };
    if let Some(p) = pending.lock().unwrap_or_else(PoisonError::into_inner).take() {
        p.finish();
        cleared(dir);
    }
}

/// The banner's Restart normally: a new process without this session's switch or variable, and a cleared count. The
/// count is set aside before the new process reads it, and put back when that process does not start.
pub fn restart_normally() -> Result<(), String> {
    if LEAVING.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let held: Vec<(PathBuf, PathBuf)> = SESSION
        .get()
        .and_then(|s| s.dir.as_deref())
        .map(|dir| {
            abandoned(dir)
                .into_iter()
                .filter_map(|p| {
                    let name = p.file_name()?.to_string_lossy().replacen(MARKER, HELD, 1);
                    let aside = p.with_file_name(name);
                    std::fs::rename(&p, &aside).ok().map(|()| (p, aside))
                })
                .collect()
        })
        .unwrap_or_default();
    let spawned = if cfg!(target_os = "android") {
        // An Android app cannot start itself, it closes and the person opens it again.
        Ok(())
    } else {
        std::env::current_exe().and_then(|exe| {
            let args = restart_args(std::env::args_os().collect());
            std::process::Command::new(exe).args(args.iter().skip(1)).env_remove(ENV).spawn().map(|_| ())
        })
    };
    match spawned {
        Ok(()) => {
            for (_, aside) in held {
                let _ = std::fs::remove_file(aside);
            }
            Ok(())
        }
        Err(e) => {
            for (p, aside) in held {
                let _ = std::fs::rename(aside, p);
            }
            LEAVING.store(false, Ordering::SeqCst);
            Err(e.to_string())
        }
    }
}
