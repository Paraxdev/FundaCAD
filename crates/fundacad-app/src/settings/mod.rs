//! The app's own settings, one JSON object in `settings.json` under FundaCAD 2's config folder. Each owner reads and
//! writes its key, so a key this build does not know is kept as it was.

mod reset;
#[cfg(test)]
#[path = "store_tests.rs"]
pub(crate) mod tests;

pub use reset::{reset_in, KEEP};

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(not(test))]
use std::sync::{LazyLock, Mutex, PoisonError};

use fundacad_core::app_folder;
use gpui::App;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{Map, Value};

/// Tests and test runs point this at a temp folder, so they never read or write the real settings. A shot run
/// (FUNDA_SHOT) without it gets a throwaway folder per process, so agent driven runs never touch the real recents.
pub const DIR_ENV: &str = app_folder::DIR_ENV;
const FILE: &str = "settings.json";

/// The folder the settings live in, None when the OS names no config folder.
pub fn config_dir() -> Option<PathBuf> {
    let portable = portable_root().map(|d| d.join("config"));
    dir_from(std::env::var_os(DIR_ENV), std::env::var_os("FUNDA_SHOT").is_some(), portable, os_config_dir())
}

/// In a `portable` build, a file named `portable` beside the executable keeps the settings, logs and previews in
/// `data` beside it. A folder where `data` cannot be made, such as Program Files, falls back to the OS folders.
pub fn portable_root() -> Option<PathBuf> {
    if cfg!(test) || !cfg!(feature = "portable") {
        return None;
    }
    static ROOT: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    ROOT.get_or_init(|| {
        let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
        let data = dir.join("data");
        (dir.join("portable").is_file() && std::fs::create_dir_all(&data).is_ok()).then_some(data)
    })
    .clone()
}

/// The folder of the person's own files, languages, palettes, thumbnails and the start page picture, None in safe mode.
pub fn user_dir() -> Option<PathBuf> {
    crate::safe_mode::active().is_none().then(config_dir).flatten()
}

#[cfg(not(test))]
fn os_config_dir() -> Option<PathBuf> {
    app_folder::config_dir(app_folder::Os::HERE, &app_folder::process_env).or_else(dirs::config_dir)
}

// Tests never reach the real config folder, so file side effects like Remove theme find nothing.
#[cfg(test)]
fn os_config_dir() -> Option<PathBuf> {
    TEST_CONFIG.with_borrow(Clone::clone)
}

