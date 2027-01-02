//! The snapshots on disk, FundaCAD 1's recovery_* commands. Each running app owns one slot in `<config>/recovery`:
//! `<id>.funda` (written as Save writes, so imported geometry comes back, and with a binary document's bytes when it
//! came from one), `<id>.json` saying where it came from and
//! when, and `<id>.lock`, held locked while the app runs. A slot whose lock is free belongs to an app that is gone.

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use fundacad_client::Doc;
use fundacad_format::fnda::Carried;
use fundacad_format::json_doc::is_binary_doc_path;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Envelope {
    /// Where the document was last saved, None when it never was.
    pub source: Option<PathBuf>,
    #[serde(rename = "savedAt")]
    pub saved_at: u64,
}

/// A snapshot an app that is gone left behind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leftover {
    pub id: String,
    pub doc: PathBuf,
    pub envelope: Envelope,
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn doc_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.funda"))
}

fn meta_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.json"))
}

fn tmp_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}{TMP}"))
}

const TMP: &str = ".tmp.funda";
const META_TMP: &str = ".json.tmp";

fn meta_tmp_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}{META_TMP}"))
}

fn lock_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.lock"))
}

/// This app's slot. Dropping it frees the lock, the snapshot stays until `clear`.
pub struct Own {
    dir: PathBuf,
    id: String,
    _lock: File,
}

impl Own {
    pub fn claim(dir: &Path, id: String) -> Result<Self, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let path = lock_path(dir, &id);
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        lock.try_lock().map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Self { dir: dir.to_path_buf(), id, _lock: lock })
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn clear(&self) {
        remove_snapshot(&self.dir, &self.id);
    }
}

impl Drop for Own {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(lock_path(&self.dir, &self.id));
    }
}

/// Writes a slot's snapshot, the document first, so an envelope always has a whole document beside it. Once `stop`
/// is set the write leaves nothing behind, as the work was given up while it ran. The snapshot before it stays when
/// that may be all that is left of the geometry.
pub fn write_slot(
    dir: &Path,
    id: &str,
    doc: &Doc,
    blob_dir: Option<&Path>,
    carried: &[(Carried, PathBuf)],
    envelope: &Envelope,
    stop: &AtomicBool,
) -> Result<(), String> {
    let tmp = tmp_path(dir, id);
    let binary = !carried.is_empty() || envelope.source.as_deref().is_some_and(is_binary_doc_path);
    let before = Some(doc_path(dir, id)).filter(|p| p.is_file());
    let from: Vec<&Path> = envelope.source.as_deref().into_iter().chain(before.as_deref()).collect();
    crate::files::mending(doc, blob_dir, carried, &from, || {
        let lost = match crate::files::bring_back(doc, blob_dir, carried, &from) {
            Err(names) if before.is_some() => {
                return Err(format!("the geometry of {} could not be read back", names.join(", ")));
            }
            Ok(names) | Err(names) => names,
        };
        if !lost.is_empty() {
            log::warn!("autosaved without the geometry of {}", lost.join(", "));
        }
        crate::files::write_as(&tmp, binary, doc, blob_dir, carried)
    })?;
    if stop.load(Ordering::SeqCst) {
        let _ = std::fs::remove_file(&tmp);
        return Ok(());
    }
    let target = doc_path(dir, id);
    std::fs::rename(&tmp, &target).map_err(|e| format!("{}: {e}", target.display()))?;
    let text = serde_json::to_string(envelope).map_err(|e| e.to_string())?;
    let tmp = meta_tmp_path(dir, id);
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    let meta = meta_path(dir, id);
    std::fs::rename(&tmp, &meta).map_err(|e| format!("{}: {e}", meta.display()))
}

/// The document first, since one by itself is offered as the work of an app that crashed.
fn remove_snapshot(dir: &Path, id: &str) {
    let _ = std::fs::remove_file(doc_path(dir, id));
    let _ = std::fs::remove_file(meta_path(dir, id));
}

