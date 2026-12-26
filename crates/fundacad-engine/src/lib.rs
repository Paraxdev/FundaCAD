//! The engine worker: one request loop shared by every transport. Heavy ops run one at a time on a job thread, while
//! `cancel` and `ping` answer on the read path so they are heard during a job. Geometry sits behind [`Jobs`], so this
//! crate builds and tests without OpenCASCADE.

mod doc_state;
pub mod live;
pub mod sandbox;
pub mod stdio;
pub mod supervise;
pub mod sysmem;
#[cfg(feature = "ws")]
pub mod ws;

pub use doc_state::DocState;
pub use supervise::{Budget, Clocks};

use fundacad_protocol::{
    build_phase, envelope, import_stage, send_reply, CancelToken, JobResult, Limits, Message, ReplyOptions,
};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, VecDeque};
use std::io;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

static BUILD: std::sync::OnceLock<Value> = std::sync::OnceLock::new();

/// The source this executable was built from, answered in `ping` so a client holding two engines can tell whether they
/// build alike. Set by the executable: a build script here would recompile fundacad-geom on every commit.
pub fn set_build(json: &str) {
    if let Ok(build @ Value::Object(_)) = serde_json::from_str(json) {
        let _ = BUILD.set(build);
    }
}

pub fn build() -> Option<&'static Value> {
    BUILD.get()
}

fn pong() -> Value {
    let mut pong = json!({ "pong": true });
    if let Some(build) = BUILD.get() {
        pong["build"] = build.clone();
    }
    pong
}

/// Where replies go. A stream's messages must reach the client back to back,
/// so a transport sends the whole iterator under one lock.
pub trait Outbox: Send + Sync + 'static {
    fn send(&self, msgs: &mut dyn Iterator<Item = Message>) -> io::Result<()>;
}

/// What a running job reports, read by the progress ticker.
#[derive(Debug, Default)]
pub struct Progress {
    phase: AtomicI64,
    feature: AtomicI64,
    meshed: AtomicI64,
    mesh_total: AtomicI64,
    stage: AtomicI64,
    stage_done: AtomicI64,
    stage_total: AtomicI64,
    beats: AtomicU64,
    /// The request asked for `engineTiming`, so meshing notes when it began.
    timed: AtomicBool,
    /// The rebuild said `draft`: a coarse mesh of a heavy body will do, and the reply says so when it holds one.
    pub draft: AtomicBool,
    mesh_at: OnceLock<Instant>,
}

impl Progress {
    /// Feature `index` is running.
    pub fn feature(&self, index: i64) {
        self.feature.store(index, Ordering::Relaxed);
        self.enter(build_phase::FEATURE);
    }

    /// Any phase but meshing, which [`Progress::meshing`] enters.
    pub fn phase(&self, phase: i64) {
        self.enter(phase);
    }

    /// Meshing phase: `meshed` of `total` bodies that really need meshing.
    pub fn meshing(&self, meshed: i64, total: i64) {
        self.meshed.store(meshed, Ordering::Relaxed);
        self.mesh_total.store(total, Ordering::Relaxed);
        self.enter(build_phase::MESHING);
    }

    fn enter(&self, phase: i64) {
        if phase != build_phase::FEATURE {
            self.feature.store(-1, Ordering::Relaxed);
        }
        if phase != build_phase::MESHING {
            self.meshed.store(-1, Ordering::Relaxed);
            self.mesh_total.store(-1, Ordering::Relaxed);
        }
        if phase == build_phase::MESHING && self.timed.load(Ordering::Relaxed) {
            let _ = self.mesh_at.set(Instant::now());
        }
        self.phase.store(phase, Ordering::Relaxed);
        self.tick();
    }

    /// An import's [`fundacad_protocol::import_stage`], `done` of `total`, or
    /// a total of -1 when the stage has no fraction. Not proof of life: a
    /// sampler thread reports it while the kernel call it watches may be wedged.
    pub fn stage(&self, stage: i64, done: i64, total: i64) {
        self.stage_done.store(done, Ordering::Relaxed);
        self.stage_total.store(total, Ordering::Relaxed);
        self.stage.store(stage, Ordering::Relaxed);
    }

