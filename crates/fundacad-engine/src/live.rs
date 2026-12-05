//! One document an app and an agent both work on. Exactly one host (the running app) owns it and alone raises its
//! revision; guests read it and propose replacements, which the host collects on its next publish.

use std::collections::HashMap;

use serde_json::{json, Map, Value};

/// Seconds a guest counts as present after its last call.
pub const GUEST_TTL: f64 = 45.0;
/// Proposals waiting for the host before a guest is told `backlog`.
pub const MAX_PENDING: usize = 8;
/// Characters of a guest's note kept; it is shown to the user.
pub const MAX_NOTE: usize = 400;
/// Characters of a guide caption kept, and of its keys.
pub const MAX_CAPTION: usize = 600;
/// Refusals of the engine's own kept for guests, as many as the app keeps of its own.
pub const MAX_REFUSED: usize = 16;
/// Characters of a path a guest asks the user for, as long as Linux lets a path be.
pub const MAX_ASK_PATH: usize = 4096;
/// File extensions an ask may filter the dialog by.
pub const MAX_ASK_EXTS: usize = 8;
/// Characters of the tool name an ask carries into the dialog title.
pub const MAX_ASK_TOOL: usize = 40;

/// Seconds after the engine starts that a window may still be loading its page, which is what starts hosting; the
/// app writes its session file as soon as the engine is up, a slow WebKit page load measured about 5 s on CI.
pub const START_GRACE: f64 = 30.0;

pub type Clock = Box<dyn Fn() -> f64 + Send>;

/// A guest's request that the user pick a path in the host's file dialog.
struct Ask {
    id: String,
    guest: String,
    /// What the host is handed: kind, tool, path, exts and the guest's name.
    shown: Map<String, Value>,
    /// `Some(None)` once the user declined or the host went away.
    answer: Option<Option<String>>,
    closed: bool,
    seen: f64,
}

pub struct LiveSession {
    clock: Clock,
    started: f64,
    start_grace: f64,
    /// Survives a release: an app that hosted once has finished starting.
    ever_hosted: bool,
    host_id: Option<String>,
    /// The host's open document session, null for a host that names none. Proposals are only ever for it.
    doc: Value,
    document: Value,
    revision: i64,
    title: Value,
    status: Value,
    /// id to (name, last seen).
    guests: HashMap<String, (Value, f64)>,
    pending: Vec<Map<String, Value>>,
    /// Proposals whose base the host moved past before collecting them, shown to guests beside the host's refusals.
    refused: Vec<Value>,
    /// Proposal ids are `p<nonce>-<n>` and `n` survives a release: the app keeps the ids it took or refused across
    /// a release and an engine restart, and an agent waiting on a new id must never match one of those.
    nonce: String,
    next_proposal: u64,
    /// What the host's guide shows, stored as the host sent it.
    guide_state: Value,
    /// At most one step (highlight or clear) and one wait, the newest of each.
    guide_step: Option<Map<String, Value>>,
    guide_wait: Option<Map<String, Value>>,
    next_guide_seq: i64,
    asks: Vec<Ask>,
    next_ask: u64,
}

fn truthy(v: Option<&Value>) -> bool {
    fundacad_protocol::pyjson::truthy(v)
}

/// Python `int()` of a JSON revision, `None` where it would raise.
fn py_int(v: &Value) -> Option<i64> {
    match v {
        Value::Bool(b) => Some(i64::from(*b)),
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().filter(|f| f.is_finite()).map(|f| f.trunc() as i64)),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

fn name_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// `RandomState` keys are random per process and step per call, the clock and pid are mixed in on top.
fn session_nonce() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    h.write_u128(now);
    h.write_u32(std::process::id());
    format!("{:010x}", h.finish() & 0xff_ffff_ffff)
}

