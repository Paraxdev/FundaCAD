//! The open document shared with AI assistants (docs/MCP.md, "The window's half"): the window hosts it on a live
//! engine fundacad-mcp finds through `session.json`, and takes an assistant's edits as its own undo steps.

pub mod host;
pub mod session_file;
#[cfg(test)]
#[path = "session_file_tests.rs"]
mod session_file_tests;
#[cfg(test)]
#[path = "state_tests.rs"]
mod state_tests;
#[cfg(test)]
#[path = "take_tests.rs"]
mod take_tests;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gpui::*;
use serde_json::{json, Map, Value};

use crate::settings;
use fundacad_client::Doc;
use fundacad_core::body_ids::same_but_map;

/// FundaCAD 1's "Let AI assistants reach this window".
pub const REACH_KEY: &str = "mcpReach";
/// FundaCAD 1's Live document setting: `off`, `read` or `edit`.
pub const LIVE_KEY: &str = "mcpLive";
/// Applied and refused ids kept in the status, as many as the engine keeps refusals.
const KEEP: usize = 16;
/// A dev build shares and takes edits until told otherwise, a release build waits for the user to opt in.
const DEV_BUILD: bool = cfg!(debug_assertions);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Off,
    Read,
    Edit,
}

impl Mode {
    pub fn parse(stored: Option<&str>, dev_build: bool) -> Mode {
        match stored {
            Some("off") => Mode::Off,
            Some("read") => Mode::Read,
            Some("edit") => Mode::Edit,
            _ if dev_build => Mode::Edit,
            _ => Mode::Off,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Mode::Off => "off",
            Mode::Read => "read",
            Mode::Edit => "edit",
        }
    }
}

pub fn reach_from(stored: Option<bool>, dev_build: bool) -> bool {
    stored.unwrap_or(dev_build)
}

pub fn reach() -> bool {
    reach_from(settings::read::<bool>(REACH_KEY), DEV_BUILD)
}

pub fn mode() -> Mode {
    Mode::parse(settings::read::<String>(LIVE_KEY).as_deref(), DEV_BUILD)
}

/// Whether the engine should run at all.
pub fn wanted(reach: bool, mode: Mode) -> bool {
    reach && mode != Mode::Off
}

/// One publish of the document. `full` carries it, `beat` only the status, for when the engine already holds
/// this `copy` of it on this connection. Two copies of one revision differ only in the body ids a build learned.
#[derive(Clone)]
pub struct Publish {
    pub copy: u64,
    pub full: Arc<str>,
    pub beat: Arc<str>,
    pub blobs: Option<Blobs>,
    guide: Arc<Mutex<host::Guide>>,
}

/// Where the imported parts and pictures `doc` names are, and the store an assistant's engine reads them from.
#[derive(Clone)]
pub struct Blobs {
    pub doc: Arc<Doc>,
    pub from: PathBuf,
    pub to: PathBuf,
}

/// What the window publishes, apart from the engine and the GPUI glue.
#[derive(Default)]
pub struct State {
    doc_id: String,
    replacement: Option<String>,
    /// Replies still on their way when the document changes go to the previous guide.
    guide: Arc<Mutex<host::Guide>>,
    /// The folder of the open document's blobs, and the shared store.
    folders: Option<(PathBuf, PathBuf)>,
    shown: Option<Arc<Doc>>,
    revision: i64,
    copy: u64,
    applied: Vec<String>,
    refused: Vec<Value>,
    can_edit: bool,
    title: String,
    dirty: bool,
}

impl State {
    /// Whether `doc` has to go out again, so the caller clones it only then.
    pub fn differs(&self, doc_id: &str, doc: &Doc, replacement: Option<&str>) -> bool {
        doc_id != self.doc_id || self.replacement.as_deref() != replacement || self.shown.as_deref() != Some(doc)
    }

    /// The body ids a build learned are nobody's edit, and an assistant's edit keeps them, so they move no revision.
    fn same_revision(&self, doc: &Doc) -> bool {
        self.shown.as_ref().is_some_and(|shown| same_but_map(shown, doc))
    }

    /// Whether `doc`, on screen now, is still the one published as `base`. The user may have changed it since.
    fn holds(&self, base: Option<i64>, doc_id: &str, doc: &Doc) -> bool {
        base == Some(self.revision) && doc_id == self.doc_id && self.same_revision(doc)
    }

