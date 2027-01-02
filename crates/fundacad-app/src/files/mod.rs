//! The document's file: New, Open, Save and Save As, the unsaved changes guard, the window title and recent files.

#[cfg(test)]
#[path = "binary_document_tests.rs"]
mod binary_document_tests;
#[cfg(test)]
#[path = "body_ids_tests.rs"]
mod body_ids_tests;
#[cfg(test)]
#[path = "damaged_geometry_tests.rs"]
mod damaged_geometry_tests;
pub mod dialog;
pub mod drop;
#[cfg(test)]
#[path = "drop_window_tests.rs"]
mod drop_window_tests;
#[cfg(test)]
#[path = "import_as_new_tests.rs"]
mod import_as_new_tests;
mod inline_geometry;
mod kept_geometry;
#[cfg(test)]
#[path = "open_again_tests.rs"]
mod open_again_tests;
pub(crate) mod open_notice;
#[cfg(test)]
#[path = "original_changes_tests.rs"]
mod original_changes_tests;
#[cfg_attr(not(any(test, target_os = "android")), allow(dead_code))]
pub mod originals;
mod save_lock;
#[cfg(all(test, not(target_os = "android")))]
#[path = "save_lock_tests.rs"]
mod save_lock_tests;
#[cfg(test)]
#[path = "save_target_tests.rs"]
mod save_target_tests;
pub use kept_geometry::{bring_back, hand_out, mending, take_in};
#[cfg(test)]
#[path = "picture_in_file_tests.rs"]
mod picture_in_file_tests;
pub mod recent;
#[cfg(test)]
#[path = "document_file_tests.rs"]
pub(crate) mod tests;
pub mod thumbnail;
#[cfg(test)]
#[path = "thumbnail_tests.rs"]
mod thumbnail_tests;
#[cfg(test)]
#[path = "unsaved_work_tests.rs"]
mod unsaved_work_tests;
#[cfg(test)]
#[path = "waiting_question_tests.rs"]
mod waiting_question_tests;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use fundacad_client::transfer::files::{route_dropped_name, DropAction, IMPORT_EXTS, LEGACY_DOC_EXTS};
use fundacad_client::Doc;
use fundacad_format::container;
use fundacad_format::fnda::Carried;
use fundacad_format::json_doc::{self, is_text_doc_path, BINARY_DOC_EXT, DOC_EXT, TEXT_DOC_EXT};
use fundacad_format::preview::PREVIEW_KEY;
use gpui::*;
use serde_json::{json, Value};

use crate::files::dialog::{file_dialog, may_replace};
use crate::files::originals::News;
use crate::home::thumbs::{stamp as stamp_of, Stamp};
use crate::i18n::{t, tr, Label};
use crate::overlay::{self, Choice, Toast};
use crate::viewport::Viewport;

/// How long a save waits for the picture it puts in the file.
const PICTURE_WAIT: Duration = Duration::from_secs(1);
/// The readable document under its long name, read and saved in place as a .funda is.
const LONG_DOC_EXT: &str = "fundacad";
/// What the Open dialog, a drop, Home's folders and the system's file associations take as a document.
pub const DOC_EXTS: [&str; 6] =
    [DOC_EXT, TEXT_DOC_EXT, LONG_DOC_EXT, BINARY_DOC_EXT, LEGACY_DOC_EXTS[0], LEGACY_DOC_EXTS[1]];
const NOT_SAVABLE: &str = "files.notSavable";

/// The empty document New makes and the app starts with.
pub fn new_document() -> Doc {
    let mut d = Doc::new();
    d.insert("version".into(), json!(fundacad_core::schema::DOCUMENT_VERSION));
    d.insert("parameters".into(), json!({}));
    d.insert("paramDefs".into(), json!({}));
    d.insert("features".into(), json!([]));
    d.insert("bodyIds".into(), json!({}));
    d
}

pub(crate) fn document_stem(path: &Path) -> Option<&std::ffi::OsStr> {
    let stem = path.file_stem()?;
    if is_text_doc_path(path) {
        Path::new(stem).file_stem()
    } else {
        Some(stem)
    }
}

/// The name a document shows, its file's without the extension.
pub fn shown_name(path: Option<&Path>) -> SharedString {
    path.and_then(document_stem)
        .map_or_else(|| t("document.untitled").into(), |s| s.to_string_lossy().to_string().into())
}

pub fn window_title(name: &str, dirty: bool) -> String {
    format!("{name}{}, FundaCAD 2", if dirty { "*" } else { "" })
}

/// Writes `doc` in the destination format, with the imported geometry it uses
/// that `blob_dir` holds.
#[cfg(test)]
pub fn write(path: &Path, doc: &Doc, blob_dir: Option<&Path>) -> Result<(), String> {
    write_as(path, container::binary_for_save(path), doc, blob_dir, &[])
}

/// As a binary document `carried` is written back too, a readable one has no place for it.
pub fn write_as(
    path: &Path,
    binary: bool,
    doc: &Doc,
    blob_dir: Option<&Path>,
    carried: &[(Carried, PathBuf)],
) -> Result<(), String> {
    write_pictured(path, binary, doc, blob_dir, carried, None)
}

/// `write_as` with the JPEG of the model that Home and the file managers show for the file.
pub fn write_pictured(
    path: &Path,
    binary: bool,
    doc: &Doc,
    blob_dir: Option<&Path>,
    carried: &[(Carried, PathBuf)],
    picture: Option<&[u8]>,
) -> Result<(), String> {
    let mut doc = doc.clone();
    doc.remove(json_doc::EMBEDDED_GEOMETRY_KEY);
    doc.shift_remove(PREVIEW_KEY);
    let current = fundacad_core::schema::DOCUMENT_VERSION;
    if doc.get("version").and_then(Value::as_u64).is_some_and(|v| v > u64::from(current)) {
        doc.insert("version".into(), json!(current));
    }
    let blobs = blob_dir.map(|dir| geometry_in(&doc, dir)).unwrap_or_default();
    if blobs.values().any(|p| is_packed_mesh(p)) {
        doc.insert("version".into(), json!(fundacad_core::schema::PACKED_MESH_VERSION));
    }
    let text = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
    if binary {
        container::write_container(path, &text, &blobs, &BTreeMap::new(), carried, picture, "FundaCAD 2").map(|_| ())
    } else {
        json_doc::write_json_document(path, &text, &blobs, picture)
    }
}

fn is_packed_mesh(blob: &Path) -> bool {
    use std::io::Read;
    let magic = fundacad_core::schema::PACKED_MESH_MAGIC;
    let mut head = Vec::new();
    let read = std::fs::File::open(blob).and_then(|f| f.take(magic.len() as u64).read_to_end(&mut head));
    read.is_ok() && head == magic
}

