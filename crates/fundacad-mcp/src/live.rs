//! The agent's side of a live session. A guest may only propose a replacement document, so `pull`
//! mirrors the app's before a tool and `push` waits until the app adopts or refuses the result.

use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::link::{args, EngineLink};
use crate::model::Doc;

/// The app collects on its own publish loop, so this is measured in polls, not in build time.
pub const ADOPT_TIMEOUT: Duration = Duration::from_secs(30);

/// Loopback and a map lookup on the other end: the cost is the message, not the work.
pub const POLL_INTERVAL: Duration = Duration::from_millis(150);

/// The engine's grace counts from its own start, so an honest one never needs longer; this bounds one that says
/// starting forever, while call_live holds the server's state lock.
pub const START_WAIT: Duration = Duration::from_secs(30);

/// Not the settings advice. It starts as the no-window reply does because scripts/bundle-smoke.py retries on that.
pub const STILL_STARTING: &str =
    "no FundaCAD window is sharing a document yet, FundaCAD is still starting, try again in a few seconds";

/// Each variant is a different answer for the user, which is why they are not one error.
#[derive(Debug, Clone)]
pub enum LiveError {
    /// No window shares a document. Unlike a transport failure, the caller does something else next.
    NoAppOpen(String),
    /// The window is sharing, but not accepting edits.
    ReadOnly(String),
    /// The document moved while the edit was in flight.
    Stale(String),
    Timeout(String),
    /// The engine refused, or something else went wrong that is not transport.
    Refused(String),
    /// The socket went away: the window closed, or the engine was restarted.
    Lost(String),
}

impl LiveError {
    pub fn message(&self) -> &str {
        match self {
            LiveError::NoAppOpen(m)
            | LiveError::ReadOnly(m)
            | LiveError::Stale(m)
            | LiveError::Timeout(m)
            | LiveError::Refused(m)
            | LiveError::Lost(m) => m,
        }
    }

    /// The engine itself went away, so the server falls back to a private copy instead of reporting a refusal.
    pub fn is_lost(&self) -> bool {
        matches!(self, LiveError::Lost(_))
    }
}

impl std::fmt::Display for LiveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.message())
    }
}

fn lost(e: std::io::Error) -> LiveError {
    LiveError::Lost(e.to_string())
}

/// One agent's view of the document a running app has open.
pub struct LiveLink {
    /// Shown to the user beside the attached indicator, which is why it is a readable phrase and not a uuid.
    pub name: String,
    /// None means nothing has been pulled yet, which is not the same as revision 0.
    pub base: Option<i64>,
    pub title: Option<String>,
    pub status: Value,
    /// The app's document session the last pull read, None from an app that names none.
    pub doc: Option<Value>,
    pub start_wait: Duration,
}

impl Default for LiveLink {
    fn default() -> Self {
        LiveLink {
            name: "an assistant".into(),
            base: None,
            title: None,
            status: json!({}),
            doc: None,
            start_wait: START_WAIT,
        }
    }
}

const DOC_CHANGED: &str = "the document in the app changed, nothing was applied";

impl LiveLink {
    pub fn new() -> LiveLink {
        LiveLink::default()
    }

    /// Older windows expose only the session or title, enough to notice some switches but not to reuse a path.
    pub fn identity(&self) -> Option<Value> {
        self.save_identity()
            .or_else(|| Some(self.doc.clone().filter(|d| !d.is_null()).unwrap_or_else(|| json!({"title": self.title}))))
    }

    pub fn save_identity(&self) -> Option<Value> {
        let doc = self.doc.as_ref()?.as_str().filter(|s| !s.is_empty())?;
        let replacement = self.status.get("replacement")?;
        if replacement.is_null() || replacement.as_str().is_some_and(|s| !s.is_empty()) {
            Some(json!([doc, replacement]))
        } else {
            None
        }
    }

    pub async fn state(&self, link: &EngineLink) -> Result<Value, LiveError> {
        let reply = link.call("session_state", args([("name", json!(self.name))])).await.map_err(lost)?;
        if reply.get("ok") == Some(&json!(true)) {
            Ok(reply.get("result").cloned().unwrap_or_else(|| json!({})))
        } else {
            Ok(json!({}))
        }
    }

    /// The flag says a wait happened, so the caller can tell a window that never came from one that is off.
    pub async fn state_after_start(&self, link: &EngineLink) -> Result<(Value, bool), LiveError> {
        let deadline = Instant::now() + self.start_wait;
        let mut waited = false;
        loop {
            let st = self.state(link).await?;
            let starting = st.get("starting") == Some(&json!(true));
            if st.get("attached") == Some(&json!(true)) || !starting || Instant::now() >= deadline {
                return Ok((st, waited));
            }
            waited = true;
            tokio::time::sleep(POLL_INTERVAL).await;
        }
    }

    /// Refuses rather than returning nothing when no app is hosting,
    /// since a caller that forgot to check would edit nothing.
    pub async fn pull(&mut self, link: &EngineLink) -> Result<Option<Doc>, LiveError> {
        self.pull_from(link, true).await
    }

    /// As `pull`, but answers at once while the app is starting, for a server that is itself starting.
    pub async fn pull_now(&mut self, link: &EngineLink) -> Result<Option<Doc>, LiveError> {
        self.pull_from(link, false).await
    }