    /// Proof of life for the stall watchdog, from a phase with no feature or
    /// body counter to report (an export write, a pair sweep).
    pub fn tick(&self) {
        self.beats.fetch_add(1, Ordering::Relaxed);
    }

    pub fn beats(&self) -> u64 {
        self.beats.load(Ordering::Relaxed)
    }

    fn reset(&self) {
        self.phase.store(build_phase::PREPARING, Ordering::Relaxed);
        self.feature.store(-1, Ordering::Relaxed);
        self.meshed.store(-1, Ordering::Relaxed);
        self.mesh_total.store(-1, Ordering::Relaxed);
        self.stage(-1, -1, -1);
    }
}

pub struct JobContext {
    pub cancel: CancelToken,
    pub progress: Arc<Progress>,
}

/// The geometry side of the engine.
pub trait Jobs: Send + 'static {
    /// Rebuild `doc` and mesh it. `known` maps body id to the etag the client
    /// already holds, `fresh` bypasses every cache (`computeAll`).
    fn rebuild(
        &mut self,
        doc: &Value,
        tolerance: f64,
        known: &Map<String, Value>,
        fresh: bool,
        ctx: &JobContext,
    ) -> JobResult;

    /// Any other heavy op. The default refuses it as an unknown op.
    fn run(&mut self, op: &str, _req: &Map<String, Value>, _ctx: &JobContext) -> JobResult {
        error_result(&format!("unknown op: {op}"))
    }

    /// What the running job is inside, for the reply to a job reaped as stalled.
    fn doing() -> Option<String>
    where
        Self: Sized,
    {
        None
    }

    /// No document holds anything here any more: free what was kept for them. False when that cannot be done now
    /// without waiting, the engine asks again before its next job.
    fn release(&mut self) -> bool {
        true
    }
}

pub fn error_result(message: &str) -> JobResult {
    let mut m = Map::new();
    m.insert("error".into(), json!({ "message": message }));
    JobResult::Json(m)
}

struct Running {
    id: Value,
    client: u64,
    doc: String,
    op: String,
    cancel: CancelToken,
    serial: u64,
}

/// A request not yet taken by the job thread, so its own client can withdraw
/// it and another client can be told what it is waiting behind.
struct Waiting {
    ticket: u64,
    client: u64,
    doc: String,
    id: Value,
    op: String,
    out: Arc<dyn Outbox>,
}

/// How an engine supervises its jobs.
#[derive(Debug, Clone, Copy, Default)]
pub struct EngineOptions {
    /// How long a cancelled job may keep running before it is answered as
    /// cancelled and abandoned. None leaves that to a supervising process.
    pub cancel_grace: Option<Duration>,
    pub clocks: Clocks,
    /// Answer `testSleep`, see [`supervise::test_sleep`].
    pub test_ops: bool,
    /// End the process with [`EXIT_BREACH`] after answering a stalled or overstaying job, instead of abandoning its
    /// thread: a kernel call that never returns keeps OpenCASCADE's shared thread pool, and every later job stalls too.
    pub exit_on_breach: bool,
}

/// The exit code of a worker that ended itself over a stalled job, which its
/// supervisor restarts without reporting a crash.
pub const EXIT_BREACH: i32 = 75;

impl EngineOptions {
    pub fn from_env() -> EngineOptions {
        EngineOptions {
            cancel_grace: None,
            clocks: Clocks::from_env(),
            test_ops: supervise::test_ops_enabled(),
            exit_on_breach: false,
        }
    }
}

/// Makes the jobs of a replacement job thread.
pub type Respawn<J> = Arc<dyn Fn() -> J + Send + Sync>;

