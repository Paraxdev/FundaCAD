//! The native app's link to the engine: one supervised worker process over stdio (docs/ENGINE.md 2.1), a document
//! the app edits, and every rebuild handed back as plain buffers on an event channel.

mod doc;
mod mesh;
pub mod transfer;
mod worker;

pub use doc::{builds_same, built, set_param};
pub use fundacad_engine::EXIT_BREACH;
pub use fundacad_protocol::{body::NO_UV, build_phase, OWNER_ENV, OWNER_STDIN};
pub use mesh::{Body, Edges, Mesh, Timing};
pub use worker::WorkerCommand;

use doc::Held;
use fundacad_protocol::{message_id, Message};
use mesh::{Assembly, BodyCache, ReplyError, Step};
use serde_json::{json, Map, Value};
use std::any::Any;
use std::borrow::Cow;
use std::collections::HashMap;
use std::io::{self, ErrorKind, Write};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use worker::{FromWorker, Worker};

const RESTART_FLOOR: Duration = Duration::from_millis(500);
const RESTART_CEILING: Duration = Duration::from_secs(10);
/// A worker that failed to start this often in a row is tried again only for an edit or a request.
const START_TRIES: u32 = 4;
/// A worker that stayed up this long crashed for a new reason, not in a loop.
const HEALTHY_AFTER: Duration = Duration::from_secs(30);
/// What stopping a stale rebuild and sending the newest costs over letting it finish: the cancel's round trip and
/// the document sent whole.
const SUPERSEDE_COST: Duration = Duration::from_millis(4);
/// A rebuild that runs at least this long, and twice as long as they take lately, gives way to a newer edit.
const OVERRUN_FLOOR: Duration = Duration::from_millis(500);
/// How long the document rests before a draft is meshed in full, past the steps of a drag.
const REFINE_AFTER: Duration = Duration::from_millis(250);
/// How long the worker may take to answer a stop the user asked for before it is killed and started again.
const STOP_GRACE: Duration = Duration::from_secs(5);
/// The same for a cancel that only makes room for newer work: a new worker starts with empty caches, so a call that
/// ends soon is worth the wait.
const YIELD_GRACE: Duration = Duration::from_secs(10);

pub type Doc = Map<String, Value>;

static TIMING: AtomicBool = AtomicBool::new(false);

/// Asks the engine for its build and mesh times on every rebuild from now on, for [`Timing::engine_build`].
pub fn set_timing(on: bool) {
    TIMING.store(on, Ordering::Relaxed);
}

#[derive(Debug, Clone)]
pub enum Event {
    Mesh(Arc<Mesh>),
    /// A `building` frame: `phase` per `fundacad_protocol::build_phase`, -1 where a counter does not apply.
    Progress {
        revision: u64,
        phase: i64,
        feature: i64,
        meshed: i64,
        mesh_total: i64,
    },
    /// A rebuild failed. The last mesh stays the current one.
    Failed {
        revision: u64,
        message: String,
        feature_id: Option<String>,
    },
    /// The worker died and a new one is starting; any rebuild it was running is sent again.
    WorkerRestarted {
        cause: String,
        stderr_tail: Vec<String>,
    },
    WorkerStartFailed(String),
    /// Bodies of a streamed rebuild as they arrive, in manifest order; the closing [`Event::Mesh`] still carries them all.
    Partial {
        revision: u64,
        bodies: Vec<Arc<Body>>,
        total: usize,
    },
    /// A rebuild [`Client::cancel_build`] stopped: its partial bodies are void and no mesh follows for it.
    Stopped {
        revision: u64,
    },
    /// The size search [`Client::find_fit`] asked for ended: the refusal of `revision` as it stands now.
    Fit {
        revision: u64,
        refusal: Map<String, Value>,
    },
    /// An `importing` frame of a one-shot request; `pct` is -1 while the stage has no measure.
    Stage {
        label: String,
        pct: i64,
    },
}

pub struct Options {
    pub tolerance: f64,
    /// Where an opened document's blobs are unpacked, also handed to the worker. None uses a folder of this client's
    /// own in the temp dir, removed when the client drops.
    pub blob_dir: Option<PathBuf>,
    /// How long the worker may leave what it is sent unread before it is replaced.
    pub write_grace: Duration,
    /// Called after every event is queued, so a UI loop can wake without polling.
    pub notify: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl Default for Options {
    fn default() -> Options {
        Options { tolerance: 0.1, blob_dir: None, write_grace: Duration::from_secs(60), notify: None }
    }
}

type EditFn = Box<dyn FnOnce(&mut Doc) -> Result<(), String> + Send>;
/// What an edit did: the revision it took, None when the document did not change.
pub type Edited = Result<Option<u64>, String>;

/// Why a one-shot request gave no result. `cancelled` is a stop the user asked for, which the app does not report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub message: String,
    pub cancelled: bool,
}

/// A one-shot request's `result`, or why there is none.
pub type Answer = Result<Map<String, Value>, Refused>;

fn refused(message: impl Into<String>) -> Refused {
    Refused { message: message.into(), cancelled: false }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Step,
    Held,
    Whole,
}