    /// The document on screen now. The revision moves whenever it differs from the last one published.
    pub fn show(&mut self, doc_id: &str, doc: &Doc, title: &str, can_edit: bool, replacement: Option<&str>) {
        if doc_id != self.doc_id {
            self.doc_id = doc_id.to_string();
            self.guide = Arc::default();
            self.applied.clear();
            self.refused.clear();
            self.shown = None;
        }
        let replaced = self.replacement.as_deref() != replacement;
        if replaced {
            self.replacement = replacement.map(str::to_owned);
        }
        if replaced || self.shown.as_deref() != Some(doc) {
            self.revision += i64::from(replaced || !self.same_revision(doc));
            self.copy += 1;
            self.shown = Some(Arc::new(doc.clone()));
            self.dirty = true;
        }
        self.label(title, can_edit);
    }

    pub fn label(&mut self, title: &str, can_edit: bool) {
        if can_edit != self.can_edit || title != self.title {
            self.can_edit = can_edit;
            self.title = title.to_string();
            self.dirty = true;
        }
    }

    pub fn applied(&mut self, id: &str) {
        self.applied.push(id.to_string());
        let over = self.applied.len().saturating_sub(KEEP);
        self.applied.drain(..over);
        self.dirty = true;
    }

    pub fn refused(&mut self, id: &str, message: &str) {
        self.refused.push(json!({"id": id, "message": message}));
        let over = self.refused.len().saturating_sub(KEEP);
        self.refused.drain(..over);
        self.dirty = true;
    }

    /// The next `session_host` requests, None when nothing changed since the last.
    pub fn request(&mut self) -> Option<Publish> {
        if !std::mem::take(&mut self.dirty) {
            return None;
        }
        let status = json!({
            "canEdit": self.can_edit, "applied": self.applied, "refused": self.refused, "replacement": self.replacement
        });
        let mut request = json!({
            "id": "host",
            "op": "session_host",
            "doc": self.doc_id,
            "revision": self.revision,
            "title": self.title,
            "status": status,
        });
        let beat = request.to_string();
        request["document"] = json!(self.shown.as_deref());
        let (doc, folders) = (self.shown.clone(), self.folders.clone());
        let blobs = doc.zip(folders).map(|(doc, (from, to))| Blobs { doc, from, to });
        Some(Publish {
            copy: self.copy,
            full: Arc::from(request.to_string()),
            beat: Arc::from(beat),
            blobs,
            guide: self.guide.clone(),
        })
    }

    /// The next document opens with a fresh status.
    pub fn forget(&mut self) {
        *self = State { revision: self.revision, copy: self.copy, ..State::default() };
    }
}

/// Why a proposal is not taken, None to take it. `same_doc` says it was made for the document open now, `fresh`
/// that this has not changed since.
pub fn refusal(mode: Mode, same_doc: bool, fresh: bool, busy: bool, document: Option<&Value>) -> Option<String> {
    match mode {
        Mode::Off | Mode::Read => Some(
            "that FundaCAD window is sharing its document read-only, set live editing to \"Share, and allow edits\" \
             in its preferences to let an assistant change it"
                .into(),
        ),
        _ if !same_doc => Some(
            "that edit was made for another document than the one open in FundaCAD now, nothing was applied; read \
             it again with doc_get and retry"
                .into(),
        ),
        _ if !fresh => Some(
            "the document in the app changed before it took this edit, nothing was applied; read it again with \
             doc_get and retry"
                .into(),
        ),
        _ if busy => Some("the FundaCAD window is busy with a tool or a sketch, try again when it is done".into()),
        _ if !document.is_some_and(Value::is_object) => Some("the proposal carried no document".into()),
        _ => None,
    }
}

const NO_DOCUMENT: &str = "no document is open in the FundaCAD window, nothing was applied";

const STILL_READING: &str =
    "the FundaCAD window is still reading a file or a shape into its open document, which would end up in the one \
     you put there, nothing was applied; try again when it is in";

#[derive(Default)]
struct Live {
    shared: Arc<host::Shared>,
    host: Option<host::Host>,
    /// The engine starting off the UI thread.
    starting: Option<std::sync::mpsc::Receiver<Result<host::Host, String>>>,
    /// Bumped when sharing stops, so a start still in flight never writes the session file.
    generation: Arc<Mutex<u64>>,
    /// The engine would not start or died, so this run does not try again until sharing is toggled.
    failed: bool,
    state: State,
    guests: Vec<String>,
}

impl Global for Live {}

impl Live {
    fn stop(&mut self) {
        *self.generation.lock().unwrap_or_else(|p| p.into_inner()) += 1;
        self.starting = None;
        self.host = None;
        self.shared = Arc::default();
        self.guests.clear();
        self.state.forget();
    }

    fn publish(&mut self) {
        if let Some(r) = self.state.request() {
            *self.shared.request.lock().unwrap_or_else(|p| p.into_inner()) = Some(r);
        }
    }
}

/// Who is connected to this window now, empty when nobody is or sharing is off.
pub fn guests(cx: &App) -> Vec<String> {
    cx.try_global::<Live>().map(|l| l.guests.clone()).unwrap_or_default()
}

