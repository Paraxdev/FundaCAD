//! What a package was allowed and what it did: each address, program and key the person agreed to or refused, and a
//! record of its requests, programs and files without their contents. Both live in `<config>/plugin-data/<Id>`, out
//! of the package's own reach.

#[cfg(test)]
#[path = "ledger_tests.rs"]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use gpui::{App, Global};
use serde::{Deserialize, Serialize};

pub const NETWORK: &str = "network";
pub const LOCAL: &str = "network.local";
pub const PROGRAM: &str = "process.spawn";
pub const SECRETS: &str = "secrets";
/// The grants asked about again at their first use, each address and program on its own.
pub const ASKED: [&str; 4] = [NETWORK, LOCAL, PROGRAM, SECRETS];

const ACCESS_FILE: &str = "access.json";
const RECORD_FILE: &str = "activity.json";
pub const STAGING: &str = "staging";
const MAX_RECORD: usize = 200;
const MAX_ITEMS: usize = 64;
pub const MAX_KEYS: usize = 16;
/// Questions a plugin may lose in one run before it is not heard any more.
const PATIENCE: u32 = 3;

pub fn asks(m: &super::Manifest) -> bool {
    m.grants.iter().any(|g| ASKED.contains(&g.as_str()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Word {
    Yes,
    No,
    Ask,
}

/// A key the host keeps for a plugin, never its value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Key {
    pub label: String,
    /// The only address it is sent to, `https://api.example.com`.
    pub origin: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Access {
    allowed: BTreeMap<String, BTreeMap<String, bool>>,
    keys: BTreeMap<String, Key>,
}

/// One thing a plugin did. The same thing done again soon counts on instead of filling the record.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Deed {
    /// Milliseconds since 1970, of the last time.
    pub at: u64,
    /// One of the `DID_` names.
    pub what: String,
    pub target: String,
    pub ok: bool,
    pub ms: u64,
    pub bytes: u64,
    pub times: u32,
}

pub const DID_REQUEST: &str = "request";
pub const DID_START: &str = "start";
pub const DID_EXPORT: &str = "export";
pub const DID_SAVE: &str = "save";
pub const DID_ALLOW: &str = "allow";
pub const DID_REFUSE: &str = "refuse";
pub const DID_FORGET: &str = "forget";

#[derive(Debug, Default)]
pub struct Ledger {
    dir: Option<PathBuf>,
    access: Access,
    record: Vec<Deed>,
    /// The programs this run told the plugin of, by the id it names them by, so it never sees their paths.
    pub programs: BTreeMap<String, PathBuf>,
    /// What the person passed over without an answer this run.
    passed: BTreeSet<(String, String)>,
    lost: BTreeMap<String, u32>,
}

/// The file's value, the default without one. A file that does not read allows nothing.
fn read<T: Default + serde::de::DeserializeOwned>(path: &Path) -> T {
    let Ok(bytes) = std::fs::read(path) else { return T::default() };
    serde_json::from_slice(&bytes).unwrap_or_else(|e| {
        log::warn!("{} does not read: {e}", path.display());
        T::default()
    })
}

fn write(dir: Option<&Path>, name: &str, value: &impl Serialize) {
    let Some(dir) = dir else { return };
    let path = dir.join(name);
    let written = (|| {
        std::fs::create_dir_all(dir)?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
        std::fs::rename(&tmp, &path)
    })();
    if let Err(e) = written {
        log::warn!("{}: {e}", path.display());
    }
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

impl Ledger {
    pub fn at(dir: PathBuf) -> Ledger {
        Ledger {
            access: read(&dir.join(ACCESS_FILE)),
            record: read(&dir.join(RECORD_FILE)),
            dir: Some(dir),
            ..Default::default()
        }
    }

    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    pub fn word(&self, grant: &str, item: &str) -> Word {
        match self.access.allowed.get(grant).and_then(|items| items.get(item)) {
            Some(true) => Word::Yes,
            Some(false) => Word::No,
            None if self.passed.contains(&(grant.to_owned(), item.to_owned())) => Word::No,
            None if self.lost.get(grant).is_some_and(|n| *n >= PATIENCE) => Word::No,
            None => Word::Ask,
        }
    }

    /// The person's answer, kept until they change it in Preferences.
    pub fn set(&mut self, grant: &str, item: &str, yes: bool) {
        let items = self.access.allowed.entry(grant.to_owned()).or_default();
        if items.len() >= MAX_ITEMS && !items.contains_key(item) {
            items.pop_first();
        }
        items.insert(item.to_owned(), yes);
        if yes {
            self.lost.remove(grant);
        }
        self.save();
        self.did(if yes { DID_ALLOW } else { DID_REFUSE }, item, true, 0, 0);
    }

    /// Has the person asked about `item` again, whatever they said before.
    pub fn ask_about(&mut self, grant: &str, item: &str) {
        if let Some(items) = self.access.allowed.get_mut(grant) {
            items.remove(item);
        }
        self.passed.remove(&(grant.to_owned(), item.to_owned()));
        self.lost.remove(grant);
        self.save();
    }

    /// A question closed without an answer, not asked again this run.
    pub fn pass(&mut self, grant: &str, item: &str) {
        self.passed.insert((grant.to_owned(), item.to_owned()));
        self.lose(grant);
    }

    /// Counts a question the plugin lost, after which some more end its asking.
    pub fn lose(&mut self, grant: &str) {
        *self.lost.entry(grant.to_owned()).or_default() += 1;
    }

    pub fn items(&self, grant: &str) -> Vec<(String, bool)> {
        self.access.allowed.get(grant).into_iter().flatten().map(|(item, yes)| (item.clone(), *yes)).collect()
    }

    pub fn key(&self, name: &str) -> Option<&Key> {
        self.access.keys.get(name)
    }

    pub fn keys(&self) -> Vec<(String, Key)> {
        self.access.keys.iter().map(|(name, key)| (name.clone(), key.clone())).collect()
    }

    /// Notes that the keychain holds key `name`, None once it is forgotten.
    pub fn keep_key(&mut self, name: &str, key: Option<Key>) {
        let Some(origin) = key.as_ref().or(self.access.keys.get(name)).map(|k| k.origin.clone()) else { return };
        let what = if key.is_some() { DID_ALLOW } else { DID_FORGET };
        match key {
            Some(key) => {
                self.lost.remove(SECRETS);
                self.access.keys.insert(name.to_owned(), key)
            }
            None => self.access.keys.remove(name),
        };
        self.save();
        self.did(what, &format!("{name}, {origin}"), true, 0, 0);
    }

    /// Asks about everything again, as after another package took this one's place unsigned.
    pub fn ask_again(&mut self) {
        self.access.allowed.clear();
        self.save();
    }

    fn save(&self) {
        write(self.dir(), ACCESS_FILE, &self.access);
    }

    pub fn did(&mut self, what: &str, target: &str, ok: bool, ms: u64, bytes: u64) {
        let at = now();
        match self.record.last_mut().filter(|d| d.what == what && d.target == target && d.ok == ok) {
            Some(d) => {
                (d.at, d.ms, d.bytes, d.times) =
                    (at, d.ms.saturating_add(ms), d.bytes.saturating_add(bytes), d.times.saturating_add(1))
            }
            None => {
                let (what, target) = (what.to_owned(), target.to_owned());
                self.record.push(Deed { at, what, target, ok, ms, bytes, times: 1 });
            }
        }
        let over = self.record.len().saturating_sub(MAX_RECORD);
        self.record.drain(..over);
        write(self.dir(), RECORD_FILE, &self.record);
    }

    /// The record, oldest first.
    pub fn record(&self) -> &[Deed] {
        &self.record
    }

    pub fn clear_record(&mut self) {
        self.record.clear();
        write(self.dir(), RECORD_FILE, &self.record);
    }
}

pub type Shared = Arc<Mutex<Ledger>>;

pub fn lock(l: &Shared) -> MutexGuard<'_, Ledger> {
    l.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Default)]
struct Ledgers(BTreeMap<String, Shared>);

impl Global for Ledgers {}

/// Where the host keeps what belongs to package `id`, outside its own folder.
pub fn data_dir(id: &str) -> Option<PathBuf> {
    if !super::manifest::id_ok(id) {
        return None;
    }
    Some(crate::settings::config_dir()?.join("plugin-data").join(id))
}

/// The one ledger of package `id`, which its running instance and Preferences both write.
pub fn of(id: &str, cx: &mut App) -> Shared {
    let made = || Arc::new(Mutex::new(data_dir(id).map(Ledger::at).unwrap_or_default()));
    cx.default_global::<Ledgers>().0.entry(id.to_ascii_lowercase()).or_insert_with(made).clone()
}

/// Forgets what a removed package was allowed, its keys and what it did. It has to be stopped.
pub fn forget(id: &str, cx: &mut App) {
    let ledger = of(id, cx);
    cx.default_global::<Ledgers>().0.remove(&id.to_ascii_lowercase());
    let ledger = lock(&ledger);
    let names: Vec<String> = ledger.access.keys.keys().cloned().collect();
    for name in names {
        if let Err(e) = super::onshape::keystore::erase(id, &name) {
            log::warn!("plugin {id}: its key {name} stays in the keychain: {e}");
        }
    }
    let Some(dir) = ledger.dir() else { return };
    for file in [ACCESS_FILE, RECORD_FILE] {
        let _ = std::fs::remove_file(dir.join(file));
    }
    let _ = std::fs::remove_dir_all(dir.join(STAGING));
    // Only when nothing else is in it.
    let _ = std::fs::remove_dir(dir);
}
