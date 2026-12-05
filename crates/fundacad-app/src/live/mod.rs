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

use std::sync::Arc;

use gpui::*;
use serde_json::{json, Map, Value};

use crate::i18n::{self, tr};
use crate::overlay::{self, Toast};
use crate::settings;
use fundacad_client::Doc;

/// FundaCAD 1's "Let AI assistants reach this window".
pub const REACH_KEY: &str = "mcpReach";
/// FundaCAD 1's Live document setting: `off`, `read` or `edit`.
pub const LIVE_KEY: &str = "mcpLive";
/// Applied and refused ids kept in the status, as many as the engine keeps refusals.
const KEEP: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Off,
    Read,
    Edit,
    /// Nothing chosen yet in a release build: shared, and the first edit asks.
    Ask,
}

impl Mode {
    pub fn parse(stored: Option<&str>, dev_build: bool) -> Mode {
        match stored {
            Some("off") => Mode::Off,
            Some("read") => Mode::Read,
            Some("edit") => Mode::Edit,
            _ if dev_build => Mode::Edit,
            _ => Mode::Ask,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Mode::Off => "off",
            Mode::Read => "read",
            Mode::Edit | Mode::Ask => "edit",
        }
    }
}

pub fn reach() -> bool {
    settings::read::<bool>(REACH_KEY).unwrap_or(true)
}

pub fn mode() -> Mode {
    Mode::parse(settings::read::<String>(LIVE_KEY).as_deref(), cfg!(debug_assertions))
}

/// What the window publishes, apart from the engine and the GPUI glue.
#[derive(Default)]
pub struct State {
    doc_id: String,
    shown: Option<Doc>,
    revision: i64,
    applied: Vec<String>,
    refused: Vec<Value>,
    can_edit: bool,
    title: String,
    dirty: bool,
}