/// Every geometry hash the document names that has a blob in `dir`.
fn geometry_in(doc: &Doc, dir: &Path) -> BTreeMap<String, PathBuf> {
    fn walk(v: &Value, dir: &Path, out: &mut BTreeMap<String, PathBuf>) {
        match v {
            Value::String(s) if is_hash(s) => {
                let blob = dir.join(format!("{s}.bbrep"));
                if blob.is_file() {
                    out.insert(s.clone(), blob);
                }
            }
            Value::Array(a) => a.iter().for_each(|v| walk(v, dir, out)),
            Value::Object(o) => o.values().for_each(|v| walk(v, dir, out)),
            _ => {}
        }
    }
    let mut out = BTreeMap::new();
    doc.values().for_each(|v| walk(v, dir, &mut out));
    // A version keeps its features and its settings as JSON text.
    let objects = doc.get("versions").and_then(|v| v.get("objects")).and_then(Value::as_object);
    for text in objects.into_iter().flat_map(|o| o.values()).filter_map(Value::as_str) {
        for hash in text.split('"').filter(|s| is_hash(s) && !out.contains_key(*s)).collect::<Vec<_>>() {
            let blob = dir.join(format!("{hash}.bbrep"));
            if blob.is_file() {
                out.insert(hash.to_string(), blob);
            }
        }
    }
    out
}

fn is_hash(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// A save goes to the file as it is when it is a document of today, an older one or an STL is saved as a new .funda.
pub fn saves_in_place(path: Option<&Path>) -> bool {
    path.is_some_and(is_text_doc_path)
        || path
            .and_then(Path::extension)
            .is_some_and(|e| [DOC_EXT, LONG_DOC_EXT, BINARY_DOC_EXT].iter().any(|ours| e.eq_ignore_ascii_case(ours)))
}

/// Where Save As opens: the document's own folder, else the Home folder it was started from.
pub fn save_dir(path: Option<&Path>, folder: Option<&Path>) -> Option<PathBuf> {
    path.and_then(Path::parent).filter(|d| !d.as_os_str().is_empty()).or(folder).map(Path::to_path_buf)
}

/// `path` with the extension `ext`, kept when it has one a save writes already.
pub fn with_doc_ext(path: PathBuf, ext: &str) -> PathBuf {
    if saves_in_place(Some(&path)) {
        path
    } else {
        let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
        name.push(format!(".{ext}"));
        path.with_file_name(name)
    }
}

/// The paths on the command line, opened when the window is up.
struct Startup(Vec<PathBuf>);

impl Global for Startup {}

pub fn set_startup(cx: &mut App, paths: Vec<PathBuf>) {
    cx.set_global(Startup(paths));
}

/// The files a launch with `args` (argv[0] first) names, its switches left out.
pub fn startup_paths(args: Vec<std::ffi::OsString>) -> Vec<PathBuf> {
    args.into_iter().skip(1).filter(|a| !a.to_string_lossy().starts_with('-')).map(PathBuf::from).collect()
}

/// The window's Files, for rows built away from it, as the recent files menu.
struct Current(WeakEntity<Files>);

impl Global for Current {}

pub fn set_current(cx: &mut App, files: &Entity<Files>) {
    cx.set_global(Current(files.downgrade()));
}

pub fn current(cx: &App) -> Option<Entity<Files>> {
    cx.try_global::<Current>()?.0.upgrade()
}

pub(crate) fn same_document(a: &Path, b: &Path) -> bool {
    use crate::home::thumbs::spelled;
    let (a, b) = (spelled(a), spelled(b));
    if a == b {
        return true;
    }
    // A Windows directory can hold two files differing only in case.
    cfg!(windows)
        && crate::home::folders::same_path(&a, &b)
        && a.canonicalize().is_ok_and(|at| b.canonicalize().is_ok_and(|other| at == other))
}

pub fn open_recent_path(path: PathBuf, window: &mut Window, cx: &mut App) {
    if let Some(files) = current(cx) {
        open_recent(files, path, window, cx);
    }
}

/// Whether what is shown differs from what was last read or written. An STL is never dirty, it cannot be saved.
pub fn is_dirty(doc: Option<&Doc>, saved: Option<&Doc>) -> bool {
    match (doc, saved) {
        (Some(doc), Some(saved)) => !fundacad_core::body_ids::same_but_map(doc, saved),
        (Some(_), None) => true,
        (None, _) => false,
    }
}

/// What the close question's answer asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Close {
    Save,
    Discard,
    Stay,
}

pub struct Files {
    viewport: Entity<Viewport>,
    path: Option<PathBuf>,
    binary: bool,
    saved_stamp: Option<crate::home::thumbs::Stamp>,
    /// Undo can bring the owner of the last save back into the window.
    saved_replacement: Option<String>,
    detached: bool,
    /// What the original behind `path` had when this was read from it or last written to it.
    base: Option<String>,
    /// The file at `path` as this app read or wrote it last.
    seen: Seen,
    /// The document as last read or written, None while what is shown is not a FundaCAD document.
    saved: Option<Doc>,
    dirty: bool,
    /// The window may close without asking, the person has answered already.
    closing: bool,
    /// The question before closing is open.
    close_asked: bool,
    title: String,
    /// The viewport's change count `dirty` was worked out at, None when it must be worked out again.
    checked: Option<u64>,
    /// A file opened with no Home picture, which gets one once its first build is on screen, still unchanged, with
    /// the stamp it had on disk when it was opened.
    unpictured: Option<(PathBuf, Option<crate::home::thumbs::Stamp>)>,
    /// The Home folder a new document was started from, where its first Save As opens.
    save_folder: Option<PathBuf>,
    /// The name a copy opened at a version goes by until it is saved.
    copy_name: Option<SharedString>,
    /// The file at `path` was written without the sections only a binary one keeps, as the person was told.
    left_out: bool,
    /// Steps of the document that are not built here, as the title bar counts them.
    missing: usize,
    /// Open while a save is on its way to the disk.
    writing: Option<async_channel::Receiver<()>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Seen {
    Missing,
    Content(String),
    Unreadable(Stamp),
}

impl Seen {
    fn at(path: &Path) -> Self {
        let Some(stamp) = stamp_of(path) else { return Self::Missing };
        container::hash_file(path).map_or(Self::Unreadable(stamp), Self::Content)
    }
}

enum Attempt {
    Changed(Seen),
    Written(Result<Wrote, originals::Failed>),
}

/// A save to be made off the UI thread.
struct Write {
    path: PathBuf,
    seen: Seen,
    binary: bool,
    original_stamp: Option<crate::home::thumbs::Stamp>,
    doc: Doc,
    picture: Option<crate::viewport::Picture>,
    blob_dir: Option<PathBuf>,
    carried: Vec<(Carried, PathBuf)>,
    /// The file the document came from, which still holds geometry the app's own folder lost.
    from: Option<PathBuf>,
    opened: (u64, Option<String>),
}

struct Wrote {
    taken: Option<crate::home::thumbs::Stamp>,
    jpeg: Option<Vec<u8>>,
    /// The names of what was saved without its geometry.
    lost: Vec<String>,
}

impl Write {
    fn run(&mut self) -> Attempt {
        let jpeg = self.picture.take().and_then(|p| crate::home::thumbs::jpeg(p, PICTURE_WAIT)).or_else(|| {
            let from = self.from.as_deref()?;
            if from == self.path || self.original_stamp? != crate::home::thumbs::stamp(from)? {
                return None;
            }
            fundacad_format::preview::read(&mut std::fs::File::open(from).ok()?)
        });
        let guard = save_lock::acquire(&self.path);
        let now = Seen::at(&self.path);
        if guard.is_err() || now != Seen::Missing && now != self.seen {
            return Attempt::Changed(now);
        }
        let wrote = self.save(jpeg);
        if matches!(wrote, Ok(_) | Err(originals::Failed::Deliver(_))) {
            self.seen = Seen::at(&self.path);
        }
        Attempt::Written(wrote)
    }