/// What every job thread of one engine shares. There is one live job thread;
/// an abandoned one keeps only its running job and never takes another.
struct Pool<J> {
    rx: Mutex<mpsc::Receiver<Work>>,
    running: Arc<Mutex<Option<Running>>>,
    waiting: Arc<Mutex<Vec<Waiting>>>,
    ended: Arc<Mutex<Vec<Ended>>>,
    respawn: Option<Respawn<J>>,
    opts: EngineOptions,
    serial: AtomicU64,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

fn spawn_job_thread<J: Jobs>(pool: Arc<Pool<J>>, mut jobs: J) {
    let spawned = std::thread::Builder::new().name("engine-jobs".into()).spawn(move || {
        let mut docs = Docs::new();
        let abandoned = Arc::new(AtomicBool::new(false));
        let mut owed = false;
        while !abandoned.load(Ordering::SeqCst) {
            let work = lock(&pool.rx).recv();
            // Before any job: a job queued ahead of the End marker must not keep an ended document's memory.
            forget_ended(&pool, &mut jobs, &mut docs, &mut owed);
            match work {
                Err(_) => return,
                Ok(Work::End) => {}
                Ok(Work::Job(q)) if q.closed.load(Ordering::SeqCst) => {}
                Ok(Work::Job(q)) => run_one(&pool, &mut jobs, &mut docs, q, &abandoned),
            }
        }
    });
    if let Err(e) = spawned {
        eprintln!("[engine] cannot start a job thread: {e}");
    }
}

/// Answers job `serial` between freeing its slot and starting a fresh job thread, so a later cancel misses it and no
/// queued reply overtakes it.
fn abandon<J: Jobs>(pool: &Arc<Pool<J>>, abandoned: &AtomicBool, serial: u64, answer: impl FnOnce()) {
    let Some(make) = pool.respawn.clone() else { return answer() };
    abandoned.store(true, Ordering::SeqCst);
    clear_running(pool, serial);
    answer();
    spawn_job_thread(pool.clone(), make());
}

fn clear_running<J>(pool: &Pool<J>, serial: u64) {
    let mut running = lock(&pool.running);
    if running.as_ref().is_some_and(|r| r.serial == serial) {
        *running = None;
    }
}

enum Work {
    Job(Queued),
    /// Wakes an idle job thread to drop what it holds for ended documents.
    End,
}

/// A client's ended document, or every document of the client.
type Ended = (u64, Option<String>);

fn ends(ended: &[Ended], client: u64, doc: &str) -> bool {
    ended.iter().any(|(c, d)| *c == client && d.as_deref().map_or(true, |d| d == doc))
}

/// `owed` carries a release the jobs could not make yet, until it is made or a named document holds something again.
/// A client that names no document (the MCP's live rebuild) never ends one, so it never keeps the caches held.
fn forget_ended<J: Jobs>(pool: &Pool<J>, jobs: &mut J, docs: &mut Docs, owed: &mut bool) {
    let ended = std::mem::take(&mut *lock(&pool.ended));
    let unnamed = |docs: &Docs| docs.keys().all(|(_, doc)| doc.is_empty());
    if !ended.is_empty() {
        docs.retain(|(client, doc), held| held.holds() && !ends(&ended, *client, doc));
        *owed = unnamed(docs);
    }
    if *owed {
        *owed = unnamed(docs) && !jobs.release();
    }
}

/// The document a request belongs to, `""` for a client that names none.
fn doc_of(req: &Map<String, Value>) -> String {
    req.get("doc").and_then(Value::as_str).unwrap_or("").to_owned()
}

struct Queued {
    req: Map<String, Value>,
    client: u64,
    out: Arc<dyn Outbox>,
    closed: Arc<AtomicBool>,
    ticket: u64,
    /// Whether the client was sent a `queued` frame, and so is owed `started`.
    announced: bool,
}

/// Each client's held documents, so a delta is never applied to a document another client or another of the client's
/// documents sent under the same revision number.
type Docs = HashMap<(u64, String), DocState>;

/// One engine: a job thread and the read path in front of it. All clients share the job thread and caches, so every
/// connection's jobs run one at a time; progress, cancel and the held document stay with the requesting client.
pub struct Engine {
    jobs: mpsc::Sender<Work>,
    running: Arc<Mutex<Option<Running>>>,
    /// Locked before `running` wherever both are held.
    waiting: Arc<Mutex<Vec<Waiting>>>,
    ended: Arc<Mutex<Vec<Ended>>>,
    /// The documents clients ended last, whose late requests are answered cancelled instead of run.
    gone: Mutex<VecDeque<(u64, String)>>,
    next_ticket: AtomicU64,
    out: Arc<dyn Outbox>,
    next_client: AtomicU64,
    never_closed: Arc<AtomicBool>,
    live: Mutex<live::LiveSession>,
}

/// The connection is the live session identity.
fn conn_id(client: u64) -> String {
    format!("c{client:x}")
}

const PROGRESS_EVERY: Duration = Duration::from_secs(1);

impl Engine {
    /// An engine with the default clocks and no respawn: a job that overstays
    /// is answered, and the jobs behind it wait for its thread.
    pub fn start<J: Jobs>(jobs: J, out: Arc<dyn Outbox>) -> Engine {
        Engine::start_with(jobs, None, EngineOptions::default(), out)
    }