impl LiveSession {
    pub fn new(clock: Clock) -> LiveSession {
        let started = clock();
        LiveSession {
            clock,
            started,
            start_grace: START_GRACE,
            ever_hosted: false,
            host_id: None,
            doc: Value::Null,
            document: Value::Null,
            revision: 0,
            title: Value::Null,
            status: json!({}),
            guests: HashMap::new(),
            pending: Vec::new(),
            refused: Vec::new(),
            nonce: session_nonce(),
            next_proposal: 0,
            guide_state: Value::Null,
            guide_step: None,
            guide_wait: None,
            next_guide_seq: 0,
            asks: Vec::new(),
            next_ask: 0,
        }
    }

    /// A session on a monotonic clock started now.
    pub fn monotonic() -> LiveSession {
        let start = std::time::Instant::now();
        LiveSession::new(Box::new(move || start.elapsed().as_secs_f64()))
    }

    pub fn with_start_grace(mut self, seconds: f64) -> LiveSession {
        self.start_grace = seconds;
        self
    }

    fn starting(&self) -> bool {
        !self.ever_hosted && (self.clock)() - self.started < self.start_grace
    }

    fn reset(&mut self) {
        self.close_asks();
        self.host_id = None;
        self.doc = Value::Null;
        self.document = Value::Null;
        self.revision = 0;
        self.title = Value::Null;
        self.status = json!({});
        self.guests.clear();
        self.pending.clear();
        self.refused.clear();
        self.reset_guide();
    }

    fn reset_guide(&mut self) {
        self.guide_state = Value::Null;
        self.guide_step = None;
        self.guide_wait = None;
    }

    fn drop_guide_of(&mut self, guest_id: &str) {
        let mine = |c: &Option<Map<String, Value>>| {
            c.as_ref().and_then(|c| c.get("guest")).and_then(Value::as_str) == Some(guest_id)
        };
        if mine(&self.guide_step) {
            self.guide_step = None;
        }
        if mine(&self.guide_wait) {
            self.guide_wait = None;
        }
    }

    /// `publish`: the host says what it has and collects what guests asked for. Proposals and guide commands made
    /// for another host or another of its documents are dropped, never handed to the document open now.
    pub fn publish(&mut self, host_id: &str, document: Value, revision: i64, title: Value, status: Value) -> Value {
        self.publish_doc(host_id, Value::Null, document, revision, title, status)
    }

    /// [`Self::publish`] by a host that names its open document session.
    pub fn publish_doc(
        &mut self,
        host_id: &str,
        doc: Value,
        document: Value,
        revision: i64,
        title: Value,
        status: Value,
    ) -> Value {
        if self.host_id.as_deref() != Some(host_id) {
            self.close_asks();
        }
        if self.host_id.as_deref() != Some(host_id) || self.doc != doc {
            self.host_id = Some(host_id.to_owned());
            self.ever_hosted = true;
            self.doc = doc;
            self.pending.clear();
            self.refused.clear();
            self.reset_guide();
        }
        self.document = document;
        self.revision = revision;
        self.title = title;
        self.status = if truthy(Some(&status)) { status } else { json!({}) };
        // Expire first, then take, or a dead guest's proposal is handed over on its way out.
        let guests = self.guest_names();
        // An edit or import that landed since the guest read would be wiped by handing it over.
        let (taken, stale): (Vec<_>, Vec<_>) = std::mem::take(&mut self.pending)
            .into_iter()
            .partition(|p| p.get("baseRevision").and_then(Value::as_i64) == Some(revision));
        for p in stale {
            let base = p.get("baseRevision").cloned().unwrap_or(Value::Null);
            let message = format!(
                "the document in the app changed before it took this edit (revision {base} -> {revision}), \
                 nothing was applied; read it again with doc_get and retry"
            );
            self.refused.push(json!({"id": p.get("id").cloned().unwrap_or(Value::Null), "message": message}));
        }
        let over = self.refused.len().saturating_sub(MAX_REFUSED);
        self.refused.drain(..over);
        let mut out = json!({"ok": true, "guests": guests, "proposals": taken});
        // Each reply hands every open ask, so one lost on its way to the window comes again; the host shows it once.
        let asks: Vec<Value> =
            self.asks.iter().filter(|a| a.answer.is_none()).map(|a| Value::Object(a.shown.clone())).collect();
        if !asks.is_empty() {
            out["asks"] = Value::Array(asks);
        }
        out
    }