    async fn pull_from(&mut self, link: &EngineLink, wait: bool) -> Result<Option<Doc>, LiveError> {
        let (st, waited) = if wait { self.state_after_start(link).await? } else { (self.state(link).await?, false) };
        if st.get("attached") != Some(&json!(true)) {
            let starting = waited || st.get("starting") == Some(&json!(true));
            return Err(LiveError::NoAppOpen(if starting {
                STILL_STARTING.into()
            } else {
                "no FundaCAD window is sharing a document, open one, or turn on live editing \
                 in its settings"
                    .into()
            }));
        }
        self.base = Some(st.get("revision").and_then(Value::as_i64).unwrap_or(0));
        self.title = st.get("title").and_then(Value::as_str).map(str::to_string);
        self.status = st.get("status").cloned().unwrap_or_else(|| json!({}));
        self.doc = st.get("doc").cloned();
        Ok(st.get("document").and_then(Value::as_object).cloned())
    }

    /// Returns the revision and proposal id once the app takes `document`. `replaces` says it is a whole
    /// other document, not an edit of the open one, which the app refuses while an import is read into its own.
    /// `edit`, when given, is the same change in a form the app applies to its open document instead of loading
    /// `document`.
    pub async fn push(
        &mut self,
        link: &EngineLink,
        document: &Doc,
        note: &str,
        replaces: bool,
        edit: Option<Value>,
    ) -> Result<(i64, String), LiveError> {
        if self.base.is_none() {
            self.pull(link).await?;
        }
        if self.status.get("canEdit") == Some(&json!(false)) {
            // Said here, not found by waiting out the adoption timeout, which looks the same from this side
            // but leaves the user nothing to act on.
            return Err(LiveError::ReadOnly(
                "that FundaCAD window is sharing its document read-only, set live editing to \
                 \"Read and edit\" in its preferences to let an assistant change it"
                    .into(),
            ));
        }
        let mut request = args([
            ("document", Value::Object(document.clone())),
            ("baseRevision", json!(self.base)),
            ("note", json!(note)),
            ("name", json!(self.name)),
        ]);
        if let (Some(doc), Value::Object(m)) = (&self.doc, &mut request) {
            m.insert("doc".into(), doc.clone());
        }
        if let (true, Value::Object(m)) = (replaces, &mut request) {
            m.insert("replaces".into(), json!(true));
        }
        if let (Some(edit), Value::Object(m)) = (edit, &mut request) {
            m.insert("edit".into(), edit);
        }
        let reply = link.call("session_propose", request).await.map_err(lost)?;
        if reply.get("ok") != Some(&json!(true)) {
            let message = reply
                .get("error")
                .and_then(|e| e.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("the engine refused the edit");
            return Err(LiveError::Refused(message.into()));
        }
        let res = reply.get("result").cloned().unwrap_or_else(|| json!({}));
        if res.get("ok") == Some(&json!(true)) {
            let proposal = res.get("proposal").and_then(Value::as_str).unwrap_or_default().to_string();
            return self.await_adoption(link, &proposal).await.map(|rev| (rev, proposal));
        }
        let message = res.get("message").and_then(Value::as_str).unwrap_or_default().to_string();
        match res.get("reason").and_then(Value::as_str) {
            Some("no-host") => Err(LiveError::NoAppOpen(if message.is_empty() {
                "no FundaCAD window is open".into()
            } else {
                message
            })),
            // Its own kind: the caller re-reads and decides again rather than reporting a failure.
            Some("stale") => {
                Err(LiveError::Stale(if message.is_empty() { "the document moved on".into() } else { message }))
            }
            reason => Err(LiveError::Refused(if message.is_empty() {
                format!("the edit was refused ({})", reason.unwrap_or("unknown"))
            } else {
                message
            })),
        }
    }

    /// Blocks until the app has taken THIS edit, acknowledged by the proposal ids it publishes. The revision
    /// moves for the user's edits too, and the app normalises what it adopts, so neither can stand in.
    async fn await_adoption(&mut self, link: &EngineLink, proposal: &str) -> Result<i64, LiveError> {
        let deadline = Instant::now() + ADOPT_TIMEOUT;
        while Instant::now() < deadline {
            tokio::time::sleep(POLL_INTERVAL).await;
            let st = self.state(link).await?;
            if st.get("attached") != Some(&json!(true)) {
                return Err(LiveError::NoAppOpen("the FundaCAD window closed before the edit was applied".into()));
            }
            let status = st.get("status").cloned().unwrap_or_else(|| json!({}));
            let refused = status
                .get("refused")
                .and_then(Value::as_array)
                .and_then(|r| r.iter().find(|v| v.get("id").and_then(Value::as_str) == Some(proposal)));
            if let Some(r) = refused {
                let why = r.get("message").and_then(Value::as_str).unwrap_or("the app refused the edit");
                return Err(LiveError::Refused(why.into()));
            }
            let applied = status
                .get("applied")
                .and_then(Value::as_array)
                .map(|a| a.iter().any(|v| v.as_str() == Some(proposal)))
                .unwrap_or(false);
            if applied {
                self.base = Some(st.get("revision").and_then(Value::as_i64).unwrap_or(0));
                self.title = st.get("title").and_then(Value::as_str).map(str::to_string);
                self.status = status;
                return Ok(self.base.unwrap_or(0));
            }
            // Only after the ids: the app may open another document right after taking this edit, and a retry would
            // then land it twice. Without its id here, the engine dropped it with the document it was for.
            if self.doc.is_some() && st.get("doc") != self.doc.as_ref() {
                self.base = None;
                return Err(LiveError::Refused(DOC_CHANGED.into()));
            }
        }
        Err(LiveError::Timeout(format!(
            "the FundaCAD window did not apply the edit within {}s, it may be busy, or live \
             editing may be turned off in its settings",
            ADOPT_TIMEOUT.as_secs()
        )))
    }

    /// Give up the lease so the app stops showing an assistant attached.
    pub async fn leave(&self, link: &EngineLink) {
        // On the way out. A lease left behind expires on its own.
        let _ = link.call("session_leave", json!({})).await;
    }
}
