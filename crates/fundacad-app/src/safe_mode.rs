//! FundaCAD 1's safe_mode.rs: safe mode is defaults, no plugins and no work recovery, with a banner that says why. Each
//! start holds a locked marker, renamed once the main window has drawn and gone after `EARLY` or a normal quit. A marker
//! whose lock is free is a start that ended badly, and enough of them in a row make the next start ask how to go on.

mod ask;

#[cfg(test)]
#[path = "safe_mode_tests.rs"]
mod tests;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Duration;

use gpui::App;

use crate::engine::limits::{self, Limit};
use crate::i18n::{t, tr};

pub const MARKER: &str = "launch-pending";
const CRASHED: &str = "launch-early";
const HELD: &str = "launch-held";
/// Starts that never drew the window.
pub const THRESHOLD: u32 = 2;
/// Starts that ended badly either way. One more than above, since a person ending the app leaves the same trace.
pub const CRASH_THRESHOLD: u32 = 3;
/// How long after its start an ending still counts.
const EARLY: Duration = Duration::from_secs(120);
pub const FLAG: &str = "--safe-mode";
pub const ENV: &str = "FUNDACAD_SAFE_MODE";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    FailedStarts(u32),
    /// The person picked it after that many starts did not finish.
    Chosen(u32),
    /// The person picked it after that many starts ended soon after the window came up.
    Crashes(u32),
    Flag,
    Env,
}

impl Reason {
    /// English, for the log and the problem report.
    pub fn describe(self) -> String {
        match self {
            Reason::FailedStarts(n) => format!("the last {n} starts did not finish"),
            Reason::Chosen(n) => format!("it was chosen after the last {n} starts did not finish"),
            Reason::Crashes(n) => format!("it was chosen after {n} unexpected ends soon after starting"),
            Reason::Flag => format!("it was started with {FLAG}"),
            Reason::Env => format!("{ENV} is set"),
        }
    }

    /// The banner's reason, in the language.
    pub fn why(self) -> String {
        match self {
            Reason::FailedStarts(n) => tr!("safeMode.why.failedStarts", n = n as i64),
            Reason::Chosen(n) => tr!("safeMode.why.chosen", n = n as i64),
            Reason::Crashes(n) => tr!("safeMode.why.crashes", n = n as i64),
            Reason::Flag => t("safeMode.why.flag"),
            Reason::Env => t("safeMode.why.env"),
        }
    }

    /// What a restart cannot undo for the person.
    pub fn leave_note(self) -> Option<String> {
        match self {
            Reason::FailedStarts(_) | Reason::Chosen(_) | Reason::Crashes(_) => None,
            Reason::Flag => Some(t("safeMode.leave.flag")),
            Reason::Env => Some(t("safeMode.leave.env")),
        }
    }

    fn count(self) -> u32 {
        match self {
            Reason::FailedStarts(n) | Reason::Chosen(n) | Reason::Crashes(n) => n,
            Reason::Flag | Reason::Env => 0,
        }
    }

    fn question(self) -> &'static str {
        if matches!(self, Reason::Crashes(_)) {
            "safeMode.ask.crashes"
        } else {
            "safeMode.ask.failedStarts"
        }
    }
}