    fn save(&self, jpeg: Option<Vec<u8>>) -> Result<Wrote, originals::Failed> {
        let blobs = self.blob_dir.as_deref();
        let from = self.from.as_deref();
        let over = from.is_some_and(|f| same_document(f, &self.path));
        let mut lost = Vec::new();
        originals::save(&self.path, || {
            if !container::keeps_versions(&self.path, self.doc.get(crate::home::versions::REPO), over) {
                return Err(t("files.versionsConflict"));
            }
            lost = mending(&self.doc, blobs, &self.carried, from.as_slice(), || {
                let lost = match bring_back(&self.doc, blobs, &self.carried, from.as_slice()) {
                    Err(names) if over => return Err(tr!("files.geometryUnread", names = names.join(", "))),
                    Ok(names) | Err(names) => names,
                };
                write_pictured(&self.path, self.binary, &self.doc, blobs, &self.carried, jpeg.as_deref()).map(|()| lost)
            })?;
            Ok(())
        })?;
        Ok(Wrote { taken: crate::home::thumbs::stamp(&self.path), jpeg, lost })
    }
}

impl Files {
    pub fn viewport(&self) -> &Entity<Viewport> {
        &self.viewport
    }

    pub fn new(viewport: Entity<Viewport>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_in(&viewport, window, |this, _, window, cx| this.refresh(window, cx)).detach();
        cx.observe_global::<crate::plugins::Host>(|this, cx| this.count_missing(cx)).detach();
        Self {
            viewport,
            path: None,
            binary: true,
            saved_stamp: None,
            saved_replacement: None,
            detached: false,
            base: None,
            seen: Seen::Missing,
            saved: None,
            dirty: false,
            closing: false,
            close_asked: false,
            title: String::new(),
            checked: None,
            unpictured: None,
            save_folder: None,
            copy_name: None,
            left_out: false,
            missing: 0,
            writing: None,
        }
    }

    pub fn name(&self) -> SharedString {
        if self.detached {
            return shown_name(None);
        }
        match (&self.path, &self.copy_name) {
            (None, Some(name)) => name.clone(),
            _ => shown_name(self.path.as_deref()),
        }
    }

    /// The open document is the file at `path`, however its slashes are spelled.
    pub fn is_at(&self, path: &Path) -> bool {
        self.path().is_some_and(|p| same_document(p, path))
    }

    /// The open document's versions, read live since it may hold ones its file does not, None for another file.
    pub fn live_versions(&self, path: &Path, cx: &App) -> Option<crate::home::versions::Summary> {
        self.is_at(path).then(|| self.viewport.read(cx).doc().map(crate::home::versions::live_summary)).flatten()
    }

    /// There is work that is not on disk, or not yet.
    pub fn dirty(&self) -> bool {
        self.dirty || self.writing()
    }

    fn writing(&self) -> bool {
        self.writing.as_ref().is_some_and(|w| !w.is_closed())
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref().filter(|_| !self.detached)
    }

    /// The folder a document not yet saved is meant for.
    pub fn save_folder(&self) -> Option<&Path> {
        self.save_folder.as_deref()
    }

    fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let viewport = self.viewport.read(cx);
        let changes = viewport.changes();
        self.detached = viewport.replacement() != self.saved_replacement.as_deref();
        let dirty = if self.checked == Some(changes) {
            self.dirty
        } else {
            self.checked = Some(changes);
            let doc = viewport.doc_for_save();
            let dirty = self.detached
                || (is_dirty(doc.as_deref(), self.saved.as_ref())
                    && !self.saved.as_ref().zip(doc.as_deref()).is_some_and(|(s, d)| viewport.faces_moved_only(d, s)));
            drop(doc);
            self.count_missing(cx);
            dirty
        };
        let title = window_title(&self.name(), dirty);
        if dirty != self.dirty || title != self.title {
            self.dirty = dirty;
            window.set_window_title(&title);
            self.title = title;
            cx.notify();
        }
        if self.unpictured.as_ref().is_some_and(|(p, _)| dirty || self.path.as_ref() != Some(p)) {
            self.unpictured = None;
        }
        let ready = |v: &Viewport| v.shows_model() && !v.realtime_preparing();
        if self.unpictured.is_some() && ready(self.viewport.read(cx)) {
            let (path, taken) = self.unpictured.take().expect("checked above");
            if crate::home::thumbs::dir().is_some_and(|d| !crate::home::thumbs::has(&d, &path)) {
                self.take_picture(path, taken, None, cx);
            }
        }
    }

    /// Stores Home's picture of what is shown for the file at `path` as it was on disk at `taken`, off the UI thread:
    /// `jpeg`, or one drawn now.
    fn take_picture(
        &mut self,
        path: PathBuf,
        taken: Option<crate::home::thumbs::Stamp>,
        jpeg: Option<Vec<u8>>,
        cx: &mut Context<Self>,
    ) {
        use crate::home::thumbs::Shot;
        let Some(taken) = taken else { return };
        let path = crate::home::thumbs::spelled(&path);
        let drawn = |cx: &mut Context<Self>| self.viewport.update(cx, |v, _| v.thumbnail()).map(Shot::Queued);
        let Some(shot) = jpeg.map(Shot::Jpeg).or_else(|| drawn(cx)) else { return };
        cx.spawn(async move |_, cx| {
            let at = path.clone();
            let store = async move { crate::home::thumbs::store(&at, taken, shot) };
            match cx.background_executor().spawn_with_priority(gpui::Priority::Low, store).await {
                Ok(()) => cx.update(|cx| crate::home::picture_stored(cx, &path)),
                Err(e) => log::warn!("the Home picture of {} was not stored: {e}", path.display()),
            }
        })
        .detach();
    }

    /// The document shown now is the one on disk at `path`.
    fn mark_saved(&mut self, path: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        self.viewport.update(cx, |v, _| v.faces_saved());
        let saved = self.viewport.read(cx).doc_for_save().map(|d| d.into_owned());
        self.binary = path.as_deref().is_none_or(container::looks_like_container);
        self.saved_stamp = path.as_deref().and_then(crate::home::thumbs::stamp);
        self.now_on_disk(path, saved, window, cx);
    }

    fn now_on_disk(&mut self, path: Option<PathBuf>, saved: Option<Doc>, window: &mut Window, cx: &mut Context<Self>) {
        self.saved_replacement = self.viewport.read(cx).replacement().map(str::to_owned);
        self.saved = saved;
        self.base = path.as_deref().and_then(originals::base);
        self.path = path;
        self.checked = None;
        self.unpictured = None;
        self.save_folder = None;
        self.copy_name = None;
        self.left_out = false;
        self.refresh(window, cx);
    }