    /// `release`: only the host ends the session, and the document goes with it.
    pub fn release(&mut self, host_id: &str) -> Value {
        if self.host_id.as_deref() != Some(host_id) {
            return json!({"ok": false, "reason": "not the host"});
        }
        self.reset();
        json!({"ok": true})
    }

    /// `state`: what a guest sees, and its heartbeat.
    pub fn state(&mut self, guest_id: Option<&str>, name: Option<&Value>) -> Value {
        if let Some(g) = guest_id {
            self.touch(g, name);
        }
        let mut st = json!({
            "attached": self.host_id.is_some(),
            "starting": self.starting(),
            "revision": self.revision,
            "title": self.title,
            "status": self.status_with_refusals(),
            "document": self.document,
            "guests": self.guest_names(),
        });
        if !self.doc.is_null() {
            st["doc"] = self.doc.clone();
        }
        st
    }

    fn status_with_refusals(&self) -> Value {
        let mut status = self.status.clone();
        if self.refused.is_empty() {
            return status;
        }
        let Some(obj) = status.as_object_mut() else { return status };
        let mut refused = obj.get("refused").and_then(Value::as_array).cloned().unwrap_or_default();
        refused.extend(self.refused.iter().cloned());
        obj.insert("refused".into(), Value::Array(refused));
        status
    }

    /// `propose`: an offered replacement, or which of three things went wrong.
    pub fn propose(
        &mut self,
        guest_id: &str,
        document: Value,
        base_revision: i64,
        note: Option<&Value>,
        name: Option<&Value>,
    ) -> Value {
        self.propose_doc(guest_id, document, base_revision, None, note, name)
    }

    /// [`Self::propose_doc`] for a whole other document (a guest's `doc_new`, `doc_open` or `doc_set`), marked so
    /// the app can refuse it while an import it would swallow is still being read.
    #[allow(clippy::too_many_arguments)]
    pub fn propose_replacing(
        &mut self,
        guest_id: &str,
        document: Value,
        base_revision: i64,
        doc: Option<&Value>,
        note: Option<&Value>,
        name: Option<&Value>,
        replaces: bool,
    ) -> Value {
        let out = self.propose_doc(guest_id, document, base_revision, doc, note, name);
        if replaces && out.get("ok") == Some(&json!(true)) {
            if let Some(p) = self.pending.last_mut() {
                p.insert("replaces".into(), json!(true));
            }
        }
        out
    }

    /// [`Self::propose`] for the document session `doc` the guest read, refused once the host has another open.
    pub fn propose_doc(
        &mut self,
        guest_id: &str,
        document: Value,
        base_revision: i64,
        doc: Option<&Value>,
        note: Option<&Value>,
        name: Option<&Value>,
    ) -> Value {
        self.touch(guest_id, name);
        if self.host_id.is_none() {
            return json!({"ok": false, "reason": "no-host",
                "message": "no FundaCAD window is sharing a document"});
        }
        if doc.is_some_and(|d| !d.is_null() && *d != self.doc) {
            return json!({"ok": false, "reason": "doc-changed",
                "message": "the document in the app changed, nothing was applied"});
        }
        if base_revision != self.revision {
            return json!({"ok": false, "reason": "stale", "revision": self.revision,
            "message": format!(
                "the document moved on while that edit was being written (revision {base_revision} -> {}); read it again and re-apply",
                self.revision
            )});
        }
        if self.pending.len() >= MAX_PENDING {
            return json!({"ok": false, "reason": "backlog",
                "message": "the app has not collected the last edits yet"});
        }
        self.next_proposal += 1;
        let pid = format!("p{}-{}", self.nonce, self.next_proposal);
        let note = note
            .filter(|n| truthy(Some(n)))
            .map(|n| Value::String(name_text(n).chars().take(MAX_NOTE).collect()))
            .unwrap_or(Value::Null);
        let shown = name.filter(|n| truthy(Some(n))).cloned().unwrap_or_else(|| json!(guest_id));
        let mut p = Map::new();
        p.insert("id".into(), json!(pid));
        p.insert("guest".into(), json!(guest_id));
        p.insert("name".into(), shown);
        p.insert("note".into(), note);
        p.insert("baseRevision".into(), json!(base_revision));
        if !self.doc.is_null() {
            p.insert("doc".into(), self.doc.clone());
        }
        p.insert("document".into(), document);
        p.insert("at".into(), json!((self.clock)()));
        self.pending.push(p);
        json!({"ok": true, "proposal": pid, "revision": self.revision})
    }