    /// `respawn` makes the jobs of the job thread that replaces one abandoned
    /// after a stall, a timeout or an ignored cancel.
    pub fn start_with<J: Jobs>(
        jobs: J,
        respawn: Option<Respawn<J>>,
        opts: EngineOptions,
        out: Arc<dyn Outbox>,
    ) -> Engine {
        let (tx, rx) = mpsc::channel::<Work>();
        let running: Arc<Mutex<Option<Running>>> = Arc::default();
        let waiting: Arc<Mutex<Vec<Waiting>>> = Arc::default();
        let ended: Arc<Mutex<Vec<Ended>>> = Arc::default();
        let pool = Arc::new(Pool {
            rx: Mutex::new(rx),
            running: running.clone(),
            waiting: waiting.clone(),
            ended: ended.clone(),
            respawn,
            opts,
            serial: AtomicU64::new(1),
        });
        spawn_job_thread(pool, jobs);
        Engine {
            jobs: tx,
            running,
            waiting,
            ended,
            gone: Mutex::default(),
            next_ticket: AtomicU64::new(1),
            out,
            next_client: AtomicU64::new(1),
            never_closed: Arc::new(AtomicBool::new(false)),
            live: Mutex::new(live::LiveSession::monotonic().with_start_grace(start_grace())),
        }
    }

    /// A client whose replies go to `out`. Its cancel reaches only its own jobs, and dropping it drops its queued jobs
    /// and cancels its running one, as closing a connection does.
    pub fn client(self: &Arc<Self>, out: Arc<dyn Outbox>) -> Client {
        Client {
            engine: self.clone(),
            id: self.next_client.fetch_add(1, Ordering::Relaxed),
            out,
            closed: Arc::new(AtomicBool::new(false)),
        }
    }

    /// One incoming message, answered to the outbox the engine started with.
    pub fn handle(&self, msg: Message) {
        self.handle_for(0, &self.out, &self.never_closed, msg);
    }