    fn open_now(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match self.viewport.update(cx, |v, cx| v.open(path, cx)) {
            Ok(()) => {
                recent::note(cx, path);
                crate::diag::trail::file("opened", path);
                self.mark_saved(Some(path.to_path_buf()), window, cx);
                self.seen = self
                    .viewport
                    .read(cx)
                    .read_beside()
                    .and_then(|r| r.hash.clone())
                    .map_or(Seen::Missing, Seen::Content);
                if originals::unsent(path) {
                    self.saved = None;
                    self.checked = None;
                    self.refresh(window, cx);
                }
                self.unpictured = Some((path.to_path_buf(), self.saved_stamp));
                self.say_missing(cx);
                self.say_damage(path, cx);
                self.store_inline_geometry(cx);
                true
            }
            Err(e) => {
                let toast = match e == crate::engine::too_new(path) {
                    true => Toast::error(e).lasting(Duration::from_secs(60)),
                    false => Toast::error(tr!("files.openFailed", name = drop::file_name(path), error = e)),
                };
                overlay::toast(cx, toast);
                false
            }
        }
    }

    fn say_missing(&self, cx: &mut Context<Self>) {
        if let Some(doc) = self.viewport.read(cx).doc().cloned() {
            open_notice::say(&doc, cx);
        }
    }

    fn say_damage(&self, path: &Path, cx: &mut Context<Self>) {
        let Some((repaired, dropped)) = self.viewport.read(cx).read_beside().map(|r| (r.repaired, r.dropped)) else {
            return;
        };
        let name = drop::file_name(path);
        if repaired {
            overlay::toast(cx, Toast::warning(tr!("files.repaired", name = name.as_str())));
        }
        if dropped > 0 {
            overlay::toast(cx, Toast::warning(tr!("files.droppedSections", name = name.as_str(), n = dropped)));
        }
    }

    fn binary_at(&self, path: &Path) -> bool {
        if self.is_at(path) {
            self.binary
        } else {
            container::binary_for_save(path)
        }
    }

    /// The names of the sections a save at `path` leaves out and the person was not told of yet.
    fn leaves_out(&self, path: &Path, cx: &App) -> Vec<String> {
        if self.binary_at(path) || (self.left_out && self.is_at(path)) {
            return Vec::new();
        }
        let read = self.viewport.read(cx).read_beside();
        read.map(|r| r.carried.iter().map(|(c, _)| c.name.clone()).collect()).unwrap_or_default()
    }

    /// Shows the document at `path` as untitled work that is not saved anywhere, as a recovered snapshot is.
    pub fn open_unsaved(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match self.viewport.update(cx, |v, cx| v.open(path, cx)) {
            Ok(()) => {
                self.now_on_disk(None, None, window, cx);
                self.say_missing(cx);
                self.store_inline_geometry(cx);
                true
            }
            Err(e) => {
                overlay::toast(cx, Toast::error(tr!("files.recoverFailed", error = e)));
                false
            }
        }
    }

    /// Brings version `id` back into the open document as one undo step, the file unchanged until Save.
    fn restore_version(&mut self, id: &str, copy: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        use crate::home::versions;
        let message = self.viewport.read(cx).doc().map(|d| versions::message_of(d, id)).unwrap_or_default();
        let shown = if message.trim().is_empty() { t("home.versions.untitled") } else { message.clone() };
        let label = tr!("home.versions.restoreLabel", version = &shown);
        let at = id.to_string();
        match self.viewport.update(cx, |v, cx| v.edit_step(None, Some(label), move |d| versions::restore(d, &at), cx)) {
            Ok(_) => {
                if copy {
                    let name = self.path().map(|p| versions::copy_name(p, &message));
                    let shown = self.viewport.read(cx).doc_for_save().map(|d| d.into_owned());
                    self.become_copy(name, shown, window, cx);
                }
                true
            }
            Err(e) => {
                overlay::toast(cx, Toast::error(tr!("versions.toast.restoreFailed", name = &shown, detail = e)));
                false
            }
        }
    }

    /// What is shown becomes an unsaved copy called `name`, as clean as a fresh template, so Save asks where and
    /// the original stays as it is.
    fn become_copy(&mut self, name: Option<String>, shown: Option<Doc>, window: &mut Window, cx: &mut Context<Self>) {
        self.save_folder = self.path().and_then(Path::parent).map(Path::to_path_buf);
        self.saved_replacement = self.viewport.read(cx).replacement().map(str::to_owned);
        self.path = None;
        self.saved = shown;
        self.checked = None;
        self.unpictured = None;
        self.copy_name = name.map(Into::into);
        self.refresh(window, cx);
    }

    /// Moves the open document onto branch `name`, kept as it is when it is on that branch already, since what it
    /// holds may be newer than the branch's last version.
    fn switch_branch(&mut self, name: &str, cx: &mut Context<Self>) -> bool {
        use crate::home::versions;
        let Some(doc) = self.viewport.read(cx).doc() else { return false };
        if versions::current_branch(doc) == name {
            return true;
        }
        let to = name.to_string();
        self.onto_branch(name, move |d| versions::switch_branch(d, &to), cx)
    }

    fn onto_branch(
        &mut self,
        name: &str,
        f: impl Fn(&mut Doc) -> Result<(), String> + Send + Sync + 'static,
        cx: &mut Context<Self>,
    ) -> bool {
        let label = tr!("versions.toast.onBranch", name = name);
        match self.viewport.update(cx, |v, cx| v.edit_step(None, Some(label), f, cx)) {
            Ok(_) => true,
            Err(e) => {
                log::warn!("could not switch to branch {name}: {e}");
                overlay::toast(cx, Toast::error(t("versions.toast.branchFailed")));
                false
            }
        }
    }

    /// Keeps what is open as a new version. An undo leaves it, FundaCAD 1's `saveVersion`.
    pub fn save_version(&mut self, message: &str, cx: &mut Context<Self>) -> bool {
        use crate::home::versions;
        if self.held(cx) {
            return false;
        }
        let v = self.viewport.read(cx);
        if v.doc().and_then(versions::changes_since).is_some_and(|d| d.count() == 0) {
            overlay::toast(cx, Toast::info(t("versions.toast.nothing")));
            return false;
        }
        let (message, now) = (message.to_string(), crate::recovery::store::now_ms());
        let saved = self
            .viewport
            .update(cx, |v, cx| v.edit_unstepped(move |d| versions::commit(d, &message, now).map(|_| ()), cx));
        if let Err(e) = &saved {
            overlay::toast(cx, Toast::error(e.clone()));
        }
        saved.is_ok()
    }

    /// Starts branch `name` at version `from` and goes there, one undo step.
    pub fn start_branch(&mut self, name: &str, from: &str, cx: &mut Context<Self>) -> bool {
        if self.held(cx) {
            return false;
        }
        let (branch, from) = (name.to_string(), from.to_string());
        self.onto_branch(name, move |d| crate::home::versions::start_branch(d, &branch, &from), cx)
    }

    /// `switch_branch` from the open document's own list.
    pub fn pick_branch(&mut self, name: &str, cx: &mut Context<Self>) {
        if !self.held(cx) {
            self.switch_branch(name, cx);
        }
    }

    /// Says so and is true while a sketch or a tool is at work on the document.
    fn held(&self, cx: &mut Context<Self>) -> bool {
        let v = self.viewport.read(cx);
        let held = v.busy() || v.editing_step().is_some();
        if held {
            overlay::toast(cx, Toast::warning(t("document.version.finishFirst")));
        }
        held
    }

