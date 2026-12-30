//! Saved environments, FundaCAD 1's environmentLibrary.ts: a name, the panorama's turn and exposure and its Radiance
//! file by hash, kept on this computer beside the settings so every document can light with them.

#[cfg(test)]
#[path = "env_library_tests.rs"]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use super::panorama::DocEnv;

const LIST: &str = "library.json";
pub const MAX_NAME: usize = 60;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    pub name: String,
    /// The blob hash of the Radiance file, which is also its file name here.
    pub hash: String,
    /// The imported file's name.
    pub file: String,
    pub turn: f32,
    pub exposure: f32,
    /// The tile's colours.
    pub tint: (u32, u32),
    /// The names it had before, which documents lit with it still hold.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub was: Vec<String>,
}

impl Saved {
    pub fn env(&self) -> DocEnv {
        DocEnv {
            hash: self.hash.clone(),
            name: self.file.clone(),
            turn: self.turn,
            exposure: self.exposure,
            saved: Some(self.name.clone()),
            behind: None,
        }
    }

    /// True when `env` is this saved look as it was saved.
    pub fn is(&self, env: &DocEnv) -> bool {
        env.saved.as_deref() == Some(self.name.as_str()) && env.hash == self.hash
    }

    fn was(&self, env: &DocEnv) -> bool {
        env.hash == self.hash && env.saved.as_ref().is_some_and(|n| self.was.contains(n))
    }
}

/// The saved look `env` came from, also when it was renamed since.
pub fn of<'a>(list: &'a [Saved], env: &DocEnv) -> Option<&'a Saved> {
    list.iter().find(|s| s.is(env)).or_else(|| list.iter().find(|s| s.was(env)))
}

pub fn dir() -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(dir) = test_dir() {
        return Some(dir);
    }
    crate::settings::config_dir().map(|d| d.join("environments"))
}

#[cfg(test)]
thread_local!(static TEST_DIR: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) });

/// Gives this test's thread a library of its own, tests having no config folder.
#[cfg(test)]
pub fn use_test_dir(dir: PathBuf) {
    TEST_DIR.set(Some(dir));
}

#[cfg(test)]
fn test_dir() -> Option<PathBuf> {
    TEST_DIR.with_borrow(Clone::clone)
}

pub fn file_of(dir: &Path, hash: &str) -> PathBuf {
    dir.join(format!("{hash}.hdr"))
}

/// The saved looks, None when the list is there but does not parse.
fn parsed(dir: &Path) -> Option<Vec<Saved>> {
    let Ok(bytes) = std::fs::read(dir.join(LIST)) else { return Some(Vec::new()) };
    let list: Vec<Saved> = serde_json::from_slice(&bytes).ok()?;
    Some(list.into_iter().filter(|s| super::panorama::is_hash(&s.hash)).collect())
}

pub fn read(dir: &Path) -> Vec<Saved> {
    parsed(dir).unwrap_or_default()
}

/// The list to change, a damaged one moved aside to library.json.bak first so nothing it names is lost.
fn for_write(dir: &Path) -> std::io::Result<Vec<Saved>> {
    if let Some(list) = parsed(dir) {
        return Ok(list);
    }
    std::fs::rename(dir.join(LIST), dir.join(format!("{LIST}.bak")))?;
    Ok(Vec::new())
}

fn put(tmp: &Path, dest: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let written = std::fs::write(tmp, bytes).and_then(|()| std::fs::rename(tmp, dest));
    if written.is_err() {
        let _ = std::fs::remove_file(tmp);
    }
    written
}

fn write(dir: &Path, list: &[Saved]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{LIST}.tmp-{}", std::process::id()));
    put(&tmp, &dir.join(LIST), &serde_json::to_vec_pretty(list)?)
}

/// `base`, or `base 2`, `base 3` and on when a saved look has it already.
pub fn unique_name(list: &[Saved], base: &str) -> String {
    let base: String = base.trim().chars().take(MAX_NAME).collect();
    let base = if base.is_empty() { "Environment".to_string() } else { base };
    let taken = |n: &str| list.iter().any(|s| s.name.eq_ignore_ascii_case(n));
    if !taken(&base) {
        return base;
    }
    (2..).map(|i| format!("{base} {i}")).find(|n| !taken(n)).expect("a free name")
}

/// Keeps `env` under a fresh name with its Radiance bytes, the panorama stored once however many looks use it.
pub fn save(dir: &Path, env: &DocEnv, rgbe: &[u8], tint: (u32, u32)) -> std::io::Result<Saved> {
    if !super::panorama::is_hash(&env.hash) {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    std::fs::create_dir_all(dir)?;
    let mut list = for_write(dir)?;
    let base = env.saved.clone().unwrap_or_else(|| super::panorama::shown_name(&env.name));
    let saved = Saved {
        name: unique_name(&list, &base),
        hash: env.hash.clone(),
        file: env.name.clone(),
        turn: env.turn,
        exposure: env.exposure,
        tint,
        was: Vec::new(),
    };
    let file = file_of(dir, &env.hash);
    if !file.is_file() {
        let tmp = dir.join(format!("{}.tmp-{}", env.hash, std::process::id()));
        put(&tmp, &file, rgbe)?;
    }
    list.push(saved.clone());
    write(dir, &list)?;
    Ok(saved)
}

/// Calls the saved look `name` by `to`, numbered when another look has that name. Returns the name it got.
pub fn rename(dir: &Path, name: &str, to: &str) -> std::io::Result<String> {
    let mut list = for_write(dir)?;
    let at = list.iter().position(|s| s.name == name).ok_or(std::io::ErrorKind::NotFound)?;
    let mut look = list.remove(at);
    let to = unique_name(&list, to);
    if to != look.name {
        look.was.retain(|n| *n != to);
        look.was.push(std::mem::replace(&mut look.name, to.clone()));
        list.insert(at, look);
        write(dir, &list)?;
    }
    Ok(to)
}

/// Deletes the saved look `name`, and its panorama once no other look uses it.
pub fn remove(dir: &Path, name: &str) -> std::io::Result<()> {
    let mut list = for_write(dir)?;
    let Some(at) = list.iter().position(|s| s.name == name) else { return Ok(()) };
    let gone = list.remove(at);
    write(dir, &list)?;
    if list.iter().all(|s| s.hash != gone.hash) {
        let _ = std::fs::remove_file(file_of(dir, &gone.hash));
    }
    Ok(())
}

static SHOWN: Mutex<Option<Vec<Saved>>> = Mutex::new(None);

/// The saved looks the dock shows, read once.
pub fn shown() -> Vec<Saved> {
    // The cache is shared by every test's thread.
    #[cfg(test)]
    if let Some(dir) = test_dir() {
        return read(&dir);
    }
    let mut shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
    shown.get_or_insert_with(|| dir().map(|d| read(&d)).unwrap_or_default()).clone()
}

pub fn forget_shown() {
    *SHOWN.lock().unwrap_or_else(|e| e.into_inner()) = None;
}
