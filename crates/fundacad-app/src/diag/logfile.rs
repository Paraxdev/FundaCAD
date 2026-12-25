//! The app log, FundaCAD 1's src-tauri/src/log_file.rs: `fundacad.log` in the app's log folder, started fresh once it
//! passes 4 MB, with two older generations kept. Every record also goes to stderr and to the ring the console shows.

#[cfg(test)]
#[path = "logfile_tests.rs"]
mod tests;

use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

pub const NAME: &str = "fundacad.log";
pub const CAP: u64 = 4 << 20;
pub const KEEP: usize = 3;
/// Tests and test runs point this at a temp folder, so they never write the real log.
pub const DIR_ENV: &str = "FUNDA_LOG_DIR";
const RING: usize = 500;
pub const APP_DIR: &str = fundacad_core::app_folder::APP_DIR;

/// Where FundaCAD 1 kept its log (Tauri's app_log_dir), under FundaCAD 2's own name.
pub fn log_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os(DIR_ENV).filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    if let Some(root) = crate::settings::portable_root() {
        return Some(root.join("logs"));
    }
    if cfg!(target_os = "macos") {
        return dirs::home_dir().map(|h| h.join("Library/Logs").join(APP_DIR));
    }
    dirs::data_local_dir().map(|d| d.join(APP_DIR).join("logs"))
}

pub fn generation(dir: &Path, n: usize) -> PathBuf {
    match n {
        0 => dir.join(NAME),
        n => dir.join(format!("fundacad.{n}.log")),
    }
}

fn shift(dir: &Path) {
    for n in (1..KEEP).rev() {
        let _ = fs::rename(generation(dir, n - 1), generation(dir, n));
    }
}

pub struct LogFile {
    dir: PathBuf,
    cap: u64,
    file: File,
    len: u64,
}

impl LogFile {
    /// A log already over `cap` from the last run is moved down a generation first.
    pub fn open(dir: &Path, cap: u64) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let path = generation(dir, 0);
        if fs::metadata(&path).is_ok_and(|m| m.len() >= cap) {
            shift(dir);
        }
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        let len = file.metadata().map_or(0, |m| m.len());
        Ok(Self { dir: dir.to_path_buf(), cap, file, len })
    }

    pub fn write_line(&mut self, line: &str) -> io::Result<()> {
        if self.len >= self.cap {
            shift(&self.dir);
            self.file = OpenOptions::new().create(true).append(true).open(generation(&self.dir, 0))?;
            self.len = 0;
        }
        self.file.write_all(line.as_bytes())?;
        self.file.write_all(b"\n")?;
        self.len += line.len() as u64 + 1;
        Ok(())
    }
}

/// The last `max` bytes across the generations, from a line start, with user names hidden.
pub fn tail(dir: &Path, max: u64) -> Option<String> {
    let mut chunks = Vec::new();
    let (mut left, mut cut) = (max, false);
    for n in 0..KEEP {
        let Ok(mut file) = File::open(generation(dir, n)) else { continue };
        let len = file.metadata().map_or(0, |m| m.len());
        let from = len - len.min(left);
        // One byte more than kept, so a cut that falls on a line start keeps that line.
        let back = u64::from(from > 0);
        let mut buf = Vec::new();
        if file.seek(SeekFrom::Start(from - back)).is_err()
            || file.take(len - from + back).read_to_end(&mut buf).is_err()
        {
            continue;
        }
        left -= len - from;
        cut = from > 0;
        chunks.push(buf);
        if left == 0 {
            break;
        }
    }
    let mut bytes: Vec<u8> = chunks.into_iter().rev().flatten().collect();
    if cut {
        let first_line = bytes.iter().position(|&b| b == b'\n').map_or(bytes.len(), |i| i + 1);
        bytes.drain(..first_line);
    }
    (!bytes.is_empty()).then(|| super::report::redact(&String::from_utf8_lossy(&bytes)))
}

/// How much the log keeps, set by `logLevel` in settings.json or the FUNDA_LOG override.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Error,
    #[default]
    Warning,
    Info,
    Verbose,
}

pub const SETTING: &str = "logLevel";
pub const LEVEL_ENV: &str = "FUNDA_LOG";

impl Level {
    pub const ALL: [Level; 4] = [Level::Error, Level::Warning, Level::Info, Level::Verbose];

    pub fn id(self) -> &'static str {
        match self {
            Level::Error => "error",
            Level::Warning => "warning",
            Level::Info => "info",
            Level::Verbose => "verbose",
        }
    }

    pub fn parse(s: &str) -> Option<Level> {
        match s.trim().to_ascii_lowercase().as_str() {
            "error" => Some(Level::Error),
            "warning" | "warn" => Some(Level::Warning),
            "info" => Some(Level::Info),
            "verbose" | "debug" | "trace" => Some(Level::Verbose),
            _ => None,
        }
    }

    fn filter(self) -> log::LevelFilter {
        match self {
            Level::Error => log::LevelFilter::Error,
            Level::Warning => log::LevelFilter::Warn,
            Level::Info => log::LevelFilter::Info,
            Level::Verbose => log::LevelFilter::Debug,
        }
    }

    /// Whether a record is kept. Verbose opens debug records only to FundaCAD's own crates, not the GPU and window
    /// libraries under them.
    pub fn passes(self, record: log::Level, target: &str) -> bool {
        if record == log::Level::Debug {
            return self == Level::Verbose && target.starts_with("fundacad");
        }
        record <= self.filter()
    }

    /// The file keeps Info at least, so a problem report still carries slow builds, uploads and plugin loads.
    pub fn file(self) -> Level {
        self.max(Level::Info)
    }

    /// A readable override wins over the stored setting, anything unreadable falls back to the default.
    pub fn chosen(env: Option<&str>, stored: Option<&str>) -> Level {
        env.and_then(Level::parse).or_else(|| stored.and_then(Level::parse)).unwrap_or_default()
    }
}