pub fn env_on(value: Option<&str>) -> bool {
    matches!(value.map(|v| v.trim().to_ascii_lowercase()).as_deref(), Some("1" | "true" | "yes" | "on"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    Normal,
    Safe(Reason),
    /// With the reason safe mode has when it is the answer.
    Ask(Reason),
}

/// An explicit request is preferred over the count, so the banner names what the person can actually undo.
pub fn decide(misses: u32, crashes: u32, flag: bool, env: Option<&str>) -> Start {
    let ended = misses.saturating_add(crashes);
    if flag {
        Start::Safe(Reason::Flag)
    } else if env_on(env) {
        Start::Safe(Reason::Env)
    } else if misses >= THRESHOLD {
        Start::Ask(Reason::Chosen(misses))
    } else if ended >= CRASH_THRESHOLD {
        Start::Ask(Reason::Crashes(ended))
    } else {
        Start::Normal
    }
}

pub fn has_flag<I: IntoIterator<Item = OsString>>(args: I) -> bool {
    args.into_iter().skip(1).any(|a| a == FLAG)
}

/// The arguments a normal restart is given, and the ones the app reads a file from: these, without the switch.
pub fn restart_args(args: Vec<OsString>) -> Vec<OsString> {
    args.into_iter().filter(|a| a != FLAG).collect()
}

/// The `kind` markers whose process is gone, so their lock is free. A start still running holds its own, which keeps
/// launches opened together from counting each other as failures.
fn abandoned(dir: &Path, kind: &str) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    entries
        .flatten()
        .filter(|e| e.file_name().to_str().is_some_and(|n| n.starts_with(kind) && n.len() > kind.len()))
        .map(|e| e.path())
        .filter(|p| std::fs::OpenOptions::new().write(true).open(p).is_ok_and(|f| f.try_lock().is_ok()))
        .collect()
}

fn count(dir: &Path, kind: &str) -> u32 {
    abandoned(dir, kind).len().try_into().unwrap_or(u32::MAX)
}

/// How many starts in a row never drew the window.
pub fn misses(dir: &Path) -> u32 {
    count(dir, MARKER)
}

/// How many starts in a row ended soon after they drew it, with no quit.
pub fn crashes(dir: &Path) -> u32 {
    count(dir, CRASHED)
}

/// This start's marker, locked while the process lives.
pub struct Pending {
    path: PathBuf,
    _lock: std::fs::File,
}

impl Pending {
    /// The window has drawn, so from here an end counts as a crash.
    fn mount(&mut self) {
        let Some(name) = self.path.file_name().map(|n| n.to_string_lossy().replacen(MARKER, CRASHED, 1)) else {
            return;
        };
        let to = self.path.with_file_name(name);
        match std::fs::rename(&self.path, &to) {
            Ok(()) => self.path = to,
            Err(e) => log::warn!("[safe-mode] {}: {e}", self.path.display()),
        }
    }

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

/// A start that went well breaks the run of bad ones.
pub fn cleared(dir: &Path) {
    for p in abandoned(dir, MARKER).into_iter().chain(abandoned(dir, CRASHED)) {
        let _ = std::fs::remove_file(p);
    }
}

struct Session {
    reason: Option<Reason>,
    dir: Option<PathBuf>,
    pending: Mutex<Option<Pending>>,
    /// What the answer Reset settings did, until the window can say so.
    reset: Mutex<Option<Result<PathBuf, String>>>,
    /// The limits this start took back, until the window can say so.
    limits: Mutex<Vec<Limit>>,
}

static SESSION: OnceLock<Session> = OnceLock::new();
static LEAVING: AtomicBool = AtomicBool::new(false);
/// Counts the waits for `EARLY`, only the latest one says the start went well.
static WAIT: AtomicU64 = AtomicU64::new(0);

/// After `ended` bad starts in a row, a change of the limits that was never proven is undone before anything is asked.
fn take_limits_back(dir: &Path, ended: u32) -> Vec<Limit> {
    if ended < THRESHOLD {
        return Vec::new();
    }
    let back = limits::take_back(dir);
    if !back.is_empty() {
        let ids: Vec<_> = back.iter().map(|l| l.id()).collect();
        log::warn!("[safe-mode] {ended} bad starts in a row after a change of the limits, reset: {}", ids.join(", "));
    }
    back
}

/// Decides before any window exists, and counts a normal start as pending. A safe session keeps the count, so closing
/// it and starting again asks again instead of failing twice more.
pub fn start() {
    let dir = crate::settings::config_dir();
    let flag = has_flag(std::env::args_os());
    let env = std::env::var(ENV).ok();
    let (missed, crashed) = dir.as_deref().map_or((0, 0), |d| (misses(d), crashes(d)));
    let mut reset = None;
    let mut decided = decide(missed, crashed, flag, env.as_deref());
    let mut back = Vec::new();
    if let (Some(d), Start::Normal | Start::Ask(_)) = (&dir, decided) {
        back = take_limits_back(d, missed.saturating_add(crashed));
        if !back.is_empty() {
            decided = Start::Normal;
        }
    }
    let reason = match (decided, &dir) {
        (Start::Safe(r), _) => Some(r),
        (Start::Ask(why), Some(d)) => {
            let answer = can_ask().then(|| ask::ask(d, why, dialog)).flatten();
            log::warn!("[safe-mode] {} bad starts in a row, how to start: {answer:?}", why.count());
            let (reason, resets) = ask::settle(why, answer);
            if resets {
                let done = crate::settings::reset_in(d);
                match &done {
                    Ok(backup) => log::info!("settings were reset, the old ones are in {}", backup.display()),
                    Err(e) => log::warn!("settings were not reset: {e}"),
                }
                reset = Some(done);
            }
            reason
        }
        _ => None,
    };
    let mut pending = None;
    match (reason, &dir) {
        (Some(r), _) => log::warn!(
            "[safe-mode] starting in safe mode because {}: no plugins, default preferences, no work recovery. \
             Restart normally from the banner to leave it.",
            r.describe()
        ),
        (None, Some(d)) => match begin(d) {
            Ok((_, p)) => pending = Some(p),
            Err(e) => log::warn!("[safe-mode] could not count this start in {}: {e}", d.display()),
        },
        (None, None) => {}
    }
    let _ = SESSION.set(Session {
        reason,
        dir,
        pending: Mutex::new(pending),
        reset: Mutex::new(reset),
        limits: Mutex::new(back),
    });
}

/// A phone has no dialog before the app, and nobody answers a shot run.
fn can_ask() -> bool {
    !cfg!(any(target_os = "android", target_os = "ios")) && std::env::var_os("FUNDA_SHOT").is_none()
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn dialog(_: &str, _: [&str; 3]) -> Option<usize> {
    None
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use ask::dialog;

pub fn active() -> Option<Reason> {
    SESSION.get().and_then(|s| s.reason)
}

/// The interface is up. The start has gone well once it runs for `EARLY` or is quit, until then its end is a crash.
pub fn mounted(cx: &mut App) {
    let Some(Session { reason: None, pending, .. }) = SESSION.get() else { return };
    if let Some(p) = pending.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
        p.mount();
    }
    cx.on_app_quit(|_| {
        went_well(false);
        std::future::ready(())
    })
    .detach();
    wait(cx);
}

/// A changed limit is on trial like a start: an end within `EARLY` of it counts as a crash.
pub fn limits_changed(cx: &mut App) {
    let Some(Session { reason: None, dir: Some(dir), pending, .. }) = SESSION.get() else { return };
    let mut pending = pending.lock().unwrap_or_else(PoisonError::into_inner);
    if pending.is_none() {
        match begin(dir) {
            Ok((_, mut p)) => {
                p.mount();
                *pending = Some(p);
            }
            Err(e) => log::warn!("[safe-mode] could not count this change in {}: {e}", dir.display()),
        }
    }
    wait(cx);
}

fn wait(cx: &mut App) {
    let mine = WAIT.fetch_add(1, Ordering::SeqCst) + 1;
    cx.spawn(async move |cx| {
        cx.background_executor().timer(EARLY).await;
        if WAIT.load(Ordering::SeqCst) == mine {
            went_well(true);
        }
    })
    .detach();
}

fn went_well(lasted: bool) {
    let Some(Session { dir: Some(dir), pending, .. }) = SESSION.get() else { return };
    if let Some(p) = pending.lock().unwrap_or_else(PoisonError::into_inner).take() {
        settle(dir, p, lasted);
    }
}

/// This start makes way for another try of the same launch, so it does not count.
pub fn call_off() {
    let pending = SESSION.get().and_then(|s| s.pending.lock().unwrap_or_else(PoisonError::into_inner).take());
    if let Some(p) = pending {
        p.finish();
    }
}

/// A quit within `EARLY` is no crash, but says nothing about a limit changed just before it.
fn settle(dir: &Path, pending: Pending, lasted: bool) {
    pending.finish();
    cleared(dir);
    if lasted {
        limits::proven();
    }
}

/// What the reset picked before the start did, once.
pub fn take_reset() -> Option<Result<PathBuf, String>> {
    SESSION.get()?.reset.lock().unwrap_or_else(PoisonError::into_inner).take()
}

/// The limits this start took back, once.
pub fn take_limits() -> Vec<Limit> {
    SESSION
        .get()
        .map_or_else(Vec::new, |s| std::mem::take(&mut *s.limits.lock().unwrap_or_else(PoisonError::into_inner)))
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
            [MARKER, CRASHED]
                .into_iter()
                .flat_map(|kind| abandoned(dir, kind))
                .filter_map(|p| {
                    let aside = p.with_file_name(format!("{HELD}-{}", p.file_name()?.to_string_lossy()));
                    std::fs::rename(&p, &aside).ok().map(|()| (p, aside))
                })
                .collect()
        })
        .unwrap_or_default();
    let spawned = if cfg!(any(target_os = "android", target_os = "ios")) {
        // A phone app cannot start itself, it closes and the person opens it again.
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