    fn new_now(&mut self, folder: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.new_with(new_document(), folder, window, cx)
    }

    fn new_with(&mut self, doc: Doc, folder: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match self.viewport.update(cx, |v, cx| v.open_doc(doc, cx)) {
            Ok(()) => {
                self.mark_saved(None, window, cx);
                self.save_folder = folder;
                true
            }
            Err(e) => {
                overlay::toast(cx, Toast::error(tr!("files.newFailed", error = e)));
                false
            }
        }
    }

    /// Shows a new document whose session was started beside the open one, once it has something to hold.
    pub fn show_new(&mut self, waiting: crate::engine::Waiting, window: &mut Window, cx: &mut Context<Self>) {
        self.viewport.update(cx, |v, cx| v.open_waiting(waiting, cx));
        self.mark_saved(None, window, cx);
        opened(true, cx);
    }

    fn start_write(
        &mut self,
        path: PathBuf,
        approved: Option<Seen>,
        cx: &mut Context<Self>,
    ) -> Option<(Write, async_channel::Sender<()>)> {
        let picture = self.viewport.update(cx, |v, _| v.picture_for_file());
        let viewport = self.viewport.read(cx);
        let Some(doc) = viewport.doc_for_save().map(|d| d.into_owned()) else {
            overlay::toast(cx, Toast::warning(t(NOT_SAVABLE)));
            return None;
        };
        let write = Write {
            binary: self.binary_at(&path),
            original_stamp: self.saved_stamp.filter(|_| !is_dirty(Some(&doc), self.saved.as_ref())),
            path,
            seen: approved.unwrap_or_else(|| self.seen.clone()),
            doc,
            picture,
            blob_dir: viewport.blob_dir().map(Path::to_path_buf),
            carried: viewport.read_beside().map(|r| r.carried.clone()).unwrap_or_default(),
            from: self.path().map(Path::to_path_buf),
            opened: viewport.document_identity(),
        };
        let (ends, writing) = async_channel::bounded(1);
        self.writing = Some(writing);
        Some((write, ends))
    }