    fn handle_for(&self, client: u64, out: &Arc<dyn Outbox>, closed: &Arc<AtomicBool>, msg: Message) {
        let reply = |text: String| {
            let _ = out.send(&mut std::iter::once(Message::Text(text)));
        };
        let Message::Text(text) = msg else {
            reply(envelope::err(&Value::Null, "requests are JSON text", None));
            return;
        };
        let req: Map<String, Value> = match serde_json::from_str(&text) {
            Ok(Value::Object(m)) => m,
            Ok(_) => {
                reply(envelope::bad_json("a request is a JSON object"));
                return;
            }
            Err(e) => {
                reply(envelope::bad_json(&e.to_string()));
                return;
            }
        };
        let id = req.get("id").cloned().unwrap_or(Value::Null);
        match req.get("op").and_then(Value::as_str) {
            Some("cancel") => {
                let hit = self.cancel(client, req.get("target"));
                reply(envelope::cancel_ack(&id, hit));
            }
            Some("ping") => reply(envelope::ok(&id, &pong())),
            Some("doc_end") => match (req.get("doc").and_then(Value::as_str), truthy(req.get("all"))) {
                (_, true) => reply(envelope::doc_end_ack(&id, self.end_docs(client, None, true))),
                (Some(doc), false) => reply(envelope::doc_end_ack(&id, self.end_docs(client, Some(doc), true))),
                (None, false) => reply(envelope::err(&id, "doc_end names a doc or all", None)),
            },
            Some(op) if live::is_session_op(op) => {
                let mut session = self.live.lock().unwrap_or_else(|p| p.into_inner());
                match live::session_reply(&mut session, &conn_id(client), op, &req) {
                    Ok(res) => reply(envelope::ok(&id, &res)),
                    Err(message) => reply(envelope::err(&id, &message, None)),
                }
            }
            op => {
                let doc = doc_of(&req);
                if !doc.is_empty() && lock(&self.gone).iter().any(|(c, d)| *c == client && *d == doc) {
                    reply(envelope::cancelled(&id));
                    return;
                }
                let ticket = self.next_ticket.fetch_add(1, Ordering::Relaxed);
                let behind = self.blocker(client);
                // Sent before the job is queued, so it can never follow the job's own reply.
                if let Some(b) = &behind {
                    reply(envelope::queued(&id, b));
                }
                lock(&self.waiting).push(Waiting {
                    ticket,
                    client,
                    doc,
                    id: id.clone(),
                    op: op.unwrap_or("").to_string(),
                    out: out.clone(),
                });
                let queued = Queued {
                    req,
                    client,
                    out: out.clone(),
                    closed: closed.clone(),
                    ticket,
                    announced: behind.is_some(),
                };
                if self.jobs.send(Work::Job(queued)).is_err() {
                    lock(&self.waiting).retain(|w| w.ticket != ticket);
                    reply(envelope::err(&id, "the engine job thread is gone", None));
                }
            }
        }
    }

    /// The other client's job a new request from `client` will wait behind, if
    /// any: `{who, name?, op}`, `who` being the app, an assistant or a session.
    fn blocker(&self, client: u64) -> Option<Value> {
        let (other, op) = {
            let waiting = lock(&self.waiting);
            let running = lock(&self.running);
            match running.as_ref() {
                Some(r) if r.client != client => (r.client, r.op.clone()),
                _ => waiting.iter().find(|w| w.client != client).map(|w| (w.client, w.op.clone()))?,
            }
        };
        let mut who = lock(&self.live).role_of(&conn_id(other));
        if let Value::Object(m) = &mut who {
            m.insert("op".into(), Value::String(op));
        }
        Some(who)
    }