    pub fn leave(&mut self, guest_id: &str) -> Value {
        self.guests.remove(guest_id);
        self.pending.retain(|p| p.get("guest").and_then(Value::as_str) != Some(guest_id));
        self.drop_guide_of(guest_id);
        self.asks.retain(|a| a.guest != guest_id);
        json!({"ok": true})
    }

    fn close_asks(&mut self) {
        for a in self.asks.iter_mut().filter(|a| a.answer.is_none()) {
            a.answer = Some(None);
            a.closed = true;
        }
    }

    /// `ask` from a guest: queue a request that the user pick a path in the host's file dialog.
    pub fn ask(&mut self, guest_id: &str, ask: Option<&Value>, name: Option<&Value>) -> Value {
        self.touch(guest_id, name);
        self.guest_names();
        if self.host_id.is_none() {
            return json!({"ok": false, "reason": "no-host",
                "message": "no FundaCAD window is sharing a document"});
        }
        if self.asks.iter().any(|a| a.guest == guest_id) {
            return json!({"ok": false, "reason": "busy",
                "message": "the user is already being asked for a file for this assistant"});
        }
        let Some(mut shown) = ask_shown(ask) else {
            return json!({"ok": false, "reason": "bad-ask",
                "message": "an ask needs a kind of open, save or folder and a path"});
        };
        self.next_ask += 1;
        let id = format!("a{}-{}", self.nonce, self.next_ask);
        let name = self.guests.get(guest_id).map_or_else(|| json!(guest_id), |(n, _)| json!(name_text(n)));
        shown.insert("askId".into(), json!(id));
        shown.insert("name".into(), name);
        let seen = (self.clock)();
        self.asks.push(Ask { id: id.clone(), guest: guest_id.to_owned(), shown, answer: None, closed: false, seen });
        json!({"ok": true, "askId": id})
    }

    /// The guest's poll of its ask, also its heartbeat. An answer is given once and the ask goes with it.
    pub fn ask_poll(&mut self, guest_id: &str, id: &str, cancel: bool, name: Option<&Value>) -> Value {
        self.touch(guest_id, name);
        self.guest_names();
        let Some(i) = self.asks.iter().position(|a| a.id == id && a.guest == guest_id) else {
            return json!({"ok": false, "reason": "unknown", "message": "no such ask is open"});
        };
        if cancel {
            self.asks.remove(i);
            return json!({"ok": true});
        }
        self.asks[i].seen = (self.clock)();
        let Some(answer) = self.asks[i].answer.clone() else {
            return json!({"ok": true, "answered": false});
        };
        let closed = self.asks.remove(i).closed;
        let mut out = json!({"ok": true, "answered": true, "path": answer});
        if closed {
            out["closed"] = json!(true);
        }
        out
    }

    /// `answer` from the host: the path the user picked, or none when they cancelled.
    pub fn answer(&mut self, host_id: &str, id: Option<&Value>, path: Option<&Value>) -> Value {
        if self.host_id.as_deref() != Some(host_id) {
            return json!({"ok": false, "reason": "not the host"});
        }
        self.guest_names();
        let id = id.and_then(Value::as_str);
        let Some(a) = self.asks.iter_mut().find(|a| Some(a.id.as_str()) == id && a.answer.is_none()) else {
            return json!({"ok": false, "reason": "unknown", "message": "no such ask is open"});
        };
        a.answer = Some(path.and_then(Value::as_str).filter(|p| !p.is_empty()).map(str::to_owned));
        json!({"ok": true})
    }