    /// Takes over what a save wrote, which the document may have been edited past by now.
    fn end_write(
        &mut self,
        write: Write,
        attempt: Attempt,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<bool, Seen> {
        self.writing = None;
        cx.notify();
        let wrote = match attempt {
            Attempt::Changed(now) => return Err(now),
            Attempt::Written(wrote) => wrote,
        };
        let Write { path, binary, doc, carried, opened, seen, .. } = write;
        let Wrote { taken, jpeg, lost } = match wrote {
            Ok(wrote) => wrote,
            Err(originals::Failed::Deliver(error)) => {
                recent::note(cx, &path);
                if self.is_at(&path) {
                    self.seen = seen;
                }
                hear(News::NotWritten { name: drop::file_name(&path), error }, cx);
                return Ok(false);
            }
            Err(originals::Failed::Write(e)) => {
                overlay::toast(cx, Toast::error(tr!("files.saveFailed", path = path.display().to_string(), error = e)));
                return Ok(false);
            }
        };
        if !lost.is_empty() {
            let line = tr!("files.savedWithoutGeometry", names = lost.join(", "));
            overlay::toast(cx, Toast::warning(line).lasting(Duration::from_secs(60)));
        }
        recent::note(cx, &path);
        crate::diag::trail::file("saved", &path);
        if self.viewport.read(cx).document_identity() != opened {
            return Ok(true);
        }
        self.seen = seen;
        self.viewport.update(cx, |v, _| {
            if v.doc_for_save().is_some_and(|d| *d == doc) {
                v.faces_saved();
            }
        });
        self.take_picture(path.clone(), taken, jpeg, cx);
        self.binary = binary;
        self.saved_stamp = taken;
        let left_out = !binary && !carried.is_empty();
        self.now_on_disk(Some(path), Some(doc), window, cx);
        self.left_out = left_out;
        Ok(true)
    }
}

/// Tells the person what became of an original and the copy the app works on.
pub fn hear(news: News, cx: &mut App) {
    let toast = match news {
        News::NotWritten { name, error } => Toast::error(tr!("files.original.notWritten", name = name, error = error)),
        News::Kept { name, path } => {
            recent::note(cx, &path);
            let copy = drop::file_name(&path);
            Toast::warning(tr!("files.original.kept", name = name, copy = copy)).lasting(Duration::from_secs(60))
        }
        News::Unreadable { name, error } => {
            Toast::warning(tr!("files.original.unreadable", name = name, error = error))
        }
        News::NotRead { name, error } => Toast::error(tr!("files.openFailed", name = name, error = error)),
    };
    overlay::toast(cx, toast);
}

fn imports(path: &Path) -> bool {
    route_dropped_name(&path.to_string_lossy()) == DropAction::Import
}

/// Opens the command line's document, or an empty untitled one, which mesh and CAD files are imported into. More files
/// go where a drop would put them.
pub fn start(files: &Entity<Files>, window: &mut Window, cx: &mut App) {
    let paths = cx.try_global::<Startup>().map(|s| s.0.clone()).unwrap_or_default();
    let mut plan = drop::plan(&paths);
    let open = plan.open.take();
    // Alone, a file of any other name is tried as a document, which says why it is none.
    let open = open.or_else(|| paths.first().filter(|p| paths.len() == 1 && !imports(p)).cloned());
    let read = files.update(cx, |f, cx| {
        let read = open.as_ref().map(|p| f.open_now(p, window, cx));
        if read != Some(true) {
            f.new_now(None, window, cx);
        }
        read
    });
    // What came with a document that did not open was meant for it.
    if read != Some(false) && (paths.len() > 1 || !plan.imports.is_empty()) {
        drop::land(plan, window, cx);
    }
}

/// Any New or Open the person asked for closes Home, once it went through, as in FC1.
fn opened(done: bool, cx: &mut App) {
    if done {
        crate::home::set(cx, false);
    }
}

/// Waits for a save on its way to the disk, which reads the geometry of the document that is open now.
async fn written(files: &Entity<Files>, cx: &mut AsyncWindowContext) {
    while let Ok(Some(writing)) = cx.update(|_, cx| files.read(cx).writing.clone().filter(|w| !w.is_closed())) {
        let _ = writing.recv().await;
    }
}

async fn write_now(
    files: &Entity<Files>,
    path: PathBuf,
    seen: Option<Seen>,
    cx: &mut AsyncWindowContext,
) -> Result<bool, Seen> {
    let _ = cx.update(|_, cx| crate::shell::stress::settle(cx));
    let Ok(Some((write, ends))) = cx.update(|_, cx| files.update(cx, |f, cx| f.start_write(path, seen, cx))) else {
        return Ok(false);
    };
    let (write, wrote) = cx
        .background_spawn(async move {
            let mut write = write;
            let wrote = write.run();
            (write, wrote)
        })
        .await;
    let ok = cx.update(|window, cx| files.update(cx, |f, cx| f.end_write(write, wrote, window, cx)));
    drop(ends);
    ok.unwrap_or(Ok(false))
}

/// The document open now and the count of its changes.
pub(crate) fn work(files: &Entity<Files>, cx: &App) -> (u64, u64) {
    let viewport = files.read(cx).viewport.read(cx);
    (viewport.opened(), viewport.changes())
}

/// Whether the open document may still go after a wait that followed the question. Work done since it was `agreed`
/// is asked about again.
pub(crate) async fn may_still_go(
    files: &Entity<Files>,
    agreed: Option<(u64, u64)>,
    question: String,
    cx: &mut AsyncWindowContext,
) -> bool {
    written(files, cx).await;
    let _ = cx.update(|_, cx| crate::shell::stress::settle(cx));
    cx.update(|_, cx| work(files, cx)).ok() == agreed || may_discard(files, question, cx).await
}

pub(crate) async fn may_discard(files: &Entity<Files>, question: String, cx: &mut AsyncWindowContext) -> bool {
    written(files, cx).await;
    let _ = cx.update(|_, cx| crate::shell::stress::settle(cx));
    let dirty = cx.update(|_, cx| files.read(cx).dirty).unwrap_or(false);
    ask_discard(dirty, question, Some(files), cx).await
}

/// Asks before unsaved changes are lost. True when the work may go.
pub(crate) async fn ask_discard(
    dirty: bool,
    question: String,
    files: Option<&Entity<Files>>,
    cx: &mut AsyncWindowContext,
) -> bool {
    if !dirty {
        return true;
    }
    let choices = vec![
        Choice::danger(t("document.discard.label")).icon("trash").hint(t("document.discard.hint")),
        Choice::plain(t("common.cancel")),
    ];
    let asked = cx.update(|window, cx| match files {
        Some(files) => overlay::confirm_while(window, cx, question, choices, files, Files::dirty, 0),
        None => overlay::confirm(window, cx, question, choices),
    });
    let Ok(answer) = asked else { return false };
    answer.recv().await.ok().flatten() == Some(0)
}

pub fn new(files: Entity<Files>, window: &mut Window, cx: &mut App) {
    let folder = crate::home::shown_folder(cx);
    window
        .spawn(cx, async move |cx| {
            if may_discard(&files, t("document.discard.newDocument"), cx).await {
                let _ = cx.update(|window, cx| opened(files.update(cx, |f, cx| f.new_now(folder, window, cx)), cx));
            }
        })
        .detach();
}

/// New, starting from `doc` instead of an empty document, as Home's examples do.
pub fn new_from(files: Entity<Files>, doc: Doc, window: &mut Window, cx: &mut App) {
    let folder = crate::home::shown_folder(cx);
    window
        .spawn(cx, async move |cx| {
            if may_discard(&files, t("document.discard.newDocument"), cx).await {
                let _ =
                    cx.update(|window, cx| opened(files.update(cx, |f, cx| f.new_with(doc, folder, window, cx)), cx));
            }
        })
        .detach();
}

/// New, called `name` until it is saved, then `then` with the view that shows it.
pub fn new_named(
    files: Entity<Files>,
    name: String,
    window: &mut Window,
    cx: &mut App,
    then: fn(&Entity<Viewport>, &mut App),
) {
    window
        .spawn(cx, async move |cx| {
            if !may_discard(&files, t("document.discard.newDocument"), cx).await {
                return;
            }
            let _ = cx.update(|window, cx| {
                let done = files.update(cx, |f, cx| {
                    let done = f.new_now(None, window, cx);
                    if done {
                        f.copy_name = Some(name.into());
                        f.refresh(window, cx);
                    }
                    done
                });
                opened(done, cx);
                if done {
                    let viewport = files.read(cx).viewport().clone();
                    then(&viewport, cx);
                }
            });
        })
        .detach();
}

pub fn open(files: Entity<Files>, window: &mut Window, cx: &mut App) {
    let dir = files.read(cx).path.as_deref().and_then(Path::parent).map(Path::to_path_buf);
    window
        .spawn(cx, async move |cx| {
            if !may_discard(&files, t("document.discard.openAnother"), cx).await {
                return;
            }
            let Ok((dialog, agreed)) = cx.update(|window, cx| (file_dialog(window), work(&files, cx))) else { return };
            let mut dialog = dialog
                .set_title(Label::Command("command.open").text().to_string())
                .add_filter(t("files.filter.allSupported"), &openable())
                .add_filter(t("files.filter.document"), &DOC_EXTS)
                .add_filter(t("files.filter.meshCad"), &IMPORT_EXTS)
                .add_filter(t("plugins.bundleFilter"), &[crate::plugins::package::EXT]);
            if let Some(dir) = dir {
                dialog = dialog.set_directory(dir);
            }
            #[cfg(test)]
            let picked = {
                drop(dialog);
                dialog::scripted_pick().await
            };
            #[cfg(not(test))]
            let picked = dialog.pick_file().await.map(|f| f.path().to_path_buf());
            let Some(path) = picked else { return };
            if crate::plugins::package::is_package(&path) {
                let _ = cx.update(|window, cx| crate::plugins::open_package(&path, window, cx));
                return;
            }
            if !may_still_go(&files, Some(agreed), t("document.discard.openAnother"), cx).await {
                return;
            }
            if imports(&path) {
                import_as_new(path, cx);
                return;
            }
            let _ = cx.update(|window, cx| opened(files.update(cx, |f, cx| f.open_now(&path, window, cx)), cx));
        })
        .detach();
}

/// Every extension Open takes, the first filter of its dialog.
fn openable() -> Vec<&'static str> {
    DOC_EXTS.iter().chain(&IMPORT_EXTS).copied().chain([crate::plugins::package::EXT]).collect()
}

/// A mesh or CAD file as a new document of its own, once unsaved changes may go.
fn import_as_new(path: PathBuf, cx: &mut AsyncWindowContext) {
    let _ = cx.update(|window, cx| crate::shell::import_as_new(path, window, cx));
}

/// Opens a recent file. One that is gone stays in the list until the person removes it, it may be on a drive that is
/// not plugged in.
pub fn open_recent(files: Entity<Files>, path: PathBuf, window: &mut Window, cx: &mut App) {
    if files.read(cx).is_at(&path) {
        opened(true, cx);
        return;
    }
    if !path.exists() {
        let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into());
        let gone = path.clone();
        let toast = Toast::warning(tr!("home.missing.title", name = &name)).with_action(
            "minus",
            t("home.missing.remove"),
            move |_, cx| recent::forget(cx, &gone),
        );
        overlay::toast(cx, toast);
        return;
    }
    window.spawn(cx, async move |cx| open_guarded(&files, path, cx).await).detach();
}

/// Brings the app's copy at `path` up to its original, which may be in a cloud. The open document can still be
/// changed meanwhile, so ask about unsaved changes after it.
async fn refresh_copy(path: PathBuf, cx: &mut AsyncWindowContext) {
    cx.background_executor().spawn(async move { originals::refresh(&path) }).await;
}

/// Opens `path` once unsaved changes may go. True when it is on screen.
pub async fn open_guarded(files: &Entity<Files>, path: PathBuf, cx: &mut AsyncWindowContext) -> bool {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    refresh_copy(path.clone(), cx).await;
    if !may_discard(files, tr!("document.discard.open", name = &name), cx).await {
        return false;
    }
    cx.update(|window, cx| {
        let ok = files.update(cx, |f, cx| f.open_now(&path, window, cx));
        crate::home::mark_unreadable(cx, &path, !ok);
        opened(ok, cx);
        ok
    })
    .unwrap_or(false)
}