enum Cmd {
    Load(Doc, Sender<u64>),
    Edit(EditFn, Kind, Sender<Edited>),
    Rebuild,
    ComputeAll,
    Request { op: String, fields: Map<String, Value>, with_doc: bool, asked: Asked },
    CancelRequests(Requests),
    CancelBuild,
    Fit(FitAsk),
    Hurry,
    Env(Vec<(&'static str, Option<String>)>),
    KillWorker,
    BodyIds(Sender<Option<Value>>),
    Shutdown,
}

/// One caller's one-shot requests, so its Cancel stops no one else's. Each default is a new one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Requests(u64);

impl Default for Requests {
    fn default() -> Requests {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Requests(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// A one-shot request as it was sent, for a new worker when it only waited behind the job that cost the last one.
struct Waiting {
    n: u64,
    text: String,
    asked: Asked,
}

/// The caller waiting for a request.
struct Asked {
    of: Requests,
    reply: Sender<Answer>,
}

struct FitAsk {
    revision: u64,
    doc: Doc,
    feature_id: String,
}

pub(crate) enum Input {
    Cmd(Cmd),
    Worker(FromWorker),
}

/// One rebuild runs at a time. Edits made while it runs fold into the next one, so a drag rebuilds the latest value
/// as soon as the worker is free and never queues up stale ones. A rebuild whose edit came to an idle worker and that
/// a newer edit overtakes while most of its expected time is still ahead is cancelled and the newest sent in its
/// place. A rebuild carrying edits that waited runs on, so a steady drag keeps its mesh rate; [`Client::hurry`] lifts
/// that for the edit that ends a drag. Any rebuild gives way once it runs far longer than they usually take, but the
/// one sent in its place only when the edits rested, and each one stopped that way doubles the time the next gets, so
/// one always finishes. A heavy body comes as a draft first, and in full once no edit came for
/// [`REFINE_AFTER`]; the next edit cancels that. A worker that dies is restarted and the rebuild it was on is sent again,
/// once.
///
/// Revisions: [`Client::load`] and every [`Client::edit`] that changes the document take the next one and return it.
/// Nothing else moves it, so a resend after a resync or a restart, and [`Client::rebuild`], carry the revision the
/// document is at. [`Mesh::revision`] and [`Event::Failed`] name the revision that was built. A mesh built from a
/// document that a later load replaced is dropped.
///
/// The worker builds only the features before the rollback marker that are not suppressed, as `doc::built` cuts
/// them. The document the client keeps, and edits, is whole.
pub struct Client {
    tx: Sender<Input>,
    blob_dir: PathBuf,
    own_blob_dir: bool,
    driver: Option<JoinHandle<()>>,
}

const STOPPED: &str = "the engine link stopped";
const ENDED_OVER: &str = "the geometry kernel stopped while working on this";

impl Client {
    /// Starts the worker and the thread that drives it. Fails only when the first worker cannot start.
    pub fn spawn(cmd: WorkerCommand, opts: Options) -> io::Result<(Client, Receiver<Event>)> {
        static CLIENTS: AtomicU64 = AtomicU64::new(0);
        let own_blob_dir = opts.blob_dir.is_none();
        let blob_dir = opts.blob_dir.clone().unwrap_or_else(|| {
            let n = CLIENTS.fetch_add(1, Ordering::Relaxed);
            std::env::temp_dir().join("fundacad-client-blobs").join(format!("{}-{n}", std::process::id()))
        });
        std::fs::create_dir_all(&blob_dir)?;
        let cmd = cmd.env("FUNDACAD_BLOB_DIR", &blob_dir);
        let (tx, rx) = mpsc::channel();
        let (etx, erx) = mpsc::channel();
        let worker = Worker::spawn(&cmd, 1, tx.clone())?;
        let mut d = Driver {
            cmd,
            tx: tx.clone(),
            events: etx,
            notify: opts.notify,
            tolerance: opts.tolerance,
            write_grace: opts.write_grace,
            worker: Some(worker),
            worker_started: Instant::now(),
            generation: 1,
            restart_at: None,
            refine_at: None,
            fit: None,
            fit_at: None,
            fitting: None,
            restart_delay: RESTART_FLOOR,
            failed_starts: 0,
            doc: None,
            loads: 0,
            revision: 0,
            whole: 0,
            held: None,
            unbuilt: None,
            dirty: false,
            edit_at: None,
            flight: None,
            crashed_on: None,
            cache: BodyCache::default(),
            next_id: 0,
            requests: HashMap::new(),
            cancelled: HashMap::new(),
            build_time: None,
            overran: Duration::ZERO,
            changed_at: Instant::now(),
            superseding: false,
            hurry: false,
            lone: false,
            opening: false,
            fresh: false,
            renew: false,
        };
        let driver = std::thread::Builder::new().name("engine-link".into()).spawn(move || d.run(rx));
        let driver = match driver {
            Ok(h) => h,
            Err(e) => {
                if own_blob_dir {
                    let _ = std::fs::remove_dir_all(&blob_dir);
                }
                return Err(e);
            }
        };
        Ok((Client { tx, blob_dir, own_blob_dir, driver: Some(driver) }, erx))
    }

    /// Reads a document from disk and rebuilds it whole, returning its revision. The read happens on the calling
    /// thread.
    pub fn open(&self, path: &Path) -> Result<u64, String> {
        let text = fundacad_format::read_document(path, &self.blob_dir)?;
        match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(doc)) => self.load(doc),
            Ok(_) => Err(format!("{} is not a document", path.display())),
            Err(e) => Err(format!("{} does not read: {e}", path.display())),
        }
    }

    /// Replaces the document and rebuilds it whole, returning its revision.
    pub fn load(&self, doc: Doc) -> Result<u64, String> {
        let (tx, rx) = mpsc::channel();
        self.send(Cmd::Load(doc, tx));
        rx.recv().map_err(|_| STOPPED.to_owned())
    }

    /// Sets one parameter, recomputes the ones that depend on it and rebuilds.
    pub fn set_param(&self, name: &str, value: f64) -> Edited {
        let name = name.to_owned();
        self.edit(move |d| doc::set_param(d, &name, value))
    }

    /// Any change to the document, run on the driver thread while the caller waits. A document that changed takes
    /// the next revision and rebuilds. An error or a panic from `f` leaves the document as it was.
    pub fn edit(&self, f: impl FnOnce(&mut Doc) -> Result<(), String> + Send + 'static) -> Edited {
        let (tx, rx) = mpsc::channel();
        self.send(Cmd::Edit(Box::new(f), Kind::Step, tx));
        rx.recv().unwrap_or_else(|_| Err(STOPPED.to_owned()))
    }

    /// `edit` that puts another document in the place of this one, which learns no body ids from builds of the old.
    pub fn replace(&self, f: impl FnOnce(&mut Doc) -> Result<(), String> + Send + 'static) -> Edited {
        let (tx, rx) = mpsc::channel();
        self.send(Cmd::Edit(Box::new(f), Kind::Whole, tx));
        rx.recv().unwrap_or_else(|_| Err(STOPPED.to_owned()))
    }

    /// `edit` that builds nothing yet, as a tool's opening step that changes no body: it keeps the revision, the next
    /// edit builds both, and an edit that brings the document back to before it builds nothing.
    pub fn edit_held(&self, f: impl FnOnce(&mut Doc) -> Result<(), String> + Send + 'static) -> Edited {
        let (tx, rx) = mpsc::channel();
        self.send(Cmd::Edit(Box::new(f), Kind::Held, tx));
        rx.recv().unwrap_or_else(|_| Err(STOPPED.to_owned()))
    }

    /// The document's `bodyIds` with what the builds so far recorded, for a caller that keeps a copy to save.
    pub fn body_ids(&self) -> Option<Value> {
        let (tx, rx) = mpsc::channel();
        self.send(Cmd::BodyIds(tx));
        rx.recv().ok().flatten()
    }

    /// Builds the document again at the revision it is at, sent whole.
    pub fn rebuild(&self) {
        self.send(Cmd::Rebuild);
    }

    /// [`Client::rebuild`] with the engine's caches dropped first, so every feature and body is computed again.
    pub fn compute_all(&self) {
        self.send(Cmd::ComputeAll);
    }

    /// The one-shot requests of one caller, which it can cancel.
    pub fn of(&self, of: Requests) -> Asks<'_> {
        Asks { client: self, of }
    }

    /// [`Asks::request`] of a caller that never cancels.
    pub fn request(&self, op: &str, fields: Map<String, Value>) -> Answer {
        self.of(Requests(0)).request(op, fields)
    }

    /// [`Asks::request_built`] of a caller that never cancels.
    pub fn request_built(&self, op: &str, fields: Map<String, Value>) -> Answer {
        self.of(Requests(0)).request_built(op, fields)
    }

    /// [`Asks::export`] of a caller that never cancels.
    pub fn export(&self, fields: Map<String, Value>) -> Answer {
        self.of(Requests(0)).export(fields)
    }

    /// Stops the rebuild in flight without resending it; an edit made since builds next.
    pub fn cancel_build(&self) {
        self.send(Cmd::CancelBuild);
    }

    /// The edit just made, or the next one, ends a drag: a stale rebuild in flight is cancelled for it even when it
    /// carries edits that waited.
    pub fn hurry(&self) {
        self.send(Cmd::Hurry);
    }

    /// Searches the size a refused blend fits, for a document that is no longer the open one: `doc` is what
    /// `revision` built. It runs once the engine rests, any edit drops it, and [`Event::Fit`] brings the answer.
    pub fn find_fit(&self, revision: u64, doc: Doc, feature_id: &str) {
        self.send(Cmd::Fit(FitAsk { revision, doc: doc::sent(&doc::built(&doc)), feature_id: feature_id.to_owned() }));
    }

    /// Sets the worker's environment under each name, None for what this process has. A running worker is replaced once
    /// it rests, so no answer is lost.
    pub fn set_env(&self, env: Vec<(&'static str, Option<String>)>) {
        self.send(Cmd::Env(env));
    }

    /// Ends the worker and the link as a drop does, for an owner that cannot drop it.
    pub fn shut_down(&self) {
        self.send(Cmd::Shutdown);
    }

    /// Kills the worker as a crash would, for tests and the harness.
    pub fn kill_worker(&self) {
        self.send(Cmd::KillWorker);
    }

    fn send(&self, c: Cmd) {
        let _ = self.tx.send(Input::Cmd(c));
    }
}

/// [`Client::of`].
pub struct Asks<'a> {
    client: &'a Client,
    of: Requests,
}

impl Asks<'_> {
    /// Any one-shot op (`import`, `blobRead`, `inspect` ...), answered while rebuilds go on beside it. The caller waits
    /// for the reply, so it runs off the UI thread.
    pub fn request(&self, op: &str, fields: Map<String, Value>) -> Answer {
        self.ask(op, fields, false)
    }

    /// A one-shot op on the document as built, cut at the rollback marker, as `interference` and `printability` want.
    pub fn request_built(&self, op: &str, fields: Map<String, Value>) -> Answer {
        self.ask(op, fields, true)
    }

    /// An `export` of the open document. `fields` carry the format, the path and the options [`transfer::export`]
    /// builds. Bodies and their faces come from the document cut at the rollback marker, as the face was picked on a
    /// body shown. A sketch goes whole as in FundaCAD 1, since the engine reads it straight from the document and a
    /// suppressed one still exports. A `document` in `fields` goes in place of the open one.
    pub fn export(&self, fields: Map<String, Value>) -> Answer {
        self.ask("export", fields, true)
    }

    fn ask(&self, op: &str, fields: Map<String, Value>, with_doc: bool) -> Answer {
        let (reply, rx) = mpsc::channel();
        let asked = Asked { of: self.of, reply };
        self.client.send(Cmd::Request { op: op.to_owned(), fields, with_doc, asked });
        rx.recv().unwrap_or_else(|_| Err(refused(STOPPED)))
    }

    /// Asks the engine to stop those still waiting, each then answers as cancelled.
    pub fn cancel(&self) {
        self.client.send(Cmd::CancelRequests(self.of));
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.send(Cmd::Shutdown);
        if let Some(d) = self.driver.take() {
            let _ = d.join();
        }
        if self.own_blob_dir {
            let _ = std::fs::remove_dir_all(&self.blob_dir);
        }
    }
}

struct Flight {
    id: String,
    revision: u64,
    /// Which load the document came from, so a reply for a replaced document is dropped.
    load: u64,
    edit_at: Instant,
    sent_at: Instant,
    full: bool,
    /// [`Client::cancel_build`] stopped it, with the newest revision the stop covers.
    stopped: Option<u64>,
    /// Cancelled for a newer edit, which is sent once the cancel is answered.
    superseded: bool,
    /// Sent in place of a superseded rebuild, so it runs to the end.
    replaces: bool,
    /// Its first edit came while the worker was idle, so it carries no edits that waited.
    lone: bool,
    /// The reply began, past the point a cancel saves anything.
    answering: bool,
    /// The full mesh of what a draft already showed. It ends quietly when it fails, the draft stays.
    refine: bool,
    /// Sent as a computeAll, which stays asked for until the engine answers it.
    fresh: bool,
    streamed: usize,
    assembly: Assembly,
    bytes: usize,
    frames: usize,
    decode: Duration,
    /// The first frame of the answer, past any progress frames.
    answer_at: Option<Instant>,
}

struct Driver {
    cmd: WorkerCommand,
    tx: Sender<Input>,
    events: Sender<Event>,
    notify: Option<Arc<dyn Fn() + Send + Sync>>,
    tolerance: f64,
    write_grace: Duration,
    worker: Option<Worker>,
    worker_started: Instant,
    generation: u64,
    restart_at: Option<Instant>,
    restart_delay: Duration,
    /// How often a worker failed to start since one last did.
    failed_starts: u32,
    doc: Option<Doc>,
    loads: u64,
    /// The document's revision, one up for every load and every edit that changed it.
    revision: u64,
    /// The revision [`Client::replace`] last made. A build from before it is of another document.
    whole: u64,
    /// What the worker holds, None when the next rebuild must send the document whole.
    held: Option<Held>,
    /// When the draft last shown is meshed in full, unless an edit comes first.
    refine_at: Option<Instant>,
    /// The size search still owed, when it is due and the id it runs under.
    fit: Option<FitAsk>,
    fit_at: Option<Instant>,
    fitting: Option<String>,
    /// The document changed since the last rebuild was sent.
    dirty: bool,
    /// The document before held edits that no rebuild has carried yet.
    unbuilt: Option<Doc>,
    /// The first change not yet sent.
    edit_at: Option<Instant>,
    flight: Option<Flight>,
    /// The revision a worker last died on, which is sent again only once.
    crashed_on: Option<u64>,
    cache: BodyCache,
    next_id: u64,
    requests: HashMap<String, Waiting>,
    /// The jobs asked to stop that did not answer yet, each with when the worker is given up over it.
    cancelled: HashMap<String, Instant>,
    /// How long a rebuild has taken lately, from send to the last frame.
    build_time: Option<Duration>,
    /// How long rebuilds ran that were stopped for running too long, since one last finished.
    overran: Duration,
    /// When the document last changed.
    changed_at: Instant,
    /// The last rebuild sent was cancelled for a newer edit.
    superseding: bool,
    /// [`Client::hurry`] asked since the last rebuild was sent.
    hurry: bool,
    /// The first change not yet sent came while no rebuild ran.
    lone: bool,
    /// No rebuild finished since a load, so the next one opens the document.
    opening: bool,
    /// The next rebuild sent is a computeAll.
    fresh: bool,
    /// The environment changed under the running worker.
    renew: bool,
}

impl Driver {
    fn run(&mut self, rx: Receiver<Input>) {
        loop {
            let input = match self
                .restart_at
                .into_iter()
                .chain(self.refine_at)
                .chain(self.fit_at)
                .chain(self.overrun_at())
                .chain(self.cancelled.values().copied().min())
                .chain(self.stalled_at())
                .min()
            {
                Some(at) => match rx.recv_timeout(at.saturating_duration_since(Instant::now())) {
                    Ok(i) => i,
                    Err(RecvTimeoutError::Timeout) => {
                        let now = Instant::now();
                        if self.restart_at.is_some_and(|t| t <= now) {
                            self.restart_at = None;
                            self.start_worker();
                        }
                        if self.cancelled.values().any(|t| *t <= now) {
                            self.worker_ended("it did not answer a cancel".into(), Some("it did not stop when asked"));
                        }
                        if self.stalled_at().is_some_and(|t| t <= now) {
                            self.worker_stalled();
                        }
                        self.pump();
                        if self.refine_at.is_some_and(|t| t <= now) {
                            self.refine_at = None;
                            if self.flight.is_none() && self.worker.is_some() {
                                self.send_rebuild(true);
                            }
                        }
                        if self.fit_at.is_some_and(|t| t <= now) {
                            self.send_fit();
                        }
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                },
                None => match rx.recv() {
                    Ok(i) => i,
                    Err(_) => break,
                },
            };
            if matches!(input, Input::Cmd(Cmd::Shutdown)) {
                break;
            }
            if let Err(p) = catch_unwind(AssertUnwindSafe(|| self.input(input))) {
                self.abandon(format!("the engine link hit a bug: {}", panic_text(&*p)));
            }
            if let Err(p) = catch_unwind(AssertUnwindSafe(|| self.pump())) {
                self.dirty = false;
                self.abandon(format!("the engine link hit a bug: {}", panic_text(&*p)));
            }
        }
        if let Some(mut w) = self.worker.take() {
            w.kill();
            w.reap();
        }
    }

    fn input(&mut self, input: Input) {
        match input {
            Input::Cmd(c) => self.command(c),
            Input::Worker(FromWorker::Frame(g, m, n)) if g == self.generation => self.frame(m, n),
            Input::Worker(FromWorker::Ended(g, why)) if g == self.generation => self.worker_ended(why, None),
            Input::Worker(_) => {}
        }
    }

    /// Drops the rebuild in flight and everything the worker is assumed to hold, after a bug in this crate.
    fn abandon(&mut self, message: String) {
        let revision = self.flight.take().map_or(self.revision, |f| f.revision);
        self.held = None;
        self.cache.clear();
        let _ = writeln!(io::stderr(), "[client] {message}");
        self.emit(Event::Failed { revision, message, feature_id: None });
    }

    fn emit(&self, e: Event) {
        let _ = self.events.send(e);
        if let Some(n) = &self.notify {
            n();
        }
    }

    fn wanted(&mut self) {
        self.start_again();
        self.dirty = true;
        self.changed_at = Instant::now();
        if self.edit_at.is_none() {
            self.lone = self.flight.is_none();
        }
        self.edit_at.get_or_insert_with(Instant::now);
    }

    fn command(&mut self, c: Cmd) {
        match c {
            Cmd::Load(d, reply) => {
                self.drop_fit();
                self.doc = Some(d);
                self.unbuilt = None;
                self.loads += 1;
                self.held = None;
                self.revision += 1;
                self.opening = true;
                self.fresh = false;
                self.superseding = false;
                self.build_time = None;
                self.overran = Duration::ZERO;
                self.wanted();
                let _ = reply.send(self.revision);
            }
            Cmd::Edit(f, kind, reply) => {
                let r = self.edit(f, kind);
                let _ = reply.send(r);
            }
            Cmd::Rebuild => {
                self.held = None;
                self.wanted();
            }
            Cmd::ComputeAll => {
                self.held = None;
                self.fresh = true;
                self.wanted();
            }
            Cmd::Request { op, fields, with_doc, asked } => self.request(op, fields, with_doc, asked),
            Cmd::CancelRequests(of) => self.cancel_requests(of),
            Cmd::CancelBuild => self.cancel_build(),
            Cmd::Fit(ask) => {
                self.pause_fit();
                self.fit = Some(ask);
                self.fit_at = Some(Instant::now() + REFINE_AFTER);
            }
            Cmd::Hurry => self.hurry = self.flight.is_some(),
            Cmd::Env(env) => {
                let now = |name: &str| self.cmd.env.iter().find(|(k, _)| k == name).and_then(|(_, v)| v.to_str());
                if env.iter().any(|(name, v)| now(name) != v.as_deref()) {
                    self.cmd.env.retain(|(k, _)| env.iter().all(|(name, _)| k != name));
                    self.cmd.env.extend(env.into_iter().filter_map(|(name, v)| Some((name.into(), v?.into()))));
                    self.renew = self.worker.is_some();
                }
            }
            Cmd::KillWorker => {
                if let Some(w) = self.worker.as_mut() {
                    w.kill();
                }
            }
            Cmd::BodyIds(reply) => {
                let _ = reply.send(self.doc.as_ref().and_then(|d| d.get("bodyIds").cloned()));
            }
            Cmd::Shutdown => {}
        }
    }

    fn edit(&mut self, f: EditFn, kind: Kind) -> Edited {
        let Some(d) = self.doc.as_mut() else { return Err("no document is open".into()) };
        let before = d.clone();
        let r = catch_unwind(AssertUnwindSafe(|| f(d)))
            .unwrap_or_else(|p| Err(format!("the edit panicked: {}", panic_text(&*p))));
        if let Err(e) = r {
            *d = before;
            return Err(e);
        }
        if *d == before {
            return Ok(None);
        }
        if kind == Kind::Held {
            self.unbuilt.get_or_insert(before);
            return Ok(Some(self.revision));
        }
        let base = self.unbuilt.take().unwrap_or(before);
        if doc::builds_same(&base, d) {
            return Ok(Some(self.revision));
        }
        self.revision += 1;
        if kind == Kind::Whole {
            self.whole = self.revision;
        }
        self.drop_fit();
        self.wanted();
        Ok(Some(self.revision))
    }

    fn request(&mut self, op: String, mut fields: Map<String, Value>, with_doc: bool, asked: Asked) {
        if with_doc {
            let given = fields.remove("document");
            let Some(d) = given.as_ref().and_then(Value::as_object).or(self.doc.as_ref()) else {
                let _ = asked.reply.send(Err(refused("no document is open")));
                return;
            };
            let built = if fields.contains_key("sketch") { Cow::Borrowed(d) } else { doc::built(d) };
            let sent = doc::sent(&built);
            fields.insert("document".into(), Value::Object(sent));
        }
        self.pause_refine();
        self.pause_fit();
        let Some(worker) = self.worker.as_mut() else {
            let _ = asked.reply.send(Err(refused("the engine is restarting, try again in a moment")));
            return self.start_again();
        };
        self.next_id += 1;
        let id = format!("rq{}", self.next_id);
        fields.insert("op".into(), json!(op));
        fields.insert("id".into(), json!(id));
        let text = serde_json::to_string(&fields).expect("a JSON map serializes");
        match worker.send(text.clone()) {
            Ok(()) => {
                self.requests.insert(id, Waiting { n: self.next_id, text, asked });
            }
            Err(e) => {
                let _ = asked.reply.send(Err(refused(format!("the engine did not take the request: {e}"))));
            }
        }
    }

    fn cancel_requests(&mut self, of: Requests) {
        if self.worker.is_none() {
            for (_, r) in self.requests.extract_if(|_, r| r.asked.of == of) {
                let _ = r.asked.reply.send(Err(Refused { message: "cancelled".into(), cancelled: true }));
            }
        }
        let theirs = self.requests.iter().filter(|(_, r)| r.asked.of == of);
        let targets: Vec<String> = theirs.map(|(id, _)| id.clone()).collect();
        for target in targets {
            self.send_cancel(target, STOP_GRACE);
        }
    }

    /// Asks the worker to stop `target`. The kernel cannot interrupt every call, so a worker that has not answered
    /// after `grace` is killed and a new one started.
    fn send_cancel(&mut self, target: String, grace: Duration) {
        let Some(worker) = self.worker.as_mut() else { return };
        self.next_id += 1;
        let text = json!({"op": "cancel", "id": format!("cx{}", self.next_id), "target": target}).to_string();
        let _ = worker.send(text);
        let at = Instant::now() + grace;
        self.cancelled.entry(target).and_modify(|t| *t = at.min(*t)).or_insert(at);
    }

    /// The edits waiting behind the rebuild are dropped with it, as FundaCAD 1's Cancel also stopped its queue; an
    /// edit made after the stop builds as usual.
    fn cancel_build(&mut self) {
        let through = self.revision;
        self.refine_at = None;
        self.drop_fit();
        let dropped = std::mem::take(&mut self.dirty);
        if dropped {
            self.edit_at = None;
            self.fresh = false;
        }
        let Some(f) = self.flight.as_mut() else {
            if dropped {
                self.held = None;
                self.emit(Event::Stopped { revision: through });
            }
            return;
        };
        let id = f.id.clone();
        if f.stopped.replace(through).is_none() {
            self.send_cancel(id, STOP_GRACE);
        }
    }

    /// A one-shot request's reply. Only `importing` progress is passed on, as [`Event::Stage`].
    fn answer(&mut self, id: &str, m: Message) {
        let Message::Text(t) = m else { return };
        let v: Value = match serde_json::from_str(&t) {
            Ok(v) => v,
            Err(e) => {
                if let Some(r) = self.requests.remove(id) {
                    let _ = r.asked.reply.send(Err(refused(format!("unreadable reply: {e}"))));
                }
                return;
            }
        };
        if let Some(status) = v.get("status") {
            if status == "importing" {
                let label = v.get("label").and_then(Value::as_str).unwrap_or_default().to_owned();
                let pct = v.get("pct").and_then(Value::as_i64).unwrap_or(-1);
                self.emit(Event::Stage { label, pct });
            }
            return;
        }
        let Some(r) = self.requests.remove(id) else { return };
        let answer = if v.get("ok").and_then(Value::as_bool) == Some(true) {
            match v.get("result") {
                Some(Value::Object(m)) => Ok(m.clone()),
                _ => Ok(Map::new()),
            }
        } else {
            let message = v.pointer("/error/message").and_then(Value::as_str).unwrap_or("the engine refused it");
            Err(Refused {
                message: message.to_owned(),
                cancelled: v.get("cancelled").and_then(Value::as_bool) == Some(true),
            })
        };
        let _ = r.asked.reply.send(answer);
    }

    /// Sends the next rebuild when the worker is free and the document moved.
    fn pump(&mut self) {
        if self.renew && self.flight.is_none() && self.fitting.is_none() && self.requests.is_empty() {
            self.renew_worker();
        }
        if self.dirty {
            self.supersede();
        }
        if self.flight.is_some() || !self.dirty || self.worker.is_none() {
            return;
        }
        self.send_rebuild(false);
    }

    fn send_rebuild(&mut self, refine: bool) {
        self.refine_at = None;
        let Some(doc) = self.doc.as_ref() else { return };
        let doc = doc::built(doc);
        let doc = doc.as_ref();
        self.next_id += 1;
        let id = format!("fc{}", self.next_id);
        let common = |req: &mut Map<String, Value>| {
            req.insert("tolerance".into(), json!(self.tolerance));
            req.insert("known".into(), self.cache.known());
            req.insert("binary".into(), json!(true));
            req.insert("chunked".into(), json!(true));
            if !refine {
                req.insert("draft".into(), json!(true));
            }
            if TIMING.load(Ordering::Relaxed) {
                req.insert("timing".into(), json!(true));
            }
        };
        let delta = self.held.as_ref().and_then(|h| Some((h.revision, h.delta_to(doc)?)));
        let mut req = Map::new();
        req.insert("op".into(), json!(if self.fresh { "computeAll" } else { "rebuild" }));
        req.insert("id".into(), json!(id));
        let full = delta.is_none();
        match delta {
            Some((base, ops)) => {
                req.insert("baseRevision".into(), json!(base));
                req.insert("revision".into(), json!(self.revision));
                req.insert("ops".into(), ops);
            }
            None => {
                req.insert("document".into(), Value::Object(doc::sent(doc)));
                req.insert("revision".into(), json!(self.revision));
            }
        }
        common(&mut req);
        let text = serde_json::to_string(&req).expect("a JSON map serializes");
        let held = Held::of(doc, self.revision);
        let edit_at = self.edit_at.take().unwrap_or_else(Instant::now);
        let worker = self.worker.as_mut().expect("checked above");
        if let Err(e) = worker.send(text) {
            // Refused before a byte was written: over the frame limit.
            if e.kind() == ErrorKind::InvalidInput {
                self.dirty = false;
                self.superseding = false;
                let message = format!("the document is too large to send to the engine: {e}");
                return self.emit(Event::Failed { revision: self.revision, message, feature_id: None });
            }
            // The reader reports the worker's end, which restarts it and sends this again.
            if refine {
                return;
            }
            self.edit_at = Some(edit_at);
            self.lone = false;
            self.superseding = false;
            return;
        }
        self.held = Some(held);
        self.unbuilt = None;
        self.dirty = false;
        let replaces = std::mem::take(&mut self.superseding);
        self.hurry = false;
        self.flight = Some(Flight {
            id,
            revision: self.revision,
            load: self.loads,
            edit_at,
            sent_at: Instant::now(),
            full,
            stopped: None,
            superseded: false,
            replaces,
            lone: std::mem::take(&mut self.lone),
            answering: false,
            refine,
            fresh: self.fresh,
            streamed: 0,
            assembly: Assembly::default(),
            bytes: 0,
            frames: 0,
            decode: Duration::ZERO,
            answer_at: None,
        });
    }

    /// The worker does one job at a time, so a request would wait out the full mesh of a draft.
    fn pause_refine(&mut self) {
        let Some(f) = self.flight.as_mut().filter(|f| f.refine) else { return };
        if f.stopped.is_some() || f.superseded || f.answering {
            return;
        }
        f.superseded = true;
        let id = f.id.clone();
        self.send_cancel(id, YIELD_GRACE);
    }

    /// Asks for the owed size search once nothing else waits for the engine, else looks again later.
    fn send_fit(&mut self) {
        self.fit_at = None;
        let Some(ask) = self.fit.as_ref() else { return };
        let busy = self.dirty || self.flight.is_some() || self.refine_at.is_some() || !self.requests.is_empty();
        let Some(worker) = self.worker.as_mut().filter(|_| !busy) else {
            self.fit_at = Some(Instant::now() + REFINE_AFTER);
            return;
        };
        self.next_id += 1;
        let id = format!("ft{}", self.next_id);
        let ask = json!({"op": "blendFit", "id": id, "document": ask.doc, "feature": ask.feature_id});
        if worker.send(ask.to_string()).is_ok() {
            self.fitting = Some(id);
        }
    }

    /// Stops a running size search for work someone waits for, it starts over once the engine rests.
    fn pause_fit(&mut self) {
        let Some(target) = self.fitting.take() else { return };
        self.fit_at = Some(Instant::now() + REFINE_AFTER);
        self.send_cancel(target, YIELD_GRACE);
    }

    fn drop_fit(&mut self) {
        self.pause_fit();
        self.fit = None;
        self.fit_at = None;
    }

    fn fitted(&mut self, m: Message) {
        let Message::Text(t) = m else { return };
        let v: Value = serde_json::from_str(&t).unwrap_or_default();
        if v.get("status").is_some() {
            return;
        }
        self.fitting = None;
        let Some(ask) = self.fit.take() else { return };
        let ok = v.get("ok").and_then(Value::as_bool) == Some(true);
        if let Some(Value::Object(refusal)) = v.pointer("/result/refusal").filter(|_| ok) {
            self.emit(Event::Fit { revision: ask.revision, refusal: refusal.clone() });
        }
    }

    /// When the rebuild in flight has run too long for the edit waiting. A computeAll would start from nothing again,
    /// so it runs on.
    fn overrun_at(&self) -> Option<Instant> {
        let f = self.flight.as_ref().filter(|_| self.dirty && self.worker.is_some())?;
        if f.stopped.is_some() || f.superseded || f.answering || f.refine || f.fresh {
            return None;
        }
        let limit = OVERRUN_FLOOR.max(self.build_time.unwrap_or_default().max(self.overran) * 2);
        let at = f.sent_at + limit;
        Some(if f.replaces && !self.hurry { at.max(self.changed_at + REFINE_AFTER) } else { at })
    }

    /// Cancels the rebuild in flight for the edit waiting, see [`Client`]. The cancelled reply sends the newest
    /// whole, since the worker may or may not have taken the cancelled delta.
    fn supersede(&mut self) {
        let overrun = self.overrun_at().is_some_and(|t| t <= Instant::now());
        let Some(f) = self.flight.as_mut() else { return };
        if f.stopped.is_some() || f.superseded || f.answering {
            return;
        }
        let ran = f.sent_at.elapsed();
        let young = (self.hurry || (!f.replaces && f.lone))
            && self.build_time.is_some_and(|b| ran + SUPERSEDE_COST < b.saturating_sub(SUPERSEDE_COST));
        if overrun {
            self.overran = ran;
        } else if !f.refine && !young {
            return;
        }
        f.superseded = true;
        let id = f.id.clone();
        self.send_cancel(id, YIELD_GRACE);
    }

    /// Ends the current rebuild without a mesh and has the document sent again, at the revision it is at.
    fn retry(&mut self, whole: bool) {
        self.hurry = false;
        if let Some(f) = self.flight.take() {
            // A stopped rebuild is not sent again, after a crash or a resync it ends as stopped.
            if let Some(revision) = f.stopped {
                self.held = None;
                self.fresh &= !f.fresh;
                return self.emit(Event::Stopped { revision });
            }
            if f.refine {
                self.held = None;
                if f.superseded && !self.dirty {
                    self.refine_at = Some(Instant::now() + REFINE_AFTER);
                }
                return;
            }
            self.edit_at = Some(self.edit_at.map_or(f.edit_at, |e| e.min(f.edit_at)));
        }
        if whole {
            self.held = None;
        }
        self.dirty = true;
    }

    fn frame(&mut self, m: Message, n: usize) {
        if let Some(id) = message_id(&m).as_ref().and_then(Value::as_str) {
            if self.cancelled.contains_key(id) && answers(&m) {
                self.cancelled.remove(id);
            }
            if self.requests.contains_key(id) {
                let id = id.to_owned();
                return self.answer(&id, m);
            }
            if self.fitting.as_deref() == Some(id) {
                return self.fitted(m);
            }
        }
        let Some(f) = self.flight.as_mut() else { return };
        if message_id(&m).as_ref().and_then(Value::as_str) != Some(f.id.as_str()) {
            return;
        }
        f.bytes += n;
        f.frames += 1;
        let t0 = Instant::now();
        match m {
            Message::Binary(bytes) => {
                f.answering = true;
                f.answer_at.get_or_insert(t0);
                let step = f.assembly.take_binary(&bytes, &self.cache);
                f.decode += t0.elapsed();
                match step {
                    Ok(Step::More)
                        if f.load == self.loads
                            && !f.refine
                            && !f.superseded
                            && f.stopped.is_none()
                            && f.assembly.bodies.len() > f.streamed =>
                    {
                        let bodies = f.assembly.bodies[f.streamed..].to_vec();
                        f.streamed = f.assembly.bodies.len();
                        let p = Event::Partial { revision: f.revision, bodies, total: f.assembly.manifest_len() };
                        self.emit(p);
                    }
                    Ok(Step::More) => {}
                    Ok(Step::Done) => self.finish(),
                    Err(e) => self.bad_reply(e),
                }
            }
            Message::Text(t) => {
                let v: Value = match serde_json::from_str(&t) {
                    Ok(v) => v,
                    Err(e) => return self.bad_reply(ReplyError::Corrupt(format!("unreadable reply: {e}"))),
                };
                if v.get("status").and_then(Value::as_str) == Some("building") {
                    if f.refine {
                        return;
                    }
                    let at = |k: &str| v.get(k).and_then(Value::as_i64).unwrap_or(-1);
                    let p = Event::Progress {
                        revision: f.revision,
                        phase: at("phase"),
                        feature: at("feature"),
                        meshed: at("meshed"),
                        mesh_total: at("meshTotal"),
                    };
                    return self.emit(p);
                }
                f.answer_at.get_or_insert(t0);
                if v.get("status").is_some() {
                    return;
                }
                if v.get("ok").and_then(Value::as_bool) != Some(true) {
                    if v.get("cancelled").and_then(Value::as_bool) == Some(true) {
                        if let Some(revision) = f.stopped {
                            self.fresh &= !f.fresh;
                            self.flight = None;
                            self.held = None;
                            return self.emit(Event::Stopped { revision });
                        }
                        self.superseding = f.superseded && !f.refine;
                        return self.retry(true);
                    }
                    let (revision, stopped, refine) = (f.revision, f.stopped, f.refine);
                    self.fresh &= !f.fresh;
                    self.flight = None;
                    let err = v.get("error");
                    let s = |k: &str| err.and_then(|e| e.get(k)).and_then(Value::as_str).map(str::to_owned);
                    let message = s("message").unwrap_or_else(|| "the rebuild failed".into());
                    if refine {
                        let _ = writeln!(io::stderr(), "[client] the full mesh failed: {message}");
                    } else {
                        self.emit(Event::Failed { revision, message, feature_id: s("feature_id") });
                    }
                    return self.stopped_past(revision, stopped);
                }
                let result = match v.get("result") {
                    Some(Value::Object(r)) => r.clone(),
                    _ => Map::new(),
                };
                if result.get("resync").and_then(Value::as_bool) == Some(true) {
                    return self.retry(true);
                }
                let step = f.assembly.take_text(result, &self.cache);
                f.decode += t0.elapsed();
                match step {
                    Ok(()) => self.finish(),
                    Err(e) => self.bad_reply(e),
                }
            }
        }
    }

    fn bad_reply(&mut self, e: ReplyError) {
        match e {
            ReplyError::StaleStub(_) => {
                self.cache.clear();
                self.retry(false);
            }
            ReplyError::Corrupt(message) => {
                let f = self.flight.take();
                let revision = f.as_ref().map_or(self.revision, |f| f.revision);
                self.held = None;
                if !f.as_ref().is_some_and(|f| f.refine) {
                    self.emit(Event::Failed { revision, message, feature_id: None });
                }
                self.stopped_past(revision, f.and_then(|f| f.stopped));
            }
        }
    }

    fn finish(&mut self) {
        let Some(f) = self.flight.take() else { return };
        self.hurry = false;
        self.fresh &= !f.fresh;
        if f.load != self.loads {
            return;
        }
        let opened = std::mem::take(&mut self.opening);
        let a = f.assembly;
        let ids = a.result.get("bodyIds").and_then(Value::as_object).filter(|_| f.revision >= self.whole);
        if let (Some(ids), Some(doc), Some(sent)) = (ids, self.doc.as_mut(), self.held.as_ref()) {
            // A restored version can have a map of its own or number by place.
            let stale = f.revision != self.revision || self.unbuilt.is_some();
            let current = doc.get("bodyIds");
            let complete = current.is_some_and(Value::is_object) || !a.result.contains_key("featureErrors");
            if complete && (!stale || (current == sent.body_ids() && !current.is_some_and(Value::is_null))) {
                fundacad_core::body_ids::learn(doc, ids, sent.features());
            }
        }
        self.cache.replace(&a.bodies);
        self.crashed_on = None;
        let now = Instant::now();
        if a.result.get("draft").and_then(Value::as_bool) == Some(true) && !f.refine && f.stopped.is_none() {
            self.refine_at = Some(now + REFINE_AFTER);
        }
        if !f.refine {
            self.overran = Duration::ZERO;
        }
        // An open, or a whole resend after a crash or resync, takes much longer than a drag's rebuild.
        if !opened && !f.refine && (!f.full || f.replaces) {
            let took = now - f.sent_at;
            self.build_time = Some(self.build_time.map_or(took, |b| (b * 3 + took) / 4));
        }
        let answer_at = f.answer_at.unwrap_or(now);
        let engine_ms = |k: &str| {
            let ms = a.result.get("engineTiming")?.get(k)?.as_f64()?;
            Duration::try_from_secs_f64(ms / 1000.0).ok()
        };
        let (engine_build, engine_mesh) = (engine_ms("buildMs"), engine_ms("meshMs"));
        let mesh = Mesh {
            revision: f.revision,
            bodies: a.bodies,
            fresh: a.fresh,
            computed_all: f.fresh,
            result: a.result,
            timing: Timing {
                total: now - f.edit_at,
                queued: f.sent_at - f.edit_at,
                engine: now - f.sent_at - f.decode,
                decode: f.decode,
                bytes: f.bytes,
                frames: f.frames,
                full_send: f.full,
                first_byte: answer_at.saturating_duration_since(f.sent_at),
                transfer: now.saturating_duration_since(answer_at),
                engine_build,
                engine_mesh,
            },
        };
        let _ = writeln!(io::stderr(), "[client] {mesh}");
        self.emit(Event::Mesh(Arc::new(mesh)));
        self.stopped_past(f.revision, f.stopped);
    }

    /// A stopped rebuild that ended another way, as a mesh that came before the cancel: the edits the stop dropped
    /// after it still end, as stopped.
    fn stopped_past(&self, revision: u64, stopped: Option<u64>) {
        if let Some(through) = stopped.filter(|t| *t > revision) {
            self.emit(Event::Stopped { revision: through });
        }
    }

    fn stalled_at(&self) -> Option<Instant> {
        self.worker.as_ref()?.stalled_at(self.write_grace)
    }

    /// One of the requests may be what it stopped over, so none goes to the next worker.
    fn worker_stalled(&mut self) {
        for (id, r) in self.requests.drain() {
            let message = ENDED_OVER.to_owned();
            let _ = r.asked.reply.send(Err(Refused { message, cancelled: self.cancelled.contains_key(&id) }));
        }
        self.worker_ended("it left its input unread".into(), Some("it stopped taking requests"));
    }

    /// `cause` is told in place of how the process ended, for one this ends itself.
    fn worker_ended(&mut self, why: String, cause: Option<&str>) {
        let Some(w) = self.worker.take() else { return };
        let (how, tail) = w.reap();
        let cancelled = std::mem::take(&mut self.cancelled);
        let _ = writeln!(io::stderr(), "[client] worker ended: {how} ({why})");
        self.held = None;
        self.superseding = false;
        // A search that took the engine down is not asked for again.
        if self.fitting.take().is_some() || cancelled.keys().any(|id| id.starts_with("ft")) {
            self.fit = None;
        }
        for (id, r) in std::mem::take(&mut self.requests) {
            let stopped = cancelled.contains_key(&id);
            if cause.is_some() && !stopped {
                self.requests.insert(id, r);
                continue;
            }
            let message = ENDED_OVER.to_owned();
            let _ = r.asked.reply.send(Err(Refused { message, cancelled: stopped }));
        }
        if let Some(f) = self.flight.take().filter(|f| !f.refine || f.stopped.is_some()) {
            if self.crashed_on == Some(f.revision) && f.stopped.is_none() {
                self.emit(Event::Failed {
                    revision: f.revision,
                    message: "the geometry kernel crashed on this operation".into(),
                    feature_id: None,
                });
            } else {
                self.crashed_on = Some(f.revision);
                self.flight = Some(f);
                self.retry(true);
            }
        }
        self.emit(Event::WorkerRestarted { cause: cause.map_or(how, str::to_owned), stderr_tail: tail });
        if self.worker_started.elapsed() > HEALTHY_AFTER {
            self.restart_delay = RESTART_FLOOR;
        }
        self.restart_at = Some(Instant::now() + self.restart_delay);
        self.restart_delay = (self.restart_delay * 2).min(RESTART_CEILING);
    }

    fn renew_worker(&mut self) {
        if let Some(w) = self.worker.take() {
            w.reap();
            self.held = None;
            self.cancelled.clear();
            self.start_worker();
        }
    }

    fn start_worker(&mut self) {
        self.renew = false;
        self.generation += 1;
        match Worker::spawn(&self.cmd, self.generation, self.tx.clone()) {
            Ok(mut w) => {
                let mut waiting: Vec<&Waiting> = self.requests.values().collect();
                waiting.sort_by_key(|r| r.n);
                for r in waiting {
                    let _ = w.send(r.text.clone());
                }
                self.worker = Some(w);
                self.worker_started = Instant::now();
                self.failed_starts = 0;
            }
            Err(e) => {
                for (_, r) in self.requests.drain() {
                    let _ = r.asked.reply.send(Err(refused("the engine did not start again")));
                }
                self.failed_starts += 1;
                if self.failed_starts < START_TRIES {
                    self.restart_at = Some(Instant::now() + self.restart_delay);
                    self.restart_delay = (self.restart_delay * 2).min(RESTART_CEILING);
                } else if std::mem::take(&mut self.dirty) {
                    self.edit_at = None;
                    self.fresh = false;
                    let message = format!("the engine did not start: {e}");
                    self.emit(Event::Failed { revision: self.revision, message, feature_id: None });
                }
                self.emit(Event::WorkerStartFailed(e.to_string()));
            }
        }
    }

    /// Tries a worker that was given up once more, now that something wants it.
    fn start_again(&mut self) {
        if self.worker.is_none() && self.restart_at.is_none() {
            self.restart_at = Some(Instant::now());
        }
    }
}

/// Whether the message is a job's answer, and no progress frame.
fn answers(m: &Message) -> bool {
    match m {
        Message::Binary(_) => true,
        Message::Text(t) => serde_json::from_str::<Value>(t).map_or(true, |v| v.get("status").is_none()),
    }
}

fn panic_text(p: &(dyn Any + Send)) -> String {
    p.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| p.downcast_ref::<String>().cloned()).unwrap_or_default()
}