    /// `guide` from the host: store what its guide shows and hand over the commands, oldest first.
    pub fn guide_host(&mut self, host_id: &str, state: Value) -> Value {
        if self.host_id.as_deref() != Some(host_id) {
            return json!({"ok": false, "reason": "not the host"});
        }
        self.guest_names();
        self.guide_state = state;
        let mut commands: Vec<Map<String, Value>> =
            self.guide_step.take().into_iter().chain(self.guide_wait.take()).collect();
        commands.sort_by_key(|c| c.get("seq").and_then(Value::as_i64).unwrap_or(0));
        json!({"ok": true, "commands": commands})
    }

    /// `guide` from a guest: its heartbeat, an optional command, and what the host's guide shows.
    pub fn guide_guest(&mut self, guest_id: &str, command: Option<&Value>, name: Option<&Value>) -> Value {
        self.touch(guest_id, name);
        if self.host_id.is_none() {
            return json!({"ok": false, "reason": "no-host",
                "message": "no FundaCAD window is sharing a document"});
        }
        let Some(Value::Object(cmd)) = command else {
            return json!({"ok": true, "attached": true, "seq": null, "guide": self.guide_state});
        };
        let mut cmd = cmd.clone();
        for field in ["caption", "keys"] {
            if let Some(Value::String(c)) = cmd.get(field) {
                let capped: String = c.chars().take(MAX_CAPTION).collect();
                cmd.insert(field.into(), json!(capped));
            }
        }
        self.next_guide_seq += 1;
        let seq = self.next_guide_seq;
        cmd.insert("seq".into(), json!(seq));
        cmd.insert("guest".into(), json!(guest_id));
        if cmd.get("kind").and_then(Value::as_str) == Some("wait") {
            self.guide_wait = Some(cmd);
        } else {
            self.guide_step = Some(cmd);
        }
        json!({"ok": true, "attached": true, "seq": seq, "guide": self.guide_state})
    }

    /// Who is attached right now, expired guests dropped with their proposals.
    pub fn guest_names(&mut self) -> Vec<String> {
        let now = (self.clock)();
        let expired: Vec<String> =
            self.guests.iter().filter(|(_, (_, seen))| now - seen > GUEST_TTL).map(|(g, _)| g.clone()).collect();
        for g in expired {
            self.guests.remove(&g);
            self.pending.retain(|p| p.get("guest").and_then(Value::as_str) != Some(g.as_str()));
            self.drop_guide_of(&g);
            self.asks.retain(|a| a.guest != g);
        }
        // A release forgets its guests, so an ask nobody polls expires on its own clock too.
        self.asks.retain(|a| now - a.seen <= GUEST_TTL);
        let mut names: Vec<String> = self.guests.values().map(|(n, _)| name_text(n)).collect();
        names.sort();
        names
    }

    /// Who the connection `id` is to another client waiting behind its job:
    /// the app hosting the document, an assistant working on it, or neither.
    pub fn role_of(&self, id: &str) -> Value {
        if self.host_id.as_deref() == Some(id) {
            return json!({"who": "app"});
        }
        match self.guests.get(id) {
            Some((name, _)) => json!({"who": "assistant", "name": name_text(name)}),
            None => json!({"who": "session"}),
        }
    }

    fn touch(&mut self, guest_id: &str, name: Option<&Value>) {
        let kept = match name.filter(|n| truthy(Some(n))) {
            Some(n) => n.clone(),
            None => self.guests.get(guest_id).map_or_else(|| json!(guest_id), |(n, _)| n.clone()),
        };
        let now = (self.clock)();
        self.guests.insert(guest_id.to_owned(), (kept, now));
    }
}