static LEVEL: AtomicU8 = AtomicU8::new(Level::Warning as u8);
static OVERRIDDEN: AtomicBool = AtomicBool::new(false);

/// FUNDA_LOG set a readable level for this run, so a choice in Preferences is not stored.
pub fn overridden() -> bool {
    OVERRIDDEN.load(Ordering::Relaxed)
}

/// Why a level that was given cannot be read, None when it reads or was not given.
pub fn unreadable(source: &str, value: Option<&str>) -> Option<String> {
    let v = value.filter(|v| Level::parse(v).is_none())?;
    Some(format!("{source} {v:?} is not a log level, it takes error, warning, info or verbose"))
}

pub fn level() -> Level {
    Level::ALL.get(usize::from(LEVEL.load(Ordering::Relaxed))).copied().unwrap_or_default()
}

/// Applies at once: the console and stderr follow it, the file at Info at least, and the engine reports its times
/// only at Verbose.
pub fn set_level(level: Level) {
    LEVEL.store(level as u8, Ordering::Relaxed);
    log::set_max_level(level.file().filter());
    fundacad_client::set_timing(level == Level::Verbose);
}

/// Read straight from settings.json, since the logger starts before the settings store.
fn stored_level() -> Option<String> {
    let text = fs::read_to_string(crate::settings::config_dir()?.join("settings.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    v.get(SETTING)?.as_str().map(str::to_owned)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub level: log::Level,
    pub text: String,
}

struct Logger {
    start: Instant,
    file: Mutex<Option<LogFile>>,
    ring: Mutex<VecDeque<Line>>,
}

/// A panic hook logs from the panicking thread, which may already hold the lock, so it never waits then.
fn guard<T>(m: &Mutex<T>) -> Option<std::sync::MutexGuard<'_, T>> {
    if std::thread::panicking() {
        m.try_lock().ok()
    } else {
        Some(m.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
    }
}

static LOGGER: OnceLock<Logger> = OnceLock::new();
static WRITTEN: AtomicUsize = AtomicUsize::new(0);

impl log::Log for Logger {
    fn enabled(&self, m: &log::Metadata) -> bool {
        level().file().passes(m.level(), m.target())
    }

    fn log(&self, r: &log::Record) {
        if !self.enabled(r.metadata()) {
            return;
        }
        let shown = level().passes(r.level(), r.target());
        let text = format!("{:>8.3} [{}] {}", self.start.elapsed().as_secs_f64(), r.level(), r.args());
        if shown {
            // Note: a windows_subsystem build has no stderr, writing to it then fails and that is fine.
            let _ = writeln!(io::stderr(), "{text}");
        }
        if let Some(mut file) = guard(&self.file) {
            if let Some(f) = file.as_mut() {
                let _ = f.write_line(&text);
            }
        }
        if let Some(mut ring) = guard(&self.ring).filter(|_| shown) {
            if ring.len() == RING {
                ring.pop_front();
            }
            ring.push_back(Line { level: r.level(), text });
        }
        WRITTEN.fetch_add(1, Ordering::Relaxed);
    }

    fn flush(&self) {}
}

/// Starts the logger, the file when the log folder can be written.
pub fn start() {
    let dir = log_dir();
    let file = dir.as_deref().and_then(|d| LogFile::open(d, CAP).ok());
    let opened = file.is_some();
    let logger = LOGGER.get_or_init(|| Logger {
        start: Instant::now(),
        file: Mutex::new(file),
        ring: Mutex::new(VecDeque::new()),
    });
    let env = std::env::var(LEVEL_ENV).ok();
    let stored = stored_level();
    let chosen = Level::chosen(env.as_deref(), stored.as_deref());
    OVERRIDDEN.store(env.as_deref().and_then(Level::parse).is_some(), Ordering::Relaxed);
    if log::set_logger(logger).is_ok() {
        set_level(chosen);
    }
    let bad =
        [unreadable(LEVEL_ENV, env.as_deref()), unreadable(&format!("{SETTING} in settings.json"), stored.as_deref())];
    for why in bad.into_iter().flatten() {
        log::warn!("{why}");
    }
    match (dir, opened) {
        (Some(d), true) => log::info!("FundaCAD {} log in {}", env!("FUNDACAD_VERSION"), d.display()),
        (Some(d), false) => log::warn!("the log file in {} could not be opened", d.display()),
        (None, _) => log::warn!("this system names no folder for the log file"),
    }
}

/// This run's lines at the current level, oldest first.
pub fn lines() -> Vec<Line> {
    let keep = level().filter();
    LOGGER
        .get()
        .and_then(|l| l.ring.lock().ok().map(|r| r.iter().filter(|l| l.level <= keep).cloned().collect()))
        .unwrap_or_default()
}

/// How many lines this run wrote, so a view can tell when to redraw.
pub fn written() -> usize {
    WRITTEN.load(Ordering::Relaxed)
}
