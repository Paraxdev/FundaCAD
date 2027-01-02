//! The project folders the person added to Home, and what one holds. Only the paths are kept, removing a folder
//! from Home leaves it on disk.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::list::{display_name, folder_label, mtime_ms, Entry};
use crate::files::recent::Recent;

pub const KEY: &str = "home.folders";
pub const MAX: usize = 50;
/// A folder view lists at most this many documents.
pub const MAX_LISTED: usize = 2000;
/// How many folder levels below the added folder a listing reaches.
const DEPTH: usize = 4;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeFolder {
    pub path: PathBuf,
    /// Milliseconds since the Unix epoch.
    pub added_at: u64,
}

/// The entries that read as a folder, each path once.
pub fn readable(values: Vec<serde_json::Value>) -> Vec<HomeFolder> {
    let mut out: Vec<HomeFolder> = Vec::new();
    for f in values.into_iter().filter_map(|v| serde_json::from_value::<HomeFolder>(v).ok()) {
        if !f.path.as_os_str().is_empty() && !out.iter().any(|o| same_path(&o.path, &f.path)) {
            out.push(f);
        }
    }
    out
}

/// None when the folder is there already or the list is full.
pub fn added(list: &[HomeFolder], path: &Path, now: u64) -> Option<Vec<HomeFolder>> {
    if list.len() >= MAX || list.iter().any(|f| same_path(&f.path, path)) {
        return None;
    }
    let mut out = list.to_vec();
    out.push(HomeFolder { path: path.to_path_buf(), added_at: now });
    Some(out)
}

pub fn removed(list: &[HomeFolder], path: &Path) -> Vec<HomeFolder> {
    list.iter().filter(|f| !same_path(&f.path, path)).cloned().collect()
}

/// Windows paths ignore case, so "C:\Work" and "c:\work" are one folder there.
pub fn same_path(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

pub fn get() -> Vec<HomeFolder> {
    readable(crate::settings::read(KEY).unwrap_or_default())
}

/// False when it was not added, see `added`.
pub fn add(path: &Path, now: u64) -> bool {
    let Some(list) = added(&get(), path, now) else { return false };
    crate::settings::write(KEY, &list);
    true
}

pub fn remove(path: &Path) {
    crate::settings::write(KEY, &removed(&get(), path));
}

/// The last name in a folder path, the whole path for a drive root.
pub fn folder_name(dir: &Path) -> String {
    dir.file_name().map_or_else(|| dir.display().to_string(), |s| s.to_string_lossy().into())
}

/// A folder's documents, with the open time where the document is also recent.
pub fn folder_entries(files: &[(PathBuf, Option<u64>)], recents: &[Recent]) -> Vec<Entry> {
    files
        .iter()
        .map(|(path, edited)| Entry {
            path: path.clone(),
            name: display_name(path),
            folder: folder_label(path),
            opened_at: recents.iter().find(|r| same_path(&r.path, path)).map(|r| r.opened_at),
            edited_at: *edited,
            missing: false,
        })
        .collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listing {
    pub files: Vec<(PathBuf, Option<u64>)>,
    pub truncated: bool,
}

fn is_doc(path: &Path) -> bool {
    fundacad_format::json_doc::is_text_doc_path(path)
        || path.extension().is_some_and(|e| crate::files::DOC_EXTS.iter().any(|d| e.eq_ignore_ascii_case(d)))
}

/// The documents in `dir` and its subfolders, four levels deep, hidden folders skipped. Errs for a folder that is gone.
pub fn list_folder(dir: &Path) -> std::io::Result<Listing> {
    list_folder_capped(dir, MAX_LISTED)
}

/// Breadth first in name order, so a listing cut at `cap` keeps the shallow documents. Links are not followed.
pub fn list_folder_capped(dir: &Path, cap: usize) -> std::io::Result<Listing> {
    let mut out = Listing::default();
    let mut level = vec![dir.to_path_buf()];
    for depth in 0..=DEPTH {
        let mut next = Vec::new();
        for at in &level {
            let read = match std::fs::read_dir(at) {
                Ok(r) => r,
                Err(e) if depth == 0 => return Err(e),
                Err(_) => continue,
            };
            let mut items: Vec<_> = read.flatten().collect();
            items.sort_by_key(|e| e.file_name());
            for item in items {
                let path = item.path();
                let Ok(kind) = item.file_type() else { continue };
                if kind.is_dir() {
                    let hidden = item.file_name().to_string_lossy().starts_with('.');
                    if !hidden && depth < DEPTH {
                        next.push(path);
                    }
                } else if kind.is_file() && is_doc(&path) {
                    if out.files.len() == cap {
                        out.truncated = true;
                        return Ok(out);
                    }
                    let edited = item.metadata().ok().as_ref().and_then(mtime_ms);
                    out.files.push((path, edited));
                }
            }
        }
        level = next;
    }
    Ok(out)
}