/// What the host is shown of an ask, `None` for one it could not show.
fn ask_shown(ask: Option<&Value>) -> Option<Map<String, Value>> {
    let ask = ask?.as_object()?;
    let kind = ask.get("kind").and_then(Value::as_str).filter(|k| matches!(*k, "open" | "save" | "folder"))?;
    let path = ask.get("path").and_then(Value::as_str).filter(|p| !p.is_empty() && p.len() <= MAX_ASK_PATH)?;
    let tool: String = ask.get("tool").and_then(Value::as_str).unwrap_or("").chars().take(MAX_ASK_TOOL).collect();
    let exts: Vec<Value> = ask
        .get("exts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|e| !e.is_empty() && e.len() <= 10 && e.chars().all(|c| c.is_ascii_alphanumeric()))
        .take(MAX_ASK_EXTS)
        .map(|e| json!(e))
        .collect();
    let mut shown = Map::new();
    shown.insert("kind".into(), json!(kind));
    shown.insert("tool".into(), json!(tool));
    shown.insert("path".into(), json!(path));
    shown.insert("exts".into(), Value::Array(exts));
    Some(shown)
}

/// The eight `session_*` ops for the connection `who`. `Err` is the error message for the reply envelope.
pub fn session_reply(live: &mut LiveSession, who: &str, op: &str, req: &Map<String, Value>) -> Result<Value, String> {
    let get = |k: &str| req.get(k).cloned().unwrap_or(Value::Null);
    let revision = |k: &str| -> Result<i64, String> {
        match req.get(k).filter(|v| truthy(Some(v))) {
            None => Ok(0),
            Some(v) => py_int(v).ok_or_else(|| format!("invalid literal for int(): {v}")),
        }
    };
    Ok(match op {
        "session_host" => {
            let doc = get("doc");
            // A host that already published this document leaves it out until it changes.
            let document = match req.get("document") {
                Some(d) => d.clone(),
                None if live.host_id.as_deref() == Some(who) && live.doc == doc => std::mem::take(&mut live.document),
                None => Value::Null,
            };
            live.publish_doc(who, doc, document, revision("revision")?, get("title"), get("status"))
        }
        "session_release" => live.release(who),
        "session_state" => live.state(Some(who), req.get("name")),
        "session_propose" => {
            let base = revision("baseRevision")?;
            let replaces = truthy(req.get("replaces"));
            let out = live.propose_replacing(
                who,
                get("document"),
                base,
                req.get("doc"),
                req.get("note"),
                req.get("name"),
                replaces,
            );
            // The window applies an `edit` to its own open document, and a window that does not know it still has
            // the whole document. Anything but an object is no edit.
            if let (Some(true), Some(edit)) =
                (out.get("ok").and_then(Value::as_bool), req.get("edit").filter(|e| e.is_object()))
            {
                if let Some(p) = live.pending.last_mut() {
                    p.insert("edit".into(), edit.clone());
                }
            }
            out
        }
        "session_leave" => live.leave(who),
        "session_guide" => {
            if live.host_id.as_deref() == Some(who) {
                live.guide_host(who, get("state"))
            } else if req.contains_key("state") {
                json!({"ok": false, "reason": "not the host"})
            } else {
                live.guide_guest(who, req.get("command"), req.get("name"))
            }
        }
        "session_ask" => {
            if live.host_id.as_deref() == Some(who) {
                json!({"ok": false, "reason": "not a guest"})
            } else if let Some(id) = req.get("askId").filter(|v| !v.is_null()) {
                live.ask_poll(who, id.as_str().unwrap_or_default(), truthy(req.get("cancel")), req.get("name"))
            } else {
                live.ask(who, req.get("ask"), req.get("name"))
            }
        }
        "session_answer" => live.answer(who, req.get("askId"), req.get("path")),
        other => return Err(format!("unknown session op: {other}")),
    })
}

pub fn is_session_op(op: &str) -> bool {
    matches!(
        op,
        "session_host"
            | "session_release"
            | "session_state"
            | "session_propose"
            | "session_leave"
            | "session_guide"
            | "session_ask"
            | "session_answer"
    )
}