impl State {
    /// The document on screen now. The revision moves whenever it differs from the last one published.
    pub fn show(&mut self, doc_id: &str, doc: &Doc, title: &str, can_edit: bool) {
        if doc_id != self.doc_id {
            self.doc_id = doc_id.to_string();
            self.applied.clear();
            self.refused.clear();
            self.shown = None;
        }
        if self.shown.as_ref() != Some(doc) {
            self.revision += 1;
            self.shown = Some(doc.clone());
            self.dirty = true;
        }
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

    /// The next `session_host` request, None when nothing changed since the last.
    pub fn request(&mut self) -> Option<String> {
        if !std::mem::take(&mut self.dirty) {
            return None;
        }
        let status = json!({"canEdit": self.can_edit, "applied": self.applied, "refused": self.refused});
        let request = json!({
            "id": "host",
            "op": "session_host",
            "doc": self.doc_id,
            "document": self.shown,
            "revision": self.revision,
            "title": self.title,
            "status": status,
        });
        Some(request.to_string())
    }

    /// The next document opens with a fresh status.
    pub fn forget(&mut self) {
        *self = State { revision: self.revision, ..State::default() };
    }
}

/// Why a proposal is not taken, None to take it.
pub fn refusal(mode: Mode, busy: bool, document: Option<&Value>) -> Option<String> {
    match mode {
        Mode::Off | Mode::Read => Some(
            "that FundaCAD window is sharing its document read-only, set live editing to \"Share, and allow edits\" \
             in its preferences to let an assistant change it"
                .into(),
        ),
        Mode::Ask => Some(
            "FundaCAD asked the user to allow assistant edits, nothing was applied, try again once they have".into(),
        ),
        _ if busy => Some("the FundaCAD window is busy with a tool or a sketch, try again when it is done".into()),
        _ if !document.is_some_and(Value::is_object) => Some("the proposal carried no document".into()),
        _ => None,
    }
}

struct Live {
    shared: Arc<host::Shared>,
    host: Option<host::Host>,
    /// The engine starting off the UI thread.
    starting: Option<std::sync::mpsc::Receiver<Result<host::Host, String>>>,
    /// The engine would not start, so this run does not try again every poll.
    failed: bool,
    state: State,
    asked: bool,
    guests: Vec<String>,
}

impl Global for Live {}

/// Who is connected to this window now, empty when nobody is or sharing is off.
pub fn guests(cx: &App) -> Vec<String> {
    cx.try_global::<Live>().map(|l| l.guests.clone()).unwrap_or_default()
}

/// Whether the window shares a document now.
pub fn sharing(cx: &App) -> bool {
    cx.try_global::<Live>().is_some_and(|l| l.host.is_some())
}

pub fn install(cx: &mut App) {
    cx.set_global(Live {
        shared: Arc::default(),
        host: None,
        starting: None,
        failed: false,
        state: State::default(),
        asked: false,
        guests: Vec::new(),
    });
    cx.on_app_quit(|cx| {
        cx.global_mut::<Live>().host = None;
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
    let wanted = reach() && mode != Mode::Off;
    if !wanted {
        let live = cx.global_mut::<Live>();
        live.failed = false;
        live.starting = None;
        if live.host.take().is_some() {
            live.guests.clear();
            live.state.forget();
            cx.refresh_windows();
        }
        return;
    }
    let live = cx.global_mut::<Live>();
    if live.host.is_none() && live.starting.is_none() && !live.failed {
        let (tx, rx) = std::sync::mpsc::channel();
        let shared = live.shared.clone();
        std::thread::spawn(move || {
            let started = fundacad_client::WorkerCommand::locate()
                .map_err(|e| e.to_string())
                .map(crate::plugins::worker)
                .and_then(|engine| host::Host::start(engine, session_file::path(), shared));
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
    if live.host.is_none() {
        return;
    }
    let guests = live.shared.guests.lock().unwrap_or_else(|p| p.into_inner()).clone();
    let proposals = std::mem::take(&mut *live.shared.proposals.lock().unwrap_or_else(|p| p.into_inner()));
    if guests != live.guests {
        live.guests = guests;
        cx.refresh_windows();
    }
    let Some(files) = crate::files::current(cx) else { return };
    let viewport = files.read(cx).viewport().clone();
    for p in proposals {
        take(p, mode, &viewport, cx);
    }
    let title = files.read(cx).name().to_string();
    let vp = viewport.read(cx);
    let id = vp.blob_dir().and_then(|d| d.file_name()).map(|n| n.to_string_lossy().into_owned());
    let shown = vp.doc().cloned().zip(id);
    let live = cx.global_mut::<Live>();
    let mut slot = live.shared.request.lock().unwrap_or_else(|p| p.into_inner());
    match shown {
        Some((doc, id)) => {
            live.state.show(&id, &doc, &title, mode != Mode::Read);
            if let Some(r) = live.state.request() {
                *slot = Some(Arc::from(r));
            }
        }
        None => {
            live.state.forget();
            *slot = None;
        }
    }
}

/// One assistant edit, applied as an undo step of its own, or refused by name.
fn take(p: Map<String, Value>, mode: Mode, viewport: &Entity<crate::viewport::Viewport>, cx: &mut App) {
    let id = p.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
    if mode == Mode::Ask && !std::mem::replace(&mut cx.global_mut::<Live>().asked, true) {
        let who = p.get("name").and_then(Value::as_str).unwrap_or("An assistant").to_string();
        let toast = Toast::warning(tr!("prefs.mcp.ask", name = who.as_str())).with_action(
            i18n::t("prefs.mcp.allow"),
            |_, cx| {
                settings::set(cx, LIVE_KEY, &"edit");
            },
        );
        overlay::toast(cx, toast);
    }
    let busy = viewport.read(cx).busy();
    let refused = refusal(mode, busy, p.get("document"));
    let edited = match refused {
        Some(why) => Err(why),
        None => {
            let doc = p.get("document").and_then(Value::as_object).cloned().unwrap_or_default();
            let note = p.get("note").and_then(Value::as_str).filter(|n| !n.is_empty());
            let name = p.get("name").and_then(Value::as_str).unwrap_or("assistant");
            let label = note.map_or_else(|| name.to_string(), |n| format!("{name}: {n}"));
            viewport.update(cx, |vp, cx| {
                vp.close_step();
                let out = vp.edit_step(
                    None,
                    Some(label),
                    move |d| {
                        d.clone_from(&doc);
                        Ok(())
                    },
                    cx,
                );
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