    /// Cancels `client`'s running job (only if it is `target`, when given), or withdraws its queued request `target`
    /// and answers it cancelled. Another client's job is never touched.
    fn cancel(&self, client: u64, target: Option<&Value>) -> bool {
        let target = target.filter(|t| !t.is_null());
        let mut waiting = lock(&self.waiting);
        if let Some(r) = lock(&self.running).as_ref() {
            if r.client == client && target.map_or(true, |t| *t == r.id) {
                r.cancel.cancel();
                return true;
            }
        }
        let Some(t) = target else { return false };
        let Some(pos) = waiting.iter().position(|w| w.client == client && w.id == *t) else {
            return false;
        };
        let w = waiting.remove(pos);
        drop(waiting);
        let _ = w.out.send(&mut std::iter::once(Message::Text(envelope::cancelled(&w.id))));
        true
    }
}

impl Engine {
    /// Ends `client`'s document `doc`, or all of its documents: the running job is cancelled, queued ones are
    /// withdrawn (and answered cancelled when `answer`), and the job thread drops what it holds for them once the
    /// running job is done. Returns how many jobs it ended.
    fn end_docs(&self, client: u64, doc: Option<&str>, answer: bool) -> usize {
        let hit = |c: u64, d: &str| c == client && doc.map_or(true, |x| x == d);
        let mut waiting = lock(&self.waiting);
        let mut ended = 0;
        let mut docs: Vec<String> = vec![];
        if let Some(r) = lock(&self.running).as_ref().filter(|r| hit(r.client, &r.doc)) {
            r.cancel.cancel();
            docs.push(r.doc.clone());
            ended += 1;
        }
        let (withdrawn, kept): (Vec<Waiting>, Vec<Waiting>) =
            std::mem::take(&mut *waiting).into_iter().partition(|w| hit(w.client, &w.doc));
        *waiting = kept;
        drop(waiting);
        ended += withdrawn.len();
        if answer {
            for w in &withdrawn {
                let _ = w.out.send(&mut std::iter::once(Message::Text(envelope::cancelled(&w.id))));
            }
        }
        let mut gone = lock(&self.gone);
        match (doc, answer) {
            (Some(d), _) => remember_gone(&mut gone, client, d),
            (None, true) => {
                for d in docs.iter().chain(withdrawn.iter().map(|w| &w.doc)) {
                    remember_gone(&mut gone, client, d);
                }
            }
            (None, false) => gone.retain(|(c, _)| *c != client),
        }
        drop(gone);
        lock(&self.ended).push((client, doc.map(str::to_owned)));
        let _ = self.jobs.send(Work::End);
        ended
    }
}

/// Enough for every document a session closes before a late request of one arrives.
const GONE_KEPT: usize = 64;

fn remember_gone(gone: &mut VecDeque<(u64, String)>, client: u64, doc: &str) {
    if doc.is_empty() || gone.iter().any(|(c, d)| *c == client && d == doc) {
        return;
    }
    if gone.len() >= GONE_KEPT {
        gone.pop_front();
    }
    gone.push_back((client, doc.to_owned()));
}

/// One connection's handle on a shared [`Engine`].
pub struct Client {
    engine: Arc<Engine>,
    id: u64,
    out: Arc<dyn Outbox>,
    closed: Arc<AtomicBool>,
}

impl Client {
    pub fn handle(&self, msg: Message) {
        self.engine.handle_for(self.id, &self.out, &self.closed, msg);
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::SeqCst);
        self.engine.end_docs(self.id, None, false);
        let who = conn_id(self.id);
        let mut session = self.engine.live.lock().unwrap_or_else(|p| p.into_inner());
        session.release(&who);
        session.leave(&who);
    }
}