/// Whether the window shares a document now.
pub fn sharing(cx: &App) -> bool {
    cx.try_global::<Live>().is_some_and(|l| l.host.is_some())
}

pub fn install(cx: &mut App) {
    cx.set_global(Live::default());
    cx.on_app_quit(|cx| {
        cx.global_mut::<Live>().stop();
        async {}
    })
    .detach();
    cx.spawn(async move |cx| loop {
        cx.background_executor().timer(host::POLL).await;
        cx.update(tick);
    })
    .detach();
}

/// Starts or stops the engine as the settings say, then takes what assistants proposed and publishes the document.
fn tick(cx: &mut App) {
    let mode = mode();
    if !wanted(reach(), mode) {
        let live = cx.global_mut::<Live>();
        live.failed = false;
        if live.host.is_some() || live.starting.is_some() {
            live.stop();
            crate::guide::forget_agent(cx);
            cx.refresh_windows();
        }
        return;
    }
    let live = cx.global_mut::<Live>();
    if live.host.is_none() && live.starting.is_none() && !live.failed {
        let (tx, rx) = std::sync::mpsc::channel();
        let shared = live.shared.clone();
        let gate = live.generation.clone();
        let mine = *gate.lock().unwrap_or_else(|p| p.into_inner());
        std::thread::spawn(move || {
            let started =
                live_engine().map(crate::plugins::worker).map(crate::engine::limits::worker).and_then(|engine| {
                    let engine = match blob_store() {
                        Some(dir) => engine.env("FUNDACAD_BLOB_DIR", dir),
                        None => engine,
                    };
                    let file = session_file::path().ok_or("the system names no folder for its session file")?;
                    host::Host::start(engine, file, shared, &gate, mine)
                });
            // A host nobody waits for any more is dropped here, which removes the file it wrote.
            let _ = tx.send(started);
        });
        live.starting = Some(rx);
    }
    if let Some(Ok(started)) = live.starting.as_ref().map(|rx| rx.try_recv()) {
        live.starting = None;
        match started {
            Ok(h) => live.host = Some(h),
            Err(e) => {
                log::warn!("the open document is not shared with assistants: {e}");
                live.failed = true;
            }
        }
    }
    if let Some(status) = live.host.as_mut().and_then(host::Host::exited) {
        live.stop();
        // It ends itself over a stalled job, and the next tick starts another.
        live.failed = status.code() != Some(fundacad_client::EXIT_BREACH);
        log::warn!("the live engine exited, {status}, sharing the open document again: {}", !live.failed);
        crate::guide::forget_agent(cx);
        cx.refresh_windows();
        return;
    }
    if live.host.is_none() {
        return;
    }
    let guests = live.shared.guests.lock().unwrap_or_else(|p| p.into_inner()).clone();
    let proposals = std::mem::take(&mut *live.shared.proposals.lock().unwrap_or_else(|p| p.into_inner()));
    if guests != live.guests {
        live.guests = guests;
        cx.refresh_windows();
    }
    let Some(files) = crate::files::current(cx) else {
        let live = cx.global_mut::<Live>();
        for p in &proposals {
            live.state.refused(p.get("id").and_then(Value::as_str).unwrap_or_default(), NO_DOCUMENT);
        }
        live.publish();
        return;
    };
    let viewport = files.read(cx).viewport().clone();
    let doc_id = |cx: &App| {
        let dir = viewport.read(cx).blob_dir()?;
        Some(dir.file_name()?.to_string_lossy().into_owned())
    };
    let current = doc_id(cx);
    for p in proposals {
        take(p, mode, current.as_deref(), blob_store().as_deref(), &viewport, cx);
    }
    let title = files.read(cx).name().to_string();
    let folders = viewport.read(cx).blob_dir().map(Path::to_path_buf).zip(blob_store());
    let replacement = viewport.read(cx).replacement().map(str::to_owned);
    let fresh = match (viewport.read(cx).doc(), doc_id(cx)) {
        (Some(doc), Some(id)) => {
            let changed = cx.global::<Live>().state.differs(&id, doc, replacement.as_deref());
            Some((id, changed.then(|| doc.clone())))
        }
        _ => None,
    };
    let live = cx.global_mut::<Live>();
    live.state.folders = folders;
    match fresh {
        Some((id, Some(doc))) => live.state.show(&id, &doc, &title, mode != Mode::Read, replacement.as_deref()),
        Some((_, None)) => live.state.label(&title, mode != Mode::Read),
        None => {
            live.state.forget();
            *live.shared.request.lock().unwrap_or_else(|p| p.into_inner()) = None;
            return;
        }
    }
    guide(&viewport, cx);
    cx.global_mut::<Live>().publish();
}