/// What `<id>.json` says, or what the document itself tells when its app ended before that was written.
fn envelope_of(dir: &Path, id: &str) -> Option<Envelope> {
    let read = std::fs::read_to_string(meta_path(dir, id)).ok().and_then(|t| serde_json::from_str(&t).ok());
    read.or_else(|| {
        let written = std::fs::metadata(doc_path(dir, id)).ok()?.modified().ok()?;
        let saved_at = written.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64;
        Some(Envelope { source: None, saved_at })
    })
}

/// Whether the app that owns `id` still runs.
fn alive(dir: &Path, id: &str) -> bool {
    let Ok(lock) = OpenOptions::new().write(true).open(lock_path(dir, id)) else { return false };
    lock.try_lock().is_err()
}

/// What apps that are gone left, newest first. `own` is never listed.
pub fn leftovers(dir: &Path, own: Option<&str>) -> Vec<Leftover> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<Leftover> = entries
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let id = name.strip_suffix(".funda").filter(|_| !name.ends_with(TMP))?.to_owned();
            if Some(id.as_str()) == own || alive(dir, &id) {
                return None;
            }
            let doc = doc_path(dir, &id);
            let envelope = envelope_of(dir, &id).filter(|_| doc.is_file())?;
            Some(Leftover { id, doc, envelope })
        })
        .collect();
    out.sort_by(|a, b| b.envelope.saved_at.cmp(&a.envelope.saved_at).then_with(|| a.id.cmp(&b.id)));
    out
}

/// Deletes what apps that are gone left and cannot be recovered: a lock with no snapshot, a half written document,
/// an envelope without its document.
pub fn sweep(dir: &Path, own: Option<&str>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let names: Vec<String> = entries.filter_map(|e| e.ok()?.file_name().into_string().ok()).collect();
    // A document is written to a sibling first, `<id>.tmp.funda.tmp-` and a number, so that name can be left as well.
    let half = |name: &str| name.split_once(TMP).map(|(id, _)| id.to_owned());
    let mut ids: Vec<String> = names
        .iter()
        .filter_map(|name| {
            if let Some(id) = half(name) {
                return Some(id);
            }
            let id = name
                .strip_suffix(META_TMP)
                .or_else(|| name.strip_suffix(".funda"))
                .or_else(|| name.strip_suffix(".json"))
                .or_else(|| name.strip_suffix(".lock"))?;
            Some(id.to_owned())
        })
        .collect();
    ids.sort();
    ids.dedup();
    for id in ids {
        if Some(id.as_str()) == own || alive(dir, &id) {
            continue;
        }
        for name in names.iter().filter(|n| half(n).as_ref() == Some(&id)) {
            let _ = std::fs::remove_file(dir.join(name));
        }
        let _ = std::fs::remove_file(meta_tmp_path(dir, &id));
        if !doc_path(dir, &id).is_file() {
            remove_snapshot(dir, &id);
            let _ = std::fs::remove_file(lock_path(dir, &id));
        }
    }
}

/// Deletes a leftover snapshot, unless its app has come back.
pub fn discard(dir: &Path, id: &str) {
    if alive(dir, id) {
        return;
    }
    remove_snapshot(dir, id);
    let _ = std::fs::remove_file(lock_path(dir, id));
}

/// The recovery question, FundaCAD 1's recovery.ask.
pub fn question(envelope: &Envelope, now_ms: u64) -> String {
    let from = envelope
        .source
        .as_deref()
        .and_then(Path::file_name)
        .map_or_else(|| crate::i18n::t("recovery.unsavedDocument"), |n| n.to_string_lossy().into_owned());
    let age = (now_ms.saturating_sub(envelope.saved_at) as f64 / 60_000.0).round().max(1.0) as u64;
    crate::i18n::tr!("recovery.ask", from = from, age = age)
}