fn run_one<J: Jobs>(pool: &Arc<Pool<J>>, jobs: &mut J, docs: &mut Docs, q: Queued, abandoned: &Arc<AtomicBool>) {
    let Queued { req, client, out, ticket, announced, .. } = q;
    let out = &out;
    let id = req.get("id").cloned().unwrap_or(Value::Null);
    let op = req.get("op").and_then(Value::as_str).unwrap_or("").to_string();
    let doc = doc_of(&req);
    let cancel = CancelToken::new();
    let serial = pool.serial.fetch_add(1, Ordering::SeqCst);
    {
        let mut waiting = lock(&pool.waiting);
        // Gone means its client withdrew it, and that cancel already answered it.
        let Some(pos) = waiting.iter().position(|w| w.ticket == ticket) else {
            return;
        };
        waiting.remove(pos);
        *lock(&pool.running) =
            Some(Running { id: id.clone(), client, doc: doc.clone(), op: op.clone(), cancel: cancel.clone(), serial });
    }
    if announced {
        let _ = out.send(&mut std::iter::once(Message::Text(envelope::started(&id))));
    }

    let progress = Arc::new(Progress::default());
    let timed = matches!(op.as_str(), "rebuild" | "computeAll") && truthy(req.get("timing"));
    progress.timed.store(timed, Ordering::Relaxed);
    progress.draft.store(truthy(req.get("draft")), Ordering::Relaxed);
    progress.reset();
    let ctx = JobContext { cancel: cancel.clone(), progress: progress.clone() };
    let claimed = Arc::new(AtomicBool::new(false));
    let ticking = Arc::new(AtomicBool::new(true));
    let on_breach = {
        let pool = pool.clone();
        let abandoned = abandoned.clone();
        let out = out.clone();
        move |reply: Message| {
            let answer = || {
                let _ = out.send(&mut std::iter::once(reply));
            };
            if pool.opts.exit_on_breach {
                answer();
                std::process::exit(EXIT_BREACH);
            }
            abandon(&pool, &abandoned, serial, answer)
        }
    };
    let watchdog = spawn_watchdog(
        WatchedJob {
            id: id.clone(),
            frames: match op.as_str() {
                "rebuild" | "computeAll" => Frames::Building,
                "import" => Frames::Importing,
                _ => Frames::None,
            },
            progress,
            ticking: ticking.clone(),
            claimed: claimed.clone(),
            cancel: cancel.clone(),
            out: out.clone(),
            doing: J::doing,
            watchdog: supervise::Watchdog::new(pool.opts.clocks.budget(&op, &req), pool.opts.cancel_grace),
        },
        on_breach,
    );

    if pool.opts.test_ops {
        supervise::test_hold(&op, &ctx);
    }
    let job_at = Instant::now();
    let dispatched = catch_unwind(AssertUnwindSafe(|| match op.as_str() {
        _ if cancel.is_cancelled() => error_result("cancelled"),
        "rebuild" | "computeAll" => {
            let tolerance = req.get("tolerance").and_then(Value::as_f64).unwrap_or(0.1);
            let empty = Map::new();
            let fresh = op == "computeAll";
            // computeAll resends every body, so the client's etags are ignored.
            let known = req.get("known").and_then(Value::as_object).filter(|_| !fresh).unwrap_or(&empty);
            match docs.entry((client, doc.clone())).or_default().apply(&req, fresh) {
                Some(doc) => jobs.rebuild(doc, tolerance, known, fresh, &ctx),
                None => {
                    let mut m = Map::new();
                    m.insert("resync".into(), Value::Bool(true));
                    JobResult::Json(m)
                }
            }
        }
        "" => error_result("a request needs an op"),
        supervise::TEST_SLEEP_OP if pool.opts.test_ops => supervise::test_sleep(&req, &ctx),
        other => jobs.run(other, &req, &ctx),
    }));
    let result = dispatched.unwrap_or_else(|panic| {
        // The held copy may be half patched, so the client's next delta asks for a resync.
        docs.remove(&(client, doc.clone()));
        panicked(&op, &*panic)
    });

    let answered_elsewhere = claimed.swap(true, Ordering::SeqCst);
    ticking.store(false, Ordering::SeqCst);
    watchdog.thread().unpark();
    let _ = watchdog.join();
    if answered_elsewhere {
        clear_running(pool, serial);
        return;
    }
    let result = if cancel.is_cancelled() {
        let mut m = Map::new();
        if let Value::Object(c) = envelope::cancelled_result() {
            m = c;
        }
        JobResult::Json(m)
    } else {
        result
    };
    let result = if timed { with_timing(result, job_at, ctx.progress.mesh_at.get().copied()) } else { result };
    let opts = ReplyOptions { binary: truthy(req.get("binary")), chunked: truthy(req.get("chunked")) };
    let encoded = catch_unwind(AssertUnwindSafe(|| {
        let mut reply = send_reply(id.clone(), result, opts, Some(cancel), Limits::default());
        // Frees the slot just before the last message: a stream checks its cancel
        // token between chunks, and a cancel reaches that token only through the slot.
        let mut answer = std::iter::from_fn(|| {
            let m = reply.next();
            if reply.is_done() {
                clear_running(pool, serial);
            }
            m
        });
        let _ = out.send(&mut answer);
    }));
    clear_running(pool, serial);
    if let Err(panic) = encoded {
        let mut reply = send_reply(id, panicked(&op, &*panic), ReplyOptions::default(), None, Limits::default());
        let _ = out.send(&mut std::iter::from_fn(|| reply.next()));
    }
}

/// `engineTiming` on a rebuild's result, asked for with `"timing": true`: milliseconds building features and meshing
/// with assembly after.
fn with_timing(result: JobResult, job_at: Instant, mesh_at: Option<Instant>) -> JobResult {
    let end = Instant::now();
    let mesh_at = mesh_at.unwrap_or(end).clamp(job_at, end);
    let ms = |d: Duration| (d.as_secs_f64() * 1e5).round() / 100.0;
    let timing = json!({"buildMs": ms(mesh_at - job_at), "meshMs": ms(end - mesh_at)});
    match result {
        JobResult::Mesh(mut m) => {
            m.fields.insert("engineTiming".into(), timing);
            JobResult::Mesh(m)
        }
        JobResult::Json(mut m) if !m.contains_key("error") => {
            m.insert("engineTiming".into(), timing);
            JobResult::Json(m)
        }
        other => other,
    }
}