#[cfg(test)]
thread_local! {
    static TEST_CONFIG: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// Gives this test thread a config folder under `dir`.
#[cfg(test)]
pub fn use_config_in(dir: &Path) {
    TEST_CONFIG.set(Some(dir.to_path_buf()));
}

fn dir_from(env: Option<OsString>, shot_run: bool, portable: Option<PathBuf>, os: Option<PathBuf>) -> Option<PathBuf> {
    match env.filter(|v| !v.is_empty()) {
        Some(dir) => Some(PathBuf::from(dir)),
        None if shot_run => Some(std::env::temp_dir().join(format!("fundacad-shot-{}", std::process::id()))),
        None => portable.or_else(|| os.map(|d| d.join(app_folder::APP_DIR))),
    }
}

#[derive(Debug, Default)]
pub struct Store {
    path: Option<PathBuf>,
    values: Map<String, Value>,
}

impl Store {
    /// A file that is not a JSON object is moved aside to `settings.json.bad`, so the next save does not lose it.
    pub fn load(dir: Option<&Path>) -> Self {
        let Some(dir) = dir else { return Self::default() };
        let path = dir.join(FILE);
        let values = match std::fs::read_to_string(&path) {
            // Notepad may save the file with a byte order mark.
            Ok(text) => match serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) {
                Ok(Value::Object(values)) => values,
                _ => {
                    log::warn!("{} is not a settings file, moved aside", path.display());
                    let _ = std::fs::rename(&path, dir.join(format!("{FILE}.bad")));
                    Map::new()
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Map::new(),
            // A file that is there but cannot be read now, locked or not UTF-8, is left alone and never written over.
            Err(e) => {
                log::warn!("{} could not be read, settings stay unsaved this run: {e}", path.display());
                return Self { path: None, values: Map::new() };
            }
        };
        Self { path: Some(path), values }
    }

    /// Safe mode's store: never written, holding only a plain language setting from the file, never an own file's code.
    pub fn safe(dir: Option<&Path>) -> Self {
        let mut values = Map::new();
        let read = dir.and_then(|d| std::fs::read_to_string(d.join(FILE)).ok());
        let saved = read.and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok());
        if let Some(Value::String(lang)) = saved.as_ref().and_then(|v| v.get(crate::i18n::SETTING)) {
            if plain_language(lang) {
                values.insert(crate::i18n::SETTING.to_string(), Value::String(lang.clone()));
            }
        }
        Self { path: None, values }
    }

    pub fn get<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        serde_json::from_value(self.values.get(key)?.clone()).ok()
    }

    /// Writes the whole file at once, through a temp file so a crash leaves the old one whole.
    pub fn set<T: Serialize>(&mut self, key: &str, value: &T) -> Result<(), String> {
        let value = serde_json::to_value(value).map_err(|e| e.to_string())?;
        self.values.insert(key.to_string(), value);
        self.save()
    }

    /// Drops the values under `keys`, so each reads as never set.
    pub fn remove(&mut self, keys: &[&str]) -> Result<(), String> {
        self.values.retain(|k, _| !keys.contains(&k.as_str()));
        self.save()
    }

    fn save(&self) -> Result<(), String> {
        VERSION.fetch_add(1, Ordering::Relaxed);
        let Some(path) = &self.path else { return Ok(()) };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let text = serde_json::to_string_pretty(&self.values).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// `system`, or a code such as `de`, `fil`, `pt-BR` or `es-419`.
pub(crate) fn plain_language(s: &str) -> bool {
    if s == crate::i18n::SYSTEM {
        return true;
    }
    let (lang, region) = s.split_once('-').map_or((s, None), |(l, r)| (l, Some(r)));
    let lang_ok = (2..=3).contains(&lang.len()) && lang.bytes().all(|b| b.is_ascii_lowercase());
    let region_ok = region.is_none_or(|r| {
        r.len() == 2 && r.bytes().all(|b| b.is_ascii_uppercase())
            || r.len() == 3 && r.bytes().all(|b| b.is_ascii_digit())
    });
    lang_ok && region_ok
}

/// A static rather than a GPUI global, so code off the `App`, such as the transfer dialogs' memory, reads and writes it.
#[cfg(not(test))]
static STORE: LazyLock<Mutex<Store>> = LazyLock::new(Mutex::default);

#[cfg(not(test))]
fn with_store<R>(f: impl FnOnce(&mut Store) -> R) -> R {
    f(&mut STORE.lock().unwrap_or_else(PoisonError::into_inner))
}

// Each test runs on its own thread, so each gets its own settings.
#[cfg(test)]
thread_local! {
    static STORE: std::cell::RefCell<Store> = std::cell::RefCell::default();
}

#[cfg(test)]
fn with_store<R>(f: impl FnOnce(&mut Store) -> R) -> R {
    STORE.with_borrow_mut(f)
}

/// Lets this test's thread keep its settings in `dir`.
#[cfg(test)]
pub fn use_dir(dir: &Path) {
    with_store(|s| *s = Store::load(Some(dir)));
    VERSION.fetch_add(1, Ordering::Relaxed);
}

pub fn init(_cx: &mut App) {
    let dir = config_dir();
    let loaded =
        if crate::safe_mode::active().is_some() { Store::safe(dir.as_deref()) } else { Store::load(dir.as_deref()) };
    with_store(|s| *s = loaded);
    VERSION.fetch_add(1, Ordering::Relaxed);
}

static VERSION: AtomicU64 = AtomicU64::new(0);

/// Another number after every change of any setting, for what keeps a read value between frames.
pub fn version() -> u64 {
    VERSION.load(Ordering::Relaxed)
}

/// Sets the file back to its defaults and reads it again, and returns where the old one was copied to.
pub fn reset() -> Result<PathBuf, String> {
    let dir = with_store(|s| s.path.as_deref().and_then(Path::parent).map(Path::to_path_buf))
        .or_else(config_dir)
        .ok_or_else(|| "there is no settings folder".to_string())?;
    let backup = reset_in(&dir)?;
    if crate::safe_mode::active().is_none() {
        with_store(|s| *s = Store::load(Some(&dir)));
        VERSION.fetch_add(1, Ordering::Relaxed);
    }
    Ok(backup)
}

pub fn get<T: DeserializeOwned>(_cx: &App, key: &str) -> Option<T> {
    read(key)
}

/// Drops the values under `keys`, so each reads as never set.
pub fn remove(keys: &[&str]) {
    let done = with_store(|s| s.remove(keys));
    if let Err(e) = done {
        log::warn!("the settings were not saved: {e}");
    }
}

/// Whether anything is stored under `key`.
pub fn is_set(key: &str) -> bool {
    with_store(|s| s.values.contains_key(key))
}

/// Logs a failed write: the value still holds for this run.
pub fn set<T: Serialize>(_cx: &mut App, key: &str, value: &T) {
    write(key, value);
}

pub fn read<T: DeserializeOwned>(key: &str) -> Option<T> {
    with_store(|s| s.get(key))
}

pub fn write<T: Serialize>(key: &str, value: &T) {
    if let Err(e) = with_store(|s| s.set(key, value)) {
        log::warn!("the settings were not saved: {e}");
    }
}