/// Shows the steps assistants sent and hands back what became of them.
fn guide(viewport: &Entity<crate::viewport::Viewport>, cx: &mut App) {
    let guide = cx.global::<Live>().state.guide.clone();
    let slot = || guide.lock().unwrap_or_else(|p| p.into_inner());
    let sent = std::mem::take(&mut slot().commands);
    crate::guide::apply(&sent, viewport, cx);
    if let Some(state) = crate::guide::state(cx) {
        slot().state = state;
    }
}

/// One assistant edit, applied as an undo step of its own, or refused by name.
fn take(
    p: Map<String, Value>,
    mode: Mode,
    current: Option<&str>,
    store: Option<&Path>,
    viewport: &Entity<crate::viewport::Viewport>,
    cx: &mut App,
) {
    let id = p.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
    let same_doc = current.is_some() && p.get("doc").and_then(Value::as_str) == current;
    let vp = viewport.read(cx);
    let base = p.get("baseRevision").and_then(Value::as_i64);
    let state = &cx.global::<Live>().state;
    let fresh = state.replacement.as_deref() == vp.replacement()
        && current.zip(vp.doc()).is_some_and(|(id, doc)| state.holds(base, id, doc));
    let refused = refusal(mode, same_doc, fresh, vp.busy(), p.get("document"));
    let lost = || {
        let doc = p.get("document")?.as_object()?;
        let v = viewport.read(cx);
        let names = crate::files::take_in(doc, v.doc(), v.blob_dir()?, store);
        (!names.is_empty()).then(|| {
            format!(
                "the geometry of {} is not in this computer's store, nothing was applied; import it again and retry",
                names.join(", ")
            )
        })
    };
    let replaces = p.get("replaces").and_then(Value::as_bool) == Some(true);
    let reading = || (replaces && viewport.read(cx).awaits_file()).then(|| STILL_READING.to_string());
    let foreign = || {
        // Open and New keep both histories in separate undo steps. A document edit must keep the open history.
        if replaces && matches!(p.get("note").and_then(Value::as_str), Some("doc_open" | "doc_new")) {
            return None;
        }
        let key = crate::home::versions::REPO;
        let sent = p.get("document")?.get(key).filter(|r| !r.is_null());
        let open = viewport.read(cx).doc()?.get(key).filter(|r| !r.is_null());
        ((replaces || sent.is_some()) && sent != open).then(|| {
            "the two documents have different saved histories, nothing was applied; open the file in the FundaCAD window instead"
                .to_string()
        })
    };
    let refused = refused.or_else(reading).or_else(foreign).or_else(lost);
    let edited = match refused {
        Some(why) => Err(why),
        None => {
            let doc = p.get("document").and_then(Value::as_object).cloned().unwrap_or_default();
            let note = p.get("note").and_then(Value::as_str).filter(|n| !n.is_empty());
            let name = p.get("name").and_then(Value::as_str).unwrap_or("assistant");
            let label = note.map_or_else(|| name.to_string(), |n| format!("{name}: {n}"));
            viewport.update(cx, |vp, cx| {
                vp.close_step();
                let out = match replaces {
                    true => vp.replace_doc(
                        &id,
                        label,
                        move |d| {
                            d.clone_from(&doc);
                            Ok(())
                        },
                        cx,
                    ),
                    false => vp.edit_step(
                        None,
                        Some(label),
                        move |d| {
                            crate::home::versions::put_back(d, &doc);
                            Ok(())
                        },
                        cx,
                    ),
                };
                vp.close_step();
                out
            })
        }
    };
    let state = &mut cx.global_mut::<Live>().state;
    match edited {
        Ok(_) => state.applied(&id),
        Err(why) => state.refused(&id, &why),
    }
}

/// Where the live engine puts what an assistant imports, the store fundacad-mcp's own engine uses too.
fn blob_store() -> Option<PathBuf> {
    let set = std::env::var_os("FUNDACAD_BLOB_DIR").filter(|d| !d.is_empty()).map(PathBuf::from);
    set.or_else(|| Some(settings::config_dir()?.join("blobs")))
}

/// The portable exe is its own engine, a split build runs the sibling `fundacad-engine`.
fn live_engine() -> Result<fundacad_client::WorkerCommand, String> {
    #[cfg(feature = "portable")]
    if std::env::var_os("FUNDACAD_ENGINE_EXE").is_none() {
        if let Ok(exe) = std::env::current_exe() {
            let mut command = fundacad_client::WorkerCommand::new(exe);
            command.args = vec!["--engine".into()];
            return Ok(command);
        }
    }
    let mut command = fundacad_client::WorkerCommand::locate().map_err(|e| e.to_string())?;
    command.args.clear();
    Ok(command)
}