/// Whether a new document may take the open one's place, asked before unsaved changes are lost.
pub async fn may_start_new(files: &Entity<Files>, cx: &mut AsyncWindowContext) -> bool {
    may_discard(files, t("document.discard.newDocument"), cx).await
}

/// The document at `path` on screen for a version to come back into: the open one as it is, unsaved versions and
/// all, or opened from disk after the usual question. A sketch or tool at work on the open one holds it back.
async fn reach(files: &Entity<Files>, path: &Path, copy: bool, cx: &mut AsyncWindowContext) -> bool {
    let Ok(here) = cx.update(|_, cx| files.read(cx).is_at(path)) else { return false };
    if here {
        return reach_shown(files, copy, cx).await;
    }
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    refresh_copy(path.to_path_buf(), cx).await;
    if !may_discard(files, tr!("document.discard.open", name = &name), cx).await {
        return false;
    }
    cx.update(|window, cx| files.update(cx, |f, cx| f.open_now(path, window, cx))).unwrap_or(false)
}

async fn reach_shown(files: &Entity<Files>, copy: bool, cx: &mut AsyncWindowContext) -> bool {
    if cx.update(|_, cx| files.update(cx, |f, cx| f.held(cx))).unwrap_or(true) {
        return false;
    }
    !copy || may_discard(files, t("document.discard.openCopy"), cx).await
}

/// The Versions popover's Restore and Open copy, for the document on screen, saved or not.
pub fn open_shown_at_version(files: Entity<Files>, id: String, copy: bool, window: &mut Window, cx: &mut App) {
    window
        .spawn(cx, async move |cx| {
            if reach_shown(&files, copy, cx).await {
                let _ = cx.update(|window, cx| files.update(cx, |f, cx| f.restore_version(&id, copy, window, cx)));
            }
        })
        .detach();
}

/// Home's Restore and Open copy, FundaCAD 1's `openAtVersion`.
pub fn open_at_version(files: Entity<Files>, path: PathBuf, id: String, copy: bool, window: &mut Window, cx: &mut App) {
    window
        .spawn(cx, async move |cx| {
            if reach(&files, &path, copy, cx).await {
                let _ = cx.update(|window, cx| {
                    opened(files.update(cx, |f, cx| f.restore_version(&id, copy, window, cx)), cx)
                });
            }
        })
        .detach();
}

/// Home's Open on a branch, FundaCAD 1's `openOnBranch`.
pub fn open_on_branch(files: Entity<Files>, path: PathBuf, name: String, window: &mut Window, cx: &mut App) {
    window
        .spawn(cx, async move |cx| {
            if reach(&files, &path, false, cx).await {
                let _ = cx.update(|_, cx| opened(files.update(cx, |f, cx| f.switch_branch(&name, cx)), cx));
            }
        })
        .detach();
}

/// Where the person wants the document, the readable or the binary format offered first.
async fn ask_target(files: &Entity<Files>, binary: bool, cx: &mut AsyncWindowContext) -> Option<(PathBuf, Seen)> {
    loop {
        let (typed, ext) = ask_place(files, binary, cx).await?;
        // A Linux dialog hands a typed name back as it is.
        let path = with_doc_ext(typed.clone(), ext);
        let at = path.clone();
        let seen = cx.background_spawn(async move { Seen::at(&at) }).await;
        if may_replace(&typed, &path, cx).await {
            return Some((path, seen));
        }
    }
}

fn save_formats(binary: bool) -> [(&'static str, &'static str); 2] {
    let mut formats = [("files.filter.documentBinary", DOC_EXT), ("files.filter.documentJson", TEXT_DOC_EXT)];
    if !binary {
        formats.reverse();
    }
    formats
}

/// Android's picker accepts a name but offers no format filters.
#[cfg(any(test, target_os = "android"))]
async fn ask_format(binary: bool, cx: &mut AsyncWindowContext) -> Option<bool> {
    let [(first, _), (second, _)] = save_formats(binary);
    let choices = vec![
        Choice::primary(t(first)).icon(if binary { "save" } else { "text" }),
        Choice::plain(t(second)).icon(if binary { "text" } else { "save" }),
        Choice::plain(t("common.cancel")),
    ];
    let answer = cx.update(|window, cx| overlay::confirm(window, cx, t("command.saveAs"), choices)).ok()?;
    match answer.recv().await.ok().flatten()? {
        0 => Some(binary),
        1 => Some(!binary),
        _ => None,
    }
}

/// The name typed or picked in the save dialog, and the extension it offered first.
async fn ask_place(
    files: &Entity<Files>,
    binary: bool,
    cx: &mut AsyncWindowContext,
) -> Option<(PathBuf, &'static str)> {
    let (dialog, name, dir) = cx
        .update(|window, cx| {
            let f = files.read(cx);
            (file_dialog(window), f.name(), save_dir(f.path(), f.save_folder.as_deref()))
        })
        .ok()?;
    #[cfg(target_os = "android")]
    let binary = ask_format(binary, cx).await?;
    let (ext, filters) = save_filters(binary, cfg!(target_os = "linux"));
    let mut dialog =
        dialog.set_title(Label::Command("command.saveAs").text().to_string()).set_file_name(format!("{name}.{ext}"));
    for (label, exts) in filters {
        dialog = dialog.add_filter(label, &exts);
    }
    if let Some(dir) = dir {
        dialog = dialog.set_directory(dir);
    }
    #[cfg(test)]
    let typed = {
        drop(dialog);
        dialog::scripted_pick().await?
    };
    #[cfg(not(test))]
    let typed = dialog.save_file().await?.path().to_path_buf();
    Some((typed, ext))
}

/// The extension Save As proposes, and its formats. A `typed` dialog, as Linux has, neither puts the picked format's
/// extension on the name nor says which was picked, so there one entry names both extensions.
fn save_filters(binary: bool, typed: bool) -> (&'static str, Vec<(String, Vec<&'static str>)>) {
    let formats = save_formats(binary);
    let exts = formats.map(|(_, ext)| ext);
    let filters = match typed {
        true => vec![(format!("{} (.{}, .{})", t("files.filter.document"), exts[0], exts[1]), exts.to_vec())],
        false => formats.map(|(label, ext)| (t(label), vec![ext])).to_vec(),
    };
    (exts[0], filters)
}

/// `name` without what a file name cannot hold on any system, empty when nothing is left.
pub(crate) fn safe_name(name: &str) -> String {
    let safe: String =
        name.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { ' ' } else { c }).collect();
    safe.split_whitespace().collect::<Vec<_>>().join(" ").trim_end_matches('.').to_string()
}

/// What to do about a save at `path` that would leave sections out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Leave {
    Nothing,
    AskBinary,
    Stay,
}

