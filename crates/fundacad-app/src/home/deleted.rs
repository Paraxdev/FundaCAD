//! The documents deleted from Home. Each is kept whole in a folder of its own in the config folder, until it is
//! restored, deleted forever or a month old. What is in those folders is the list, so nothing can fall out of it.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::thumbs::tmp_path;

pub const KEEP_DAYS: u64 = 30;
const DAY: u64 = 86_400_000;
const FROM: &str = "from.json";

/// What is written beside a deleted document.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct From {
    /// Where the document was.
    pub path: Option<PathBuf>,
    pub opened_at: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Deleted {
    /// The document where it is kept.
    pub file: PathBuf,
    /// Milliseconds since the Unix epoch.
    pub deleted_at: u64,
    pub from: From,
}

pub fn dir() -> Option<PathBuf> {
    crate::settings::user_dir().map(|d| d.join("deleted"))
}

/// Moves the document at `path` into a new folder in `dir`. On an error it is still where it was.
pub fn take(dir: &Path, path: &Path, opened_at: Option<u64>, now: u64) -> io::Result<Deleted> {
    if !fs::metadata(path)?.is_file() {
        return Err(io::ErrorKind::IsADirectory.into());
    }
    let from = From { path: Some(super::thumbs::spelled(path)), opened_at };
    let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    let note = serde_json::to_vec(&from)?;
    fs::create_dir_all(dir)?;
    let mut n = 0;
    let held = loop {
        let held = dir.join(format!("{now}-{n}"));
        match fs::create_dir(&held) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => n += 1,
            made => break made.map(|_| held)?,
        }
    };
    let file = held.join(name);
    if let Err(e) = fs::write(held.join(FROM), note).and_then(|_| carry(path, &file)) {
        let _ = fs::remove_dir_all(&held);
        return Err(e);
    }
    Ok(Deleted { file, deleted_at: now, from })
}

/// Moves `from` to `to`, over what is there, and through a copy between two drives. On an error `from` is still whole
/// and `to` is gone.
fn carry(from: &Path, to: &Path) -> io::Result<()> {
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    let part = tmp_path(to);
    let done = copy(from, &part).and_then(|_| fs::rename(&part, to)).and_then(|_| fs::remove_file(from));
    if done.is_err() {
        let _ = fs::remove_file(&part);
        let _ = fs::remove_file(to);
    }
    done
}

/// A copy that is on the disk once this returns, with the edit time of the original.
fn copy(from: &Path, to: &Path) -> io::Result<()> {
    let mut read = File::open(from)?;
    let mut write = File::create_new(to)?;
    let meta = read.metadata()?;
    if io::copy(&mut read, &mut write)? != meta.len() {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    if let Ok(at) = meta.modified() {
        let _ = write.set_modified(at);
    }
    write.sync_all()?;
    fs::set_permissions(to, meta.permissions())
}

fn since(held: &Path) -> Option<u64> {
    held.file_name()?.to_str()?.split_once('-')?.0.parse().ok()
}

fn held(dir: &Path) -> Vec<(PathBuf, u64)> {
    let read = fs::read_dir(dir).into_iter().flatten().flatten();
    read.filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| Some((e.path(), since(&e.path())?)))
        .collect()
}

/// The deleted documents, the one deleted last first.
pub fn list(dir: &Path) -> Vec<Deleted> {
    let doc = |p: &Path| p.is_file() && p.file_name() != Some(FROM.as_ref()) && p.extension() != Some("tmp".as_ref());
    let mut out: Vec<Deleted> = held(dir)
        .into_iter()
        .filter_map(|(at, deleted_at)| {
            let file = fs::read_dir(&at).ok()?.flatten().map(|e| e.path()).find(|p| doc(p))?;
            let from = fs::read(at.join(FROM)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            Some(Deleted { file, deleted_at, from })
        })
        .collect();
    out.sort_by(|a, b| (b.deleted_at, &a.file).cmp(&(a.deleted_at, &b.file)));
    out
}

/// Puts a document back where it was, under a free name when its own is taken. Its folder is made again when it is
/// gone, and where that fails, as with a drive that is not there, the document goes to `other`.
pub fn restore(d: &Deleted, other: Option<&Path>) -> io::Result<PathBuf> {
    let home = d.from.path.as_deref().and_then(Path::parent);
    let mut to = Err(io::ErrorKind::NotFound.into());
    for folder in home.into_iter().chain(other) {
        to = fs::create_dir_all(folder).and_then(|_| reserve(folder, &d.file)).and_then(|to| {
            carry(&d.file, &to)?;
            Ok(to)
        });
        if to.is_ok() {
            break;
        }
    }
    let to = to?;
    let _ = forget(d);
    Ok(to)
}

/// An empty file in `folder` that holds the name of `file` or the next free one, so nothing there is written over.
fn reserve(folder: &Path, file: &Path) -> io::Result<PathBuf> {
    let part = |s: Option<&std::ffi::OsStr>| s.unwrap_or_default().to_string_lossy().into_owned();
    let stem = part(crate::files::document_stem(file));
    let name = part(file.file_name());
    let ext = &name[stem.len()..];
    let mut to = folder.join(file.file_name().unwrap_or_default());
    for n in 2.. {
        match File::create_new(&to) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => to = folder.join(format!("{stem} ({n}){ext}")),
            // Windows says so for a folder of that name.
            Err(_) if to.is_dir() => to = folder.join(format!("{stem} ({n}){ext}")),
            made => return made.map(|_| to),
        }
    }
    unreachable!()
}

/// Deletes it for good.
pub fn forget(d: &Deleted) -> io::Result<()> {
    d.file.parent().map_or(Ok(()), remove)
}

/// Removes a folder `take` made. One with a folder inside is not as `take` leaves it and stays whole.
fn remove(held: &Path) -> io::Result<()> {
    let files = fs::read_dir(held)?.collect::<io::Result<Vec<_>>>()?;
    for f in &files {
        if f.file_type()?.is_dir() {
            return Err(io::ErrorKind::IsADirectory.into());
        }
    }
    files.iter().try_for_each(|f| fs::remove_file(f.path()))?;
    fs::remove_dir(held)
}

/// Deletes for good what was deleted `KEEP_DAYS` ago.
pub fn sweep(dir: &Path, now: u64) {
    for (at, _) in held(dir).into_iter().filter(|(_, at)| now.saturating_sub(*at) >= KEEP_DAYS * DAY) {
        if let Err(e) = remove(&at) {
            log::warn!("{} could not be deleted: {e}", at.display());
        }
    }
}
