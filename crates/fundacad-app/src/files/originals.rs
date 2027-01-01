//! Documents that live behind a phone's file picker. The app works on a copy of each in a folder of its own, and what
//! it saves there goes back to the original. A small file beside the folder says where the original is and what was
//! the same in both places last, so a change on either side is never written over unseen.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use fundacad_client::transfer::files::IMPORT_EXTS;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[cfg(any(target_os = "android", target_os = "ios"))]
#[path = "originals_android.rs"]
mod picker;
#[cfg(test)]
#[path = "originals_tests.rs"]
pub mod tests;

#[cfg(any(target_os = "android", target_os = "ios"))]
pub use picker::install;

/// Where the originals are. Every call may take as long as a cloud does.
pub trait Place: Send + Sync {
    fn read(&self, uri: &str, to: &Path) -> Result<(), String>;
    fn write(&self, uri: &str, from: &Path) -> Result<(), String>;
    /// None when the place does not say.
    fn name(&self, uri: &str) -> Option<String>;
    /// Tells `Originals::written` of what is written into `folder` from now on.
    fn watch(&self, folder: &Path);
    /// Gives up the lasting permission.
    fn release(&self, uri: &str);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum News {
    /// The copy could not go back to the original, which still has what it had.
    NotWritten { name: String, error: String },
    /// Both had changed. The app's copy is `path` now, apart from the original.
    Kept { name: String, path: PathBuf },
    /// The original cannot be read, the app's copy is all there is.
    Unreadable { name: String, error: String },
    /// A document picked for the first time cannot be read.
    NotRead { name: String, error: String },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Failed {
    /// Nothing was written.
    Write(String),
    /// The app's copy was written, the original was not.
    Deliver(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Link {
    uri: String,
    name: String,
    /// The hash of what both places last held, None for a document of an app that did not note it.
    same: Option<String>,
    /// Set before the copy is written until the original has it too.
    unsent: bool,
    /// The hash of what the original last refused, so the same is not tried by itself again and again.
    refused: Option<String>,
}

type Hear = Box<dyn Fn(News) + Send + Sync>;

pub struct Originals {
    root: PathBuf,
    place: Box<dyn Place>,
    hear: Hear,
    turns: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    /// The folders picked since the app started.
    picked: Mutex<HashSet<String>>,
}

fn hash(path: &Path) -> Result<String, String> {
    let mut file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Whether a file like `name` is read or written once. A document can name any other by its path: a picture on a face,
/// a linked document.
fn passes_through(name: &str) -> bool {
    let ext = Path::new(name).extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    IMPORT_EXTS.contains(&ext.as_str()) || ["zip", "pdf", "gcode"].contains(&ext.as_str())
}

/// Whether `part` is the start of `whole`, as a copy cut off by the end of the app leaves it.
fn starts(whole: &Path, part: &Path) -> bool {
    let read = || Some((std::fs::read(whole).ok()?, std::fs::read(part).ok()?));
    read().is_some_and(|(whole, part)| whole.len() > part.len() && whole.starts_with(&part))
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Originals {
    pub fn new(root: PathBuf, place: Box<dyn Place>, hear: Hear) -> Self {
        Self { root, place, hear, turns: Mutex::default(), picked: Mutex::default() }
    }

    fn link_path(&self, folder: &str) -> PathBuf {
        self.root.join(format!("{folder}.json"))
    }

    fn link(&self, folder: &str) -> Option<Link> {
        serde_json::from_slice(&std::fs::read(self.link_path(folder)).ok()?).ok()
    }

    fn store(&self, folder: &str, link: &Link) -> Result<(), String> {
        let path = self.link_path(folder);
        let tmp = path.with_extension("json.tmp");
        let text = serde_json::to_vec(link).map_err(|e| e.to_string())?;
        std::fs::write(&tmp, text)
            .and_then(|()| std::fs::rename(&tmp, &path))
            .map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The folder and name of a file that has an original.
    fn at(&self, path: &Path) -> Option<(String, String)> {
        let dir = path.parent()?;
        if dir.parent()? != self.root {
            return None;
        }
        let folder = dir.file_name()?.to_str()?.to_owned();
        let name = path.file_name()?.to_str()?.to_owned();
        self.link_path(&folder).is_file().then_some((folder, name))
    }

    fn turn(&self, folder: &str) -> Arc<Mutex<()>> {
        lock(&self.turns).entry(folder.to_owned()).or_default().clone()
    }

    /// The app's copy of the original at `uri`, which was just picked. `folder` is the one name this uri always gets.
    pub fn take(&self, folder: &str, uri: &str) -> Option<PathBuf> {
        let turn = self.turn(folder);
        let _turn = lock(&turn);
        lock(&self.picked).insert(folder.to_owned());
        let dir = self.root.join(folder);
        let name = self.place.name(uri);
        let mut link = match self.link(folder) {
            // iOS makes a new bookmark with each pick, and an old one may not open any more.
            Some(link) => Link { uri: uri.to_owned(), ..link },
            None => {
                Link { uri: uri.to_owned(), name: name.clone().unwrap_or_else(|| "document".into()), ..Link::default() }
            }
        };
        // The app adds its extension when the picker's name came back without one.
        if let Some(name) = name.filter(|n| link.name != *n && !link.name.starts_with(&format!("{n}."))) {
            let _ = std::fs::rename(dir.join(&link.name), dir.join(&name));
            link.name = name;
        }
        let copy = dir.join(&link.name);
        let made = std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()));
        if let Err(error) = made.and_then(|()| self.fetch(folder, &mut link)) {
            let (name, kept) = (link.name, copy.is_file());
            (self.hear)(if kept { News::Unreadable { name, error } } else { News::NotRead { name, error } });
            if !kept {
                return None;
            }
        }
        self.place.watch(&dir);
        Some(copy)
    }

    /// Brings the copy at `path` up to its original before it is opened.
    pub fn refresh(&self, path: &Path) {
        let Some((folder, _)) = self.at(path) else { return };
        let turn = self.turn(&folder);
        let _turn = lock(&turn);
        let Some(mut link) = self.link(&folder) else { return };
        if let Err(error) = self.fetch(&folder, &mut link) {
            (self.hear)(News::Unreadable { name: link.name, error });
        }
    }

    fn fetch(&self, folder: &str, link: &mut Link) -> Result<(), String> {
        let copy = self.root.join(folder).join(&link.name);
        let theirs = self.root.join(format!("{folder}.new"));
        let got = self.place.read(&link.uri, &theirs).and_then(|()| hash(&theirs));
        let done = got.and_then(|original| self.settle(folder, link, &copy, &theirs, original));
        let _ = std::fs::remove_file(&theirs);
        done
    }

    fn settle(
        &self,
        folder: &str,
        link: &mut Link,
        copy: &Path,
        theirs: &Path,
        original: String,
    ) -> Result<(), String> {
        if let Ok(ours) = hash(copy) {
            if ours == original {
                link.same = Some(original);
                link.unsent = false;
                return self.store(folder, link);
            }
            let same = link.same.as_ref();
            if same == Some(&original) || link.unsent && starts(copy, theirs) {
                if let Err(error) = self.deliver(folder, link) {
                    (self.hear)(News::NotWritten { name: link.name.clone(), error });
                }
                return Ok(());
            }
            if same != Some(&ours) {
                let path = self.keep(folder, copy)?;
                (self.hear)(News::Kept { name: link.name.clone(), path });
            }
        }
        std::fs::rename(theirs, copy).map_err(|e| format!("{}: {e}", copy.display()))?;
        *link = Link { same: Some(original), unsent: false, refused: None, ..link.clone() };
        self.store(folder, link)
    }

    /// Moves the app's copy to a folder without an original.
    fn keep(&self, folder: &str, copy: &Path) -> Result<PathBuf, String> {
        let stem = copy.file_stem().unwrap_or_default().to_string_lossy();
        let ext = copy.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
        let n = (2..).find(|n| !self.root.join(format!("{folder}-{n}")).exists()).unwrap_or(2);
        let dir = self.root.join(format!("{folder}-{n}"));
        let to = dir.join(format!("{stem} {n}{ext}"));
        std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::rename(copy, &to))
            .map_err(|e| format!("{}: {e}", to.display()))?;
        Ok(to)
    }

    fn deliver(&self, folder: &str, link: &mut Link) -> Result<(), String> {
        let copy = self.root.join(folder).join(&link.name);
        let ours = hash(&copy)?;
        link.unsent = true;
        self.store(folder, link)?;
        if let Err(e) = self.place.write(&link.uri, &copy) {
            link.refused = Some(ours);
            let _ = self.store(folder, link);
            return Err(e);
        }
        *link = Link { same: Some(ours), unsent: false, refused: None, ..link.clone() };
        self.store(folder, link)
    }

    /// Writes the copy at `path` through `write`, then the original.
    fn save(&self, path: &Path, write: impl FnOnce() -> Result<(), String>) -> Result<(), Failed> {
        let Some((folder, name)) = self.at(path) else { return write().map_err(Failed::Write) };
        let turn = self.turn(&folder);
        let _turn = lock(&turn);
        let mut link = self.link(&folder).unwrap_or_default();
        let before = link.clone();
        link.unsent = true;
        self.store(&folder, &link).map_err(Failed::Write)?;
        if let Err(e) = write() {
            let _ = self.store(&folder, &before);
            return Err(Failed::Write(e));
        }
        link.name = name;
        self.deliver(&folder, &mut link).map_err(Failed::Deliver)
    }

    /// A file in a watched folder was written, by an export for one, and goes to its original.
    pub fn written(&self, path: &Path) {
        let Some((folder, name)) = self.at(path) else { return };
        let turn = self.turn(&folder);
        let _turn = lock(&turn);
        let Some(mut link) = self.link(&folder) else { return };
        let rest = name.strip_prefix(&link.name);
        if !rest.is_some_and(|r| r.is_empty() || r.starts_with('.') && !r.contains(".tmp")) {
            return;
        }
        let Ok(ours) = hash(path) else { return };
        if link.same.as_ref() == Some(&ours) || link.refused.as_ref() == Some(&ours) {
            return;
        }
        link.name = name;
        if let Err(error) = self.deliver(&folder, &mut link) {
            (self.hear)(News::NotWritten { name: link.name, error });
        }
    }

    /// Whether the original of `path` is no longer what it was when the app's copy had `base`.
    fn changed(&self, path: &Path, base: Option<&str>) -> bool {
        let Some((folder, _)) = self.at(path) else { return false };
        let turn = self.turn(&folder);
        let _turn = lock(&turn);
        let Some(link) = self.link(&folder) else { return false };
        let theirs = self.root.join(format!("{folder}.new"));
        // An original that cannot be read shows as a failed write.
        let original = self.place.read(&link.uri, &theirs).and_then(|()| hash(&theirs)).ok();
        let cut_off = link.unsent && starts(path, &theirs);
        let _ = std::fs::remove_file(&theirs);
        !cut_off && original.is_some_and(|o| base.or(link.same.as_deref()) != Some(o.as_str()))
    }

    /// Takes over the links an older app kept by themselves, each with its folder, name and uri.
    pub fn adopt(&self, old: Vec<[String; 3]>) {
        for [folder, name, uri] in old {
            if !self.link_path(&folder).exists() && self.root.join(&folder).is_dir() {
                let _ = self.store(&folder, &Link { uri, name, ..Link::default() });
            }
        }
    }

    /// Watches every folder, sends what an ended app left unsent and drops the copies nothing needs: the same as
    /// their original, not in `used`, not picked meanwhile and of a kind that only passes through.
    pub fn resume(&self, used: &[PathBuf]) {
        let Ok(entries) = std::fs::read_dir(&self.root) else { return };
        let names = entries.flatten().filter_map(|e| e.file_name().into_string().ok());
        let folders: Vec<String> = names.filter_map(|n| n.strip_suffix(".json").map(str::to_owned)).collect();
        for folder in folders {
            let turn = self.turn(&folder);
            let _turn = lock(&turn);
            let dir = self.root.join(&folder);
            let Some(mut link) = self.link(&folder) else { continue };
            let copy = dir.join(&link.name);
            if link.unsent {
                if let Err(error) = self.fetch(&folder, &mut link) {
                    (self.hear)(News::NotWritten { name: link.name.clone(), error });
                }
            }
            let spare = !link.unsent
                && passes_through(&link.name)
                && !lock(&self.picked).contains(&folder)
                && !used.iter().any(|u| u.starts_with(&dir))
                && (!copy.exists() || hash(&copy).ok().is_some_and(|h| link.same == Some(h)));
            if spare {
                let _ = std::fs::remove_dir_all(&dir);
                let _ = std::fs::remove_file(self.link_path(&folder));
                self.place.release(&link.uri);
            } else {
                self.place.watch(&dir);
            }
        }
    }
}

static CURRENT: OnceLock<Arc<Originals>> = OnceLock::new();

#[cfg(test)]
thread_local! {
    pub static HERE: std::cell::RefCell<Option<Arc<Originals>>> = const { std::cell::RefCell::new(None) };
}

fn current() -> Option<Arc<Originals>> {
    #[cfg(test)]
    if let Some(here) = HERE.with_borrow(Clone::clone) {
        return Some(here);
    }
    CURRENT.get().cloned()
}

/// Brings the copy at `path` up to its original, nothing for a plain file.
pub fn refresh(path: &Path) {
    if let Some(o) = current() {
        o.refresh(path);
    }
}

/// Runs `write`, which writes `path`, and takes it to the original there is.
pub fn save(path: &Path, write: impl FnOnce() -> Result<(), String>) -> Result<(), Failed> {
    match current() {
        Some(o) => o.save(path, write),
        None => write().map_err(Failed::Write),
    }
}

pub fn changed(path: &Path, base: Option<&str>) -> bool {
    current().is_some_and(|o| o.changed(path, base))
}

/// What the copy at `path` and its original last had in common.
pub fn base(path: &Path) -> Option<String> {
    let o = current()?;
    o.link(&o.at(path)?.0)?.same
}

/// Whether the copy at `path` holds work its original does not have.
pub fn unsent(path: &Path) -> bool {
    current().is_some_and(|o| o.at(path).and_then(|(folder, _)| o.link(&folder)).is_some_and(|l| l.unsent))
}