/// Says which sections a save at `path` would leave out before anything is written.
async fn ask_leaving(files: &Entity<Files>, path: &Path, cx: &mut AsyncWindowContext) -> Leave {
    let names = cx.update(|_, cx| files.read(cx).leaves_out(path, cx)).unwrap_or_default();
    if names.is_empty() {
        return Leave::Nothing;
    }
    let n = names.len();
    let question = tr!("files.leaveOut.ask", n = n, names = names.join(", "), ext = DOC_EXT);
    let choices = vec![
        Choice::primary(tr!("files.leaveOut.keep", ext = DOC_EXT)).icon("save"),
        Choice::danger(tr!("files.leaveOut.drop", n = n)).icon("minus"),
        Choice::plain(t("common.cancel")),
    ];
    let Ok(answer) = cx.update(|window, cx| overlay::confirm(window, cx, question, choices)) else {
        return Leave::Stay;
    };
    match answer.recv().await.ok().flatten() {
        Some(0) => Leave::AskBinary,
        Some(1) => Leave::Nothing,
        _ => Leave::Stay,
    }
}

/// What to do about a save over an original that changed since it was opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Over {
    Write,
    Elsewhere,
    Stay,
}

async fn ask_over(path: &Path, cx: &mut AsyncWindowContext) -> Over {
    let question = tr!("files.original.changed", name = drop::file_name(path));
    let choices = vec![
        Choice::primary(t("files.original.saveCopy")).icon("save"),
        Choice::danger(t("files.original.replace")).icon("trash"),
        Choice::plain(t("common.cancel")),
    ];
    let Ok(answer) = cx.update(|window, cx| overlay::confirm(window, cx, question, choices)) else {
        return Over::Stay;
    };
    match answer.recv().await.ok().flatten() {
        Some(0) => Over::Elsewhere,
        Some(1) => Over::Write,
        _ => Over::Stay,
    }
}

/// Saves, through Save As when the document has no file of its own yet that a save writes. True once it is written.
pub(crate) async fn save_async(files: &Entity<Files>, force_ask: bool, cx: &mut AsyncWindowContext) -> bool {
    // A Save As on its way gives the document another file.
    written(files, cx).await;
    let opened = |cx: &mut AsyncWindowContext| {
        cx.update(|_, cx| {
            let f = files.read(cx);
            (f.viewport.read(cx).document_identity(), f.name())
        })
        .ok()
    };
    let started = opened(cx);
    let Ok((path, binary, savable)) = cx.update(|_, cx| {
        let f = files.read(cx);
        let v = f.viewport.read(cx);
        let path = f.path.clone().filter(|_| f.saved_replacement.as_deref() == v.replacement());
        let binary = path.is_none() || f.binary || v.read_beside().is_some_and(|r| !r.carried.is_empty());
        (path, binary, v.doc().is_some())
    }) else {
        return false;
    };
    if !savable {
        let _ = cx.update(|_, cx| overlay::toast(cx, Toast::warning(t(NOT_SAVABLE))));
        return false;
    }
    let mut target = path.clone().filter(|p| !force_ask && saves_in_place(Some(p)));
    loop {
        let (picked, mut approved) = match target.take() {
            Some(own) => {
                let Ok(base) = cx.update(|_, cx| files.read(cx).base.clone()) else { return false };
                let at = own.clone();
                if cx.background_spawn(async move { originals::changed(&at, base.as_deref()) }).await {
                    match ask_over(&own, cx).await {
                        Over::Write => {}
                        Over::Elsewhere => continue,
                        Over::Stay => return false,
                    }
                }
                (own, None)
            }
            None => match ask_target(files, binary, cx).await {
                Some((picked, seen)) => (picked, Some(seen)),
                None => return false,
            },
        };
        match ask_leaving(files, &picked, cx).await {
            Leave::Nothing => {}
            Leave::AskBinary => continue,
            Leave::Stay => return false,
        }
        loop {
            written(files, cx).await;
            if opened(cx).as_ref().map(|(id, _)| id) != started.as_ref().map(|(id, _)| id) {
                let name = started.map(|(_, name)| name.to_string()).unwrap_or_default();
                let _ =
                    cx.update(|_, cx| overlay::toast(cx, Toast::warning(tr!("files.startedWhileSaving", name = name))));
                return false;
            }
            if path.as_ref() == Some(&picked) && cx.update(|_, cx| files.read(cx).path != path).unwrap_or(true) {
                return Box::pin(save_async(files, force_ask, cx)).await;
            }
            match write_now(files, picked.clone(), approved, cx).await {
                Ok(done) => return done,
                Err(now) => match ask_over(&picked, cx).await {
                    Over::Write => approved = Some(now),
                    Over::Elsewhere => break,
                    Over::Stay => return false,
                },
            }
        }
    }
}

pub fn save(files: Entity<Files>, as_new: bool, window: &mut Window, cx: &mut App) {
    window
        .spawn(cx, async move |cx| {
            save_async(&files, as_new, cx).await;
        })
        .detach();
}

async fn ask_close(question: String, cx: &mut AsyncWindowContext) -> Close {
    let choices = vec![
        Choice::primary(t("command.save")).icon("save"),
        Choice::danger(t("unsaved.dontSave")).icon("trash").hint(t("unsaved.beforeCloseHint")),
        Choice::plain(t("common.cancel")),
    ];
    let Ok(answer) = cx.update(|window, cx| overlay::confirm_held(window, cx, question, choices)) else {
        return Close::Stay;
    };
    match answer.recv().await.ok().flatten() {
        Some(0) => Close::Save,
        Some(1) => Close::Discard,
        _ => Close::Stay,
    }
}

/// Asks to save before the app leaves the open document, again when it was edited while the save ran. True when it
/// may leave in this same step.
pub(crate) async fn may_leave(files: &Entity<Files>, cx: &mut AsyncWindowContext) -> bool {
    loop {
        written(files, cx).await;
        let _ = cx.update(|_, cx| crate::shell::stress::settle(cx));
        let asks = cx.update(|_, cx| {
            let f = files.read(cx);
            f.dirty.then(|| tr!("unsaved.beforeClose", name = f.name().to_string()))
        });
        let question = match asks {
            Ok(Some(question)) => question,
            Ok(None) => return true,
            Err(_) => return false,
        };
        match ask_close(question, cx).await {
            Close::Save if save_async(files, false, cx).await => {}
            Close::Discard => return true,
            Close::Save | Close::Stay => return false,
        }
    }
}

/// Asks to save before the window closes with unsaved changes. Returns whether it may close now.
pub fn should_close(files: &Entity<Files>, window: &mut Window, cx: &mut App) -> bool {
    crate::shell::stress::settle(cx);
    files.update(cx, |f, cx| f.refresh(window, cx));
    let f = files.read(cx);
    if f.closing || !f.dirty() {
        crate::recovery::give_up(cx);
        return true;
    }
    // Asked again, the first question would read its loss as Cancel and answer a system that waits to quit.
    if f.close_asked {
        return false;
    }
    files.update(cx, |f, _| f.close_asked = true);
    let files = files.clone();
    window
        .spawn(cx, async move |cx| {
            let go = may_leave(&files, cx).await;
            let _ = cx.update(|window, cx| {
                files.update(cx, |f, _| (f.close_asked, f.closing) = (false, go));
                if go {
                    crate::recovery::give_up(cx);
                    window.remove_window();
                } else {
                    cx.cancel_quit();
                }
            });
        })
        .detach();
    false
}