/// The answer to a job that panicked; the job thread lives on and takes the next request.
fn panicked(op: &str, panic: &(dyn std::any::Any + Send)) -> JobResult {
    let why = panic
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "no message".into());
    error_result(&format!("the engine failed inside {op}: {why}"))
}

fn truthy(v: Option<&Value>) -> bool {
    fundacad_protocol::pyjson::truthy(v)
}

/// Which progress frames a job streams while it runs.
#[derive(Clone, Copy, PartialEq)]
enum Frames {
    None,
    Building,
    Importing,
}

struct WatchedJob {
    id: Value,
    frames: Frames,
    progress: Arc<Progress>,
    ticking: Arc<AtomicBool>,
    /// Set by whoever answers the request first, the job or its watchdog.
    claimed: Arc<AtomicBool>,
    cancel: CancelToken,
    out: Arc<dyn Outbox>,
    doing: fn() -> Option<String>,
    watchdog: supervise::Watchdog,
}

/// Streams a rebuild's progress and ends a job that stalls, overruns its wall clock or ignores a cancel past grace.
fn spawn_watchdog(
    mut job: WatchedJob,
    on_breach: impl FnOnce(Message) + Send + 'static,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let step = Duration::from_millis(50);
        let mut last_frame = std::time::Instant::now();
        while job.ticking.load(Ordering::SeqCst) {
            // Parked rather than slept: the job unparks it when it ends and joins it before replying, so a sleep
            // would hold every reply until the step ran out.
            std::thread::park_timeout(step);
            if !job.ticking.load(Ordering::SeqCst) {
                break;
            }
            let breach = job.watchdog.poll(
                job.progress.beats.load(Ordering::Relaxed),
                job.cancel.is_cancelled(),
                std::time::Instant::now(),
            );
            if let Some(breach) = breach {
                if job.claimed.swap(true, Ordering::SeqCst) {
                    return;
                }
                let doing = match breach {
                    supervise::Breach::Stalled(_) => (job.doing)(),
                    _ => None,
                };
                if !matches!(breach, supervise::Breach::IgnoredCancel) {
                    eprintln!(
                        "[engine] {} {breach:?} in {}, abandoning its job thread",
                        job.id,
                        doing.as_deref().unwrap_or("an unnamed phase")
                    );
                }
                job.cancel.cancel();
                let text = envelope::reply_for(&job.id, &breach.result_in(doing.as_deref()));
                on_breach(Message::Text(text));
                return;
            }
            if job.frames == Frames::None || last_frame.elapsed() < PROGRESS_EVERY {
                continue;
            }
            last_frame = std::time::Instant::now();
            if !job.ticking.load(Ordering::SeqCst) {
                break;
            }
            let p = &job.progress;
            let frame = if job.frames == Frames::Building {
                envelope::building_in(
                    &job.id,
                    p.phase.load(Ordering::Relaxed),
                    p.feature.load(Ordering::Relaxed),
                    p.meshed.load(Ordering::Relaxed),
                    p.mesh_total.load(Ordering::Relaxed),
                )
            } else {
                let stage = p.stage.load(Ordering::Relaxed);
                if stage < 0 {
                    continue;
                }
                let pct =
                    import_stage::pct(p.stage_done.load(Ordering::Relaxed), p.stage_total.load(Ordering::Relaxed));
                envelope::importing(&job.id, stage, import_stage::label(stage), pct)
            };
            let _ = job.out.send(&mut std::iter::once(Message::Text(frame)));
        }
    })
}

/// Overridable so a test of the start-up wait does not sit through the real grace.
fn start_grace() -> f64 {
    std::env::var("FUNDACAD_ENGINE_START_GRACE_S").ok().and_then(|v| v.parse().ok()).unwrap_or(live::START_GRACE)
}

#[cfg(test)]
mod tests;
