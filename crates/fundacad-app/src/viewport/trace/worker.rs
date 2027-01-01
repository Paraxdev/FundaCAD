//! The thread that owns the tracer, after FundaCAD 1's frames/tracer.rs: made by `start`, traced in
//! TRACE_BUDGET slices, a panic or GPU fault caught and reported, let go after IDLE_DISPOSE_MS out of the mode.

#[cfg(test)]
#[path = "worker_tests.rs"]
mod tests;

use super::avail::{self, Avail};
use super::feed;
use super::prefs::{TracePrefs, TracerPref};
use super::start::{self, Fail, Made, Make, Start, Step};
use super::state::{FIRST_SAMPLE_TIMEOUT_MS, IDLE_DISPOSE_MS};
use super::ways::{self, Bad, Card, Failed, Verdict, Ways};
use crate::viewport::lights::Flags;
use crate::viewport::material::Finish;
use crate::viewport::near::Grid;
use crate::viewport::relief::Raised;
use crate::viewport::scene::Body;
use fundacad_core::qos;
use fundacad_tracer::{
    Bloom, Camera, Denoiser, Look, Quality, Refusal, Sampling, Tracer, TracerOptions, Tuning, CPU_WARM_LIMIT,
};
use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const TRACE_BUDGET: Duration = Duration::from_millis(12);
/// Once a view has rested, this much tracing between two gaps, so the GPU idles less. The slices stay short, commands
/// are only read between them.
const RESTED_RUN: Duration = Duration::from_millis(40);
const RESTED_AFTER: Duration = Duration::from_millis(400);
/// While the view keeps changing each frame is one short slice, so the picture follows the camera a frame sooner.
const MOVING_BUDGET: Duration = Duration::from_millis(4);
/// A view change this recent counts as moving.
const MOVING_FOR: Duration = Duration::from_millis(100);
/// Between slices, so the GPU is never held flat out and the viewport's own frames get through.
const SLICE_GAP: Duration = Duration::from_millis(4);
#[cfg(test)]
const CREATE_LIMIT: Duration = Duration::from_secs(60);
/// FundaCAD 1's probeNative gave up after 8 s, which is when the mode says that the driver is late.
const LATE_AFTER: Duration = Duration::from_secs(8);
/// A driver that hung for this long under Auto gets the software adapter beside it.
const STAND_IN_AFTER: Duration = Duration::from_secs(60);
/// A software tracer's first sample, once its kernels are compiled.
const CPU_LIMIT: Duration = Duration::from_secs(120);
/// How often a tracer on its way is looked for.
const START_POLL: Duration = Duration::from_millis(20);
const DENOISE_POLL: Duration = Duration::from_millis(16);
/// A Save picture's slice, longer than the view's as nothing waits on its frames.
const PICTURE_SLICE: Duration = Duration::from_millis(40);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Run {
    Trace,
    /// Out of the trace for a while (moving, a section, a sketch): the tracer and its meshes are kept.
    Pause,
    /// Out of the mode: the tracer is let go after IDLE_DISPOSE_MS.
    Off,
}

/// What of the view's values keeps the samples, beside their count and the time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Denoising {
    pub quality: Quality,
    pub tuning: Tuning,
    pub sampling: Sampling,
    /// The sample the denoise starts at while more come, 0 to wait for the last.
    pub start: u32,
}

impl Denoising {
    pub fn of(l: &super::limits::Limits) -> Self {
        Denoising { quality: l.denoise.quality(), tuning: l.tuning(), sampling: l.sampling(), start: l.denoise_start }
    }

    fn give(&self, t: &mut Tracer) {
        t.set_denoise(self.quality);
        t.set_denoise_tuning(self.tuning);
        t.set_sampling(self.sampling);
        t.set_early_denoise(self.start);
    }
}

#[derive(Clone, Default)]
pub struct Dressed {
    pub body: Arc<Body>,
    /// What its material's Displacement made of it, traced in its place.
    pub raised: Option<Arc<Raised>>,
    pub near: Option<Arc<Grid>>,
    pub finish: Option<Finish>,
    pub flags: Flags,
    pub faces: feed::Faces,
    /// How far it stands from its place.
    pub at: glam::Vec3,
    pub printed: bool,
}

impl Dressed {
    fn traced(&self) -> &Body {
        self.raised.as_ref().map_or(&self.body, |r| &r.body.source)
    }
}

pub enum Cmd {
    Bodies(Vec<Dressed>),
    Camera(Camera),
    Look(Look),
    Room(feed::Lighting),
    Denoise(Denoising),
    /// Seconds after which a still view settles with the samples it has, 0 for none.
    TimeLimit(u32),
    Bloom(Option<Bloom>),
    /// The samples a still view settles at, kept with the samples so far.
    Cap(u32),
    Size(u32, u32),
    Run(Run),
    /// Tags the frames traced after the commands before it.
    Mark(u64),
    /// Lets the tracer go and probes again where the new choice runs.
    Tracer(TracerPref),
    /// Starts again after a refusal that can be tried again.
    Retry,
    /// Render's Save picture, traced beside the view and denoised once at the end.
    Picture(super::picture::Request),
    CancelPicture(u64),
    All(Vec<Cmd>),
}

pub struct Frame {
    pub pixels: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub samples: u32,
    pub mark: u64,
    pub denoised: bool,
    /// At the cap with nothing more coming: denoised, denoise off, or the denoise failed.
    pub settled: bool,
    pub seq: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Status {
    pub denoiser: Option<Denoiser>,
    pub denoise_error: Option<String>,
    /// The view's last sample is in and its denoise runs.
    pub denoising: bool,
    pub fault: Option<String>,
    pub faults: u32,
    pub adapter: String,
    pub cpu: bool,
    /// The largest buffer the tracer binds, 0 before one was made.
    pub buffer_limit: u64,
    /// The tracer's `Tracer::kernels`, none before it opened.
    pub kernels: Vec<bool>,
}

#[derive(Default)]
pub struct Shared {
    pub frame: Mutex<Option<Arc<Frame>>>,
    pub status: Mutex<Status>,
    pub picture: Mutex<Option<super::picture::Status>>,
    /// The picture cancelled last, which the worker drops at its next look.
    pub cancelled: std::sync::atomic::AtomicU64,
}

pub struct Worker {
    tx: Mutex<Sender<Cmd>>,
    pub shared: Arc<Shared>,
}

impl Worker {
    pub fn send(&self, c: Cmd) {
        let _ = self.tx.lock().unwrap_or_else(|p| p.into_inner()).send(c);
    }

    pub fn frame(&self) -> Option<Arc<Frame>> {
        self.shared.frame.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    pub fn status(&self) -> Status {
        self.shared.status.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }
}

static WORKER: OnceLock<Worker> = OnceLock::new();
static PREF: Mutex<Option<TracerPref>> = Mutex::new(None);

/// Where tracers are made, the saved choice until `set_pref`.
pub fn pref() -> TracerPref {
    *PREF.lock().unwrap_or_else(|p| p.into_inner()).get_or_insert_with(|| TracePrefs::load().tracer)
}

pub fn set_pref(p: TracerPref) {
    let was = PREF.lock().unwrap_or_else(|e| e.into_inner()).replace(p);
    if was != Some(p) {
        worker().send(Cmd::Tracer(p));
    } else {
        retry();
    }
}

/// Starts the tracer again once it stopped or was refused for a reason that may be gone.
pub fn retry() {
    if avail::claim_retry() {
        worker().send(Cmd::Retry);
    }
}

/// The one tracer thread, started on first use, which probes this machine at once.
pub fn worker() -> &'static Worker {
    WORKER.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Shared::default());
        let s = shared.clone();
        let p = pref();
        // Tests never make a GPU device: the mode stays greyed as probing.
        if cfg!(test) {
            return Worker { tx: Mutex::new(tx), shared };
        }
        if let Err(e) = std::thread::Builder::new().name("tracer".into()).spawn(move || run(rx, s, p)) {
            avail::set(Avail::Refused { class: None, storage: None, text: e.to_string() });
        }
        Worker { tx: Mutex::new(tx), shared }
    })
}

/// A tracer on the GPU, given up on after `limit`.
/// FUNDACAD_TRACER=software keeps the BVH path on a ray query adapter, off refuses, both for measuring.
pub(crate) fn create(limit: Duration) -> Result<Tracer, Refusal> {
    start::launch(|| make(false))?.recv_timeout(limit).map_err(|e| match e {
        RecvTimeoutError::Timeout => {
            Refusal::Device(format!("the graphics driver did not make a device within {} s", limit.as_secs()))
        }
        RecvTimeoutError::Disconnected => Refusal::Device("the tracer panicked while starting".into()),
    })?
}

static FAILED: Failed = Failed::new();

fn avoid_rays(key: &str) -> bool {
    ways::avoids_rays(&FAILED, crate::settings::user_dir(), &super::checked::full_key(key))
}

impl Card for Tracer {
    fn uses_rays(&self) -> bool {
        self.path() == fundacad_tracer::Path::RayQuery
    }

    fn key(&self) -> String {
        super::checked::key(self)
    }
}

fn make(cpu: bool) -> Result<Tracer, Refusal> {
    let mode = std::env::var("FUNDACAD_TRACER").unwrap_or_default();
    if mode == "off" {
        return Err(Refusal::Device("the native tracer is off (FUNDACAD_TRACER=off)".into()));
    }
    Tracer::new(TracerOptions { software: mode == "software", cpu, avoid_rays: Some(avoid_rays), ..Default::default() })
}

/// An attempt of `Start`. WARP compiles the kernels for minutes at their first dispatch, so a software tracer comes
/// out of it with its kernels run and its self check passed.
fn make_ready(cpu: bool) -> Result<Tracer, Fail> {
    let mut t = make(cpu).map_err(Fail::Refused)?;
    if t.on_cpu() {
        // A phone starts no second process of the app.
        let key = super::checked::key(&t);
        if !cfg!(any(target_os = "android", target_os = "ios")) && !super::checked::passed(&key) {
            // The trial takes minutes of every core, so a start does not repeat a failed one unless asked again.
            static ASKED: AtomicBool = AtomicBool::new(false);
            if let Some(f) = super::checked::failed(&key).filter(|_| !ASKED.swap(true, Ordering::Relaxed)) {
                return Err(f);
            }
            log::info!("tracer: {} is tried in a process of its own first", t.adapter());
            super::trial::run().inspect_err(|f| super::checked::remember_failed(&key, f))?;
        }
        ready(&mut t)?;
    }
    Ok(t)
}

fn ready(t: &mut Tracer) -> Result<(), Fail> {
    log::info!("tracer: the kernels compile on {}", t.adapter());
    warm(t)?;
    self_check(t).map_err(cpu_failed)
}

/// Whether the software adapter gets ready and draws right, which is remembered.
pub(super) fn try_cpu() -> Result<(), Fail> {
    ready(&mut make(true).map_err(Fail::Refused)?)
}

/// A check that never got to a picture says nothing about the drawing, so it can be tried again.
fn cpu_failed(bad: Bad) -> Fail {
    match bad {
        Bad::Drew(why) => Fail::CpuDrew(why),
        Bad::Stopped(why) => Fail::WarmUp(why),
    }
}

fn gpu_failed(bad: Bad) -> Fail {
    Fail::Refused(match bad {
        Bad::Drew(why) => Refusal::SelfCheck(why),
        Bad::Stopped(why) => Refusal::Device(why),
    })
}

fn warm(t: &mut Tracer) -> Result<(), Fail> {
    let started = Instant::now();
    let took = t.warm_up(CPU_WARM_LIMIT).map_err(|e| Fail::WarmUp(not_warm(&e, started.elapsed(), CPU_WARM_LIMIT)))?;
    log::info!("tracer: the software adapter compiled its kernels in {:.0} s", took.as_secs_f64());
    Ok(())
}

/// Why the kernels are not ready: the wait ran out, or the adapter failed with `e` before that.
fn not_warm(e: &str, took: Duration, limit: Duration) -> String {
    if took >= limit {
        format!("the software adapter did not compile the kernels within {} minutes", limit.as_secs() / 60)
    } else {
        format!("the software adapter could not compile the kernels, {e}")
    }
}

/// Traced on `t` itself, which needs no second device. A software tracer's pass is remembered for its adapter,
/// driver, kernels and this build.
fn self_check(t: &mut Tracer) -> Result<(), Bad> {
    let remembered = t.on_cpu().then(|| super::checked::key(t));
    if remembered.as_deref().is_some_and(super::checked::passed) {
        log::info!("tracer: the self check passed before on {}", t.adapter());
        return Ok(());
    }
    let c = t.self_check_here().map_err(Bad::Stopped)?;
    if !c.passed {
        log::warn!("tracer: self check on {} ({:?}) drew {}", t.adapter(), t.path(), c.report());
        let why = format!("the self check drew {:.1} off where {:.1} is allowed", c.diff, c.threshold);
        return Err(Bad::Drew(why));
    }
    if let Some(key) = &remembered {
        super::checked::remember(key);
    }
    Ok(())
}

struct Wanted {
    bodies: Vec<Dressed>,
    camera: Option<Camera>,
    look: Option<Look>,
    room: feed::Lighting,
    denoise: Denoising,
    bloom: Option<Bloom>,
    cap: u32,
    time_limit: u32,
    size: (u32, u32),
}

struct Loop {
    shared: Arc<Shared>,
    tracer: Option<Tracer>,
    /// The probe's tracer, kept for the first trace so it does not make a second device.
    spare: Option<Tracer>,
    wanted: Wanted,
    running: bool,
    /// The time this restart has traced for, against the time limit.
    spent: Duration,
    /// Traced since the last gap.
    run: Duration,
    /// A command came since the last slice, so a settled picture is resolved again.
    poked: bool,
    mark: u64,
    traced_mark: u64,
    off_since: Option<Instant>,
    trace_since: Option<Instant>,
    checked: bool,
    ways: Ways,
    check: fn(&mut Tracer) -> Result<(), Bad>,
    /// `tracer` or `spare` came ready from the software adapter, its self check passed.
    from_cpu: bool,
    start: Start<Tracer>,
    /// No tracer or choice yet, so a refusal only greys the mode.
    quiet: bool,
    /// The samples, denoised, settled, generation and mark of the frame sent last.
    published: Option<(u32, bool, bool, u64, u64)>,
    seq: u64,
    faults: u32,
    prof: Option<super::prof::WorkerProf>,
    /// The last camera change, the view counts as moving for MOVING_FOR after it.
    moved_at: Option<Instant>,
    pref: TracerPref,
    /// A tracer choice came, so the machine is probed again.
    reprobe: bool,
    /// The choice the last probe ran for, so toggling back and forth before it starts probes nothing.
    probed: Option<TracerPref>,
    /// The GPU failed its self check under Auto, so tracers are made on the CPU until the GPU is tried again.
    use_cpu: bool,
    /// The GPU is tried again after an idle dispose, and given up for the session once it failed twice.
    gpu_fails: u8,
    /// A Save picture waiting for the tracer, then the one being traced.
    picture_wanted: Option<super::picture::Request>,
    picture: Option<Taking>,
    /// Bodies or the room came while a picture ran, held back so it is not restarted or relit halfway.
    deferred: bool,
}

/// A Save picture being traced.
struct Taking {
    id: u64,
    p: fundacad_tracer::Picture,
    best: u32,
    stalled: u32,
    started: Instant,
    time_limit: u32,
}

/// Whether `spent` used up a limit of `seconds`, 0 for none.
pub fn out_of_time(spent: Duration, seconds: u32) -> bool {
    seconds > 0 && spent >= Duration::from_secs(seconds.into())
}

/// Whether the GPU gets its gap after `run` of tracing without one.
fn gap_due(resting: bool, run: Duration) -> bool {
    !resting || run >= RESTED_RUN
}

/// A view out of time ends at the samples it has. Note: the tracer drops a finished picture once its cap goes above
/// the samples taken, so the cap may not go up and come down again.
fn cap_in_time(w: &Wanted, spent: Duration, samples: u32) -> u32 {
    if samples > 0 && out_of_time(spent, w.time_limit) {
        samples.min(w.cap)
    } else {
        w.cap
    }
}

fn run(rx: Receiver<Cmd>, shared: Arc<Shared>, pref: TracerPref) {
    qos::set(qos::Class::Waited);
    if let Some(dir) = crate::settings::user_dir().map(|d| fundacad_tracer::oidn::dir_in(&d)).filter(|d| d.is_dir()) {
        if let Err(e) = fundacad_tracer::oidn::load(&dir) {
            log::warn!("tracer: Open Image Denoise did not load: {e}");
        }
    }
    let mut l = Loop::new(shared, pref);
    while let Err(p) = catch_unwind(AssertUnwindSafe(|| serve(&rx, &mut l))) {
        log::warn!("tracer thread panicked: {}", panic_text(p.as_ref()));
        (l.tracer, l.spare) = (None, None);
        l.clear_frame();
        avail::set(Avail::Fault);
    }
}

fn serve(rx: &Receiver<Cmd>, l: &mut Loop) {
    loop {
        if std::mem::take(&mut l.reprobe) {
            let mut cmds = Vec::new();
            rx.try_iter().for_each(|c| flatten(c, &mut cmds));
            cmds.into_iter().for_each(|c| l.take(c));
            if l.probed != Some(l.pref) {
                l.probed = Some(l.pref);
                l.probe();
            }
            continue;
        }
        let wait = l.wait();
        let mut cmds = Vec::new();
        match rx.recv_timeout(wait) {
            Ok(c) => {
                for c in std::iter::once(c).chain(rx.try_iter()) {
                    flatten(c, &mut cmds);
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {}
        }
        let stepped = catch_unwind(AssertUnwindSafe(|| {
            for c in cmds {
                l.take(c);
            }
            if l.reprobe {
                return;
            }
            l.step_start();
            let now = avail::get();
            if now == Avail::Ready {
                return l.step();
            }
            l.tracer = None;
            l.spare = None;
            // A picture asked for while the tracer starts waits for it.
            if !now.starting() || l.picture.is_some() {
                l.abandon_picture();
            }
        }));
        if let Err(p) = stepped {
            l.fault(panic_text(p.as_ref()));
        }
    }
}

fn flatten(c: Cmd, into: &mut Vec<Cmd>) {
    match c {
        Cmd::All(cs) => cs.into_iter().for_each(|c| flatten(c, into)),
        c => into.push(c),
    }
}

impl Loop {
    fn new(shared: Arc<Shared>, pref: TracerPref) -> Self {
        Self::making(shared, pref, Arc::new(make_ready))
    }

    fn making(shared: Arc<Shared>, pref: TracerPref, make: Make<Tracer>) -> Self {
        Loop {
            shared,
            tracer: None,
            spare: None,
            wanted: Wanted {
                bodies: Vec::new(),
                camera: None,
                look: None,
                room: Default::default(),
                denoise: Denoising::of(&super::limits::DEFAULT),
                bloom: None,
                cap: super::state::CAP,
                time_limit: 0,
                size: (0, 0),
            },
            spent: Duration::ZERO,
            run: Duration::ZERO,
            running: false,
            poked: false,
            mark: 0,
            traced_mark: 0,
            off_since: None,
            trace_since: None,
            checked: false,
            ways: Ways::new(&FAILED, crate::settings::user_dir()),
            check: self_check,
            from_cpu: false,
            start: Start::new(make, start::Limits { late: LATE_AFTER, stand_in: STAND_IN_AFTER }),
            quiet: true,
            published: None,
            seq: 0,
            faults: 0,
            prof: super::prof::on().then(super::prof::WorkerProf::new),
            moved_at: None,
            pref,
            reprobe: true,
            probed: None,
            use_cpu: false,
            gpu_fails: 0,
            picture_wanted: None,
            picture: None,
            deferred: false,
        }
    }

    /// Until the next command, or until a moving view comes to rest so it traces at full quality again at once.
    fn wait(&self) -> Duration {
        if self.start.waiting() && self.tracer.is_none() {
            return START_POLL;
        }
        if self.busy() {
            return Duration::ZERO;
        }
        match (self.tracer.as_ref().is_some_and(|t| t.moving()), self.moved_at) {
            (true, Some(at)) => MOVING_FOR.saturating_sub(at.elapsed()),
            _ => Duration::from_millis(250),
        }
    }

    fn busy(&self) -> bool {
        let picture = self.picture_wanted.is_some() || self.picture.is_some();
        picture || self.running && avail::get() == Avail::Ready && self.tracer.as_ref().is_none_or(|t| !self.settled(t))
    }

    fn settled(&self, t: &Tracer) -> bool {
        t.done()
            && !t.denoising()
            && (t.denoised() || self.wanted.denoise.quality == Quality::Off || t.denoise_error().is_some())
    }

    fn take(&mut self, c: Cmd) {
        self.poked = true;
        // Note: the camera, look, bloom and denoise go to the view's own fields, a picture holds its own copies. The
        // scene and the environment are shared, so their changes wait for the picture.
        let picturing = self.picture.is_some() || self.picture_wanted.is_some();
        let t = self.tracer.as_mut();
        match c {
            Cmd::Bodies(b) => {
                self.wanted.bodies = b;
                match t {
                    Some(_) if picturing => self.deferred = true,
                    Some(t) => send_bodies(t, &self.wanted.bodies),
                    None => {}
                }
            }
            Cmd::Camera(c) => {
                self.moved_at = Some(Instant::now());
                self.wanted.camera = Some(c);
                if let Some(t) = t {
                    t.set_camera(c);
                }
            }
            Cmd::Look(l) => {
                self.wanted.look = Some(l.clone());
                if let Some(t) = t {
                    t.set_look(l);
                }
            }
            Cmd::Room(r) => {
                if r != self.wanted.room {
                    self.wanted.room = r;
                    match t {
                        Some(_) if picturing => self.deferred = true,
                        Some(t) => t.set_environment(Some(feed::environment_of(r))),
                        None => {}
                    }
                }
            }
            Cmd::Denoise(d) => {
                self.wanted.denoise = d;
                if let Some(t) = t {
                    d.give(t);
                }
            }
            Cmd::TimeLimit(s) => {
                self.wanted.time_limit = s;
                if let Some(t) = t {
                    t.set_cap(cap_in_time(&self.wanted, self.spent, t.samples()));
                }
            }
            Cmd::Bloom(b) => {
                self.wanted.bloom = b;
                if let Some(t) = t {
                    t.set_bloom(b);
                }
                // A held frame keeps its key through a bloom change, so it has to go out again.
                self.published = None;
            }
            Cmd::Cap(c) => {
                self.wanted.cap = c;
                if let Some(t) = t {
                    t.set_cap(cap_in_time(&self.wanted, self.spent, t.samples()));
                }
            }
            Cmd::Size(w, h) => self.wanted.size = (w.max(1), h.max(1)),
            Cmd::Run(r) => {
                self.running = r == Run::Trace;
                if !self.running {
                    self.trace_since = None;
                }
                if r == Run::Off {
                    self.off_since.get_or_insert_with(Instant::now);
                } else {
                    self.off_since = None;
                }
            }
            Cmd::Mark(m) => self.mark = m,
            Cmd::Tracer(p) => {
                if p != self.pref {
                    self.pref = p;
                    self.reprobe = true;
                    self.quiet = false;
                }
            }
            Cmd::Retry => {
                self.probed = None;
                self.reprobe = true;
                self.quiet = false;
            }
            Cmd::Picture(r) => {
                self.picture = None;
                self.end_picture();
                self.picture_wanted = Some(r);
            }
            Cmd::CancelPicture(id) => self.drop_picture(id),
            Cmd::All(cs) => cs.into_iter().for_each(|c| self.take(c)),
        }
    }

    /// Starts a tracer where the choice runs. The mode stays up through a probe that follows a working one,
    /// so changing the choice while tracing does not drop to Realtime unless the new choice is refused.
    fn probe(&mut self) {
        self.tracer = None;
        self.spare = None;
        self.checked = false;
        self.use_cpu = false;
        self.gpu_fails = 0;
        self.faults = 0;
        self.published = None;
        self.clear_frame();
        if avail::get() != Avail::Ready {
            avail::set(Avail::Probing);
        }
        self.start.begin(self.pref);
    }

    fn step_start(&mut self) {
        // A picture under way keeps its tracer to the end.
        if self.tracer.is_some() && (self.picture.is_some() || self.picture_wanted.is_some()) {
            return;
        }
        match self.start.poll(Instant::now()) {
            Step::Idle => {}
            // A tracer remade while the mode is up keeps it up until its start takes long.
            Step::Wait(Avail::Probing) if avail::get() == Avail::Ready => {}
            Step::Wait(a) => {
                if avail::get() != a {
                    if a == Avail::Late {
                        log::warn!("tracer: the graphics driver made no device yet, still waiting");
                    }
                    avail::set(a);
                }
            }
            Step::Made(t, made) => self.made(t, made),
            Step::Failed(f) => self.refuse(f),
        }
    }

    fn made(&mut self, mut t: Tracer, made: Made) {
        if self.tracer.is_some() || self.spare.is_some() {
            // The stand in goes only once the GPU draws right.
            match self.ways.judge(&mut t, self.check) {
                Verdict::Good => {}
                Verdict::Again(why) => {
                    log::warn!("tracer: {why} with the GPU's ray queries, trying the own BVH on it");
                    drop(t);
                    return self.start.begin_behind(Instant::now());
                }
                Verdict::Bad(bad) => {
                    log::warn!("tracer: self check failed on the GPU, {}, staying on the CPU", bad.text());
                    self.gpu_fails += 1;
                    self.use_cpu = true;
                    return;
                }
            }
            self.checked = true;
        }
        self.note_adapter(&t);
        self.from_cpu = made == Made::Cpu;
        self.tracer = None;
        self.spare = Some(t);
        self.trace_since = None;
        self.published = None;
        self.faults = 0;
        self.quiet = false;
        avail::set(Avail::Ready);
    }

    fn refuse(&mut self, f: Fail) {
        let why = f.text();
        log::warn!("tracer: none, {why}");
        let a = f.avail();
        let told = matches!(a, Avail::Refused { class: Some("warmup" | "selfcheck"), .. });
        avail::set(a);
        if told || !self.quiet {
            avail::notice(crate::i18n::t_with("render.trace.couldNotStart", &[("reason", why.into())]));
        }
    }

    fn clear_frame(&self) {
        *self.shared.frame.lock().unwrap_or_else(|p| p.into_inner()) = None;
    }

    fn status(&self, f: impl FnOnce(&mut Status)) {
        f(&mut self.shared.status.lock().unwrap_or_else(|p| p.into_inner()));
    }

    fn step(&mut self) {
        // The view keeps tracing between the picture's slices, so it is not frozen while a long picture runs.
        // Past an edit held back for the picture it would trace the scene before it.
        if self.step_picture() && (!self.running || self.deferred) {
            return;
        }
        if !self.running {
            if self.off_since.is_some_and(|t| t.elapsed().as_secs_f64() * 1e3 > IDLE_DISPOSE_MS) {
                self.off_since = None;
                let retry = self.use_cpu && self.gpu_fails < 2;
                let on_cpu = self.tracer.as_ref().or(self.spare.as_ref()).is_some_and(Tracer::on_cpu);
                // A new software tracer would compile its kernels again for minutes, so it is kept.
                if on_cpu && !retry {
                    return;
                }
                self.tracer = None;
                self.spare = None;
                self.clear_frame();
                if retry {
                    self.use_cpu = false;
                    self.checked = false;
                }
            }
            return;
        }
        if self.tracer.is_none() && !self.open() {
            return;
        }
        let moving = self.moved_at.is_some_and(|at| at.elapsed() < MOVING_FOR);
        let t = self.tracer.as_mut().expect("opened above");
        // The samples taken while moving are cheaper, so a view that came to rest traces again even when they settled.
        let rested = t.moving() && !moving;
        t.set_moving(moving);
        if rested || self.traced_mark != self.mark {
            self.spent = Duration::ZERO;
        }
        t.set_cap(cap_in_time(&self.wanted, self.spent, t.samples()));
        let poked = std::mem::take(&mut self.poked) || rested;
        if !poked && self.traced_mark == self.mark {
            let t = self.tracer.as_mut().expect("opened above");
            if t.denoising() {
                t.poll_denoise();
                if t.denoising() {
                    std::thread::sleep(DENOISE_POLL);
                    return;
                }
            } else if self.published.is_some_and(|(_, _, settled, ..)| settled)
                && self.settled(self.tracer.as_ref().expect("opened above"))
            {
                return;
            }
        }
        let t = self.tracer.as_mut().expect("opened above");
        let (w, h) = self.wanted.size;
        if self.traced_mark != self.mark {
            self.traced_mark = self.mark;
            self.trace_since = Some(Instant::now());
            if let Some(p) = self.prof.as_mut() {
                p.marked(self.mark);
            }
        }
        let mut started = *self.trace_since.get_or_insert_with(Instant::now);
        let advancing = Instant::now();
        let budget = if moving { MOVING_BUDGET } else { TRACE_BUDGET };
        let out = catch_unwind(AssertUnwindSafe(|| t.advance(w, h, budget)));
        let took = advancing.elapsed();
        // The first scene that needs a kernel waits for it to be built, which is neither a stuck GPU nor time traced.
        let built = t.take_build_time();
        if !built.is_zero() {
            log::info!("tracer: a trace kernel was built in {:.1} s", built.as_secs_f64());
            started += built;
            self.trace_since = Some(started);
        }
        self.run += took;
        let resting = !moving && self.picture.is_none() && started.elapsed() >= RESTED_AFTER;
        let gap = gap_due(resting, self.run);
        self.spent += took.saturating_sub(built) + if gap { SLICE_GAP } else { Duration::ZERO };
        if let Some(p) = self.prof.as_mut() {
            p.advanced(took);
            p.tick((w, h));
        }
        let fault = match &out {
            Err(p) => Some(panic_text(p.as_ref())),
            Ok(_) => t.fault(),
        };
        let out = out.ok().flatten();
        let fault = fault.or_else(|| {
            let limit = if t.on_cpu() { CPU_LIMIT.as_secs_f64() * 1e3 } else { FIRST_SAMPLE_TIMEOUT_MS };
            (t.samples() == 0 && !t.coarse_out() && started.elapsed().as_secs_f64() * 1e3 > limit)
                .then(|| format!("no sample came within {} s", (limit / 1e3).round()))
        });
        if let Some(f) = fault {
            return self.fault(f);
        }
        let (samples, denoised) = (t.samples(), t.denoised());
        let (by, error) = (t.denoised_by(), t.denoise_error().map(str::to_string));
        let (generation, denoising, kernels) = (t.generation(), t.done() && t.denoising(), t.kernels());
        let settled = self.settled(self.tracer.as_ref().expect("opened above"));
        // A view settles without a new sample when its time runs out or its count is lowered.
        let key = (samples, denoised, settled, generation, self.traced_mark);
        if let Some(pixels) = out.filter(|p| self.published != Some(key) && super::feed::every_pixel_sampled(p, w, h)) {
            self.published = Some(key);
            self.seq += 1;
            let mark = self.traced_mark;
            if let Some(p) = self.prof.as_mut() {
                p.published(mark, samples, settled, (w, h));
            }
            let frame = Frame { pixels, width: w, height: h, samples, mark, denoised, settled, seq: self.seq };
            *self.shared.frame.lock().unwrap_or_else(|p| p.into_inner()) = Some(Arc::new(frame));
        }
        self.status(|s| {
            s.denoiser = by.or(s.denoiser);
            s.denoise_error = error;
            s.denoising = denoising;
            s.kernels = kernels.to_vec();
        });
        if gap && self.busy() {
            self.run = Duration::ZERO;
            std::thread::sleep(SLICE_GAP);
        }
    }

    fn cancelled(&self, id: u64) -> bool {
        self.shared.cancelled.load(Ordering::Relaxed) == id
    }

    fn publish_picture(&self, id: u64, phase: super::picture::Phase) {
        if self.cancelled(id) {
            return;
        }
        *self.shared.picture.lock().unwrap_or_else(|p| p.into_inner()) = Some(super::picture::Status { id, phase });
    }

    /// The picture is over: the view is resolved again and the scene changes held back for it are sent.
    fn end_picture(&mut self) {
        self.published = None;
        self.poked = true;
        if std::mem::take(&mut self.deferred) {
            if let Some(t) = self.tracer.as_mut() {
                send_bodies(t, &self.wanted.bodies);
                t.set_environment(Some(feed::environment_of(self.wanted.room)));
                t.set_cap(self.wanted.cap);
                self.spent = Duration::ZERO;
            }
        }
    }

    fn drop_picture(&mut self, id: u64) {
        if self.picture_wanted.is_some_and(|r| r.id == id) {
            self.picture_wanted = None;
            self.end_picture();
        }
        if self.picture.as_ref().is_some_and(|p| p.id == id) {
            self.picture = None;
            self.end_picture();
        }
    }

    fn fail_picture(&mut self, id: u64, why: String) {
        self.publish_picture(id, super::picture::Phase::Done(Err(why)));
        self.end_picture();
    }

    fn abandon_picture(&mut self) {
        let id = self.picture.take().map(|p| p.id).or(self.picture_wanted.take().map(|r| r.id));
        if let Some(id) = id {
            let why = avail::block_text().unwrap_or_else(|| "the native tracer stopped".into());
            self.fail_picture(id, why);
        }
    }

    /// Steps a Save picture by one slice, true while one runs.
    fn step_picture(&mut self) -> bool {
        use super::picture::{stall_slices, stalled_after, Phase, Shot};
        if let Some(r) = self.picture_wanted.take() {
            if self.cancelled(r.id) {
                self.end_picture();
                return false;
            }
            if self.tracer.is_none() && !self.open() {
                if self.start.waiting() {
                    self.picture_wanted = Some(r);
                    return false;
                }
                let why = avail::block_text().unwrap_or_else(|| "the native tracer did not start".into());
                self.fail_picture(r.id, why);
                return false;
            }
            let t = self.tracer.as_mut().expect("opened above");
            let l = r.limits;
            match t.begin_picture(r.width, r.height, l.sample_cap, l.denoise.quality()) {
                Ok(mut p) => {
                    let look = feed::traced_look(self.wanted.look.clone().unwrap_or_default(), &l);
                    p.configure(look, l.tuning(), l.sampling());
                    p.crop(r.share);
                    self.publish_picture(r.id, Phase::Tracing { samples: 0, total: p.total() });
                    self.picture = Some(Taking {
                        id: r.id,
                        p,
                        best: 0,
                        stalled: 0,
                        started: Instant::now(),
                        time_limit: l.time_limit,
                    });
                }
                Err(e) => {
                    self.fail_picture(r.id, e);
                    return false;
                }
            }
        }
        let Some(mut k) = self.picture.take() else { return false };
        // For this slice only, the view's own frames come between them.
        let _class = qos::enter(qos::Class::Background);
        if self.cancelled(k.id) {
            self.end_picture();
            return false;
        }
        // A new tracer choice or a fault let the tracer go, and the picture's buffers with it.
        let Some(t) = self.tracer.as_mut() else {
            self.fail_picture(k.id, "the native tracer stopped".into());
            return false;
        };
        if out_of_time(k.started.elapsed(), k.time_limit) {
            k.p.stop();
        }
        let traced = catch_unwind(AssertUnwindSafe(|| t.trace_picture(&mut k.p, PICTURE_SLICE)));
        let built = t.take_build_time();
        k.started += built;
        self.trace_since = self.trace_since.map(|s| s + built);
        let fault = match &traced {
            Err(e) => Some(panic_text(e.as_ref())),
            Ok(_) => t.fault(),
        };
        if let Some(f) = fault {
            self.fail_picture(k.id, format!("the native tracer stopped: {f}"));
            self.fault(f);
            return true;
        }
        let (total, samples, cpu) = (k.p.total(), k.p.samples(), t.on_cpu());
        if traced.ok() != Some(true) {
            k.stalled = stalled_after(k.stalled, k.best, samples);
            k.best = k.best.max(samples);
            if k.stalled > stall_slices(cpu) {
                self.fail_picture(k.id, format!("no new sample came for {} slices", stall_slices(cpu)));
                return false;
            }
            self.publish_picture(k.id, Phase::Tracing { samples, total });
            self.picture = Some(k);
            std::thread::sleep(SLICE_GAP);
            return true;
        }
        let id = k.id;
        self.publish_picture(id, Phase::Denoising { total });
        k.p.denoise();
        let (width, height) = k.p.size();
        let t = self.tracer.as_mut().expect("traced above");
        let finished = catch_unwind(AssertUnwindSafe(|| t.finish_picture(k.p)));
        let phase = match finished {
            Ok(pixels) if pixels.len() == width as usize * height as usize * 4 => {
                Phase::Done(Ok(std::sync::Arc::new(Shot { pixels, width, height })))
            }
            Ok(_) => Phase::Done(Err("the tracer returned a picture of the wrong size".into())),
            Err(e) => Phase::Done(Err(panic_text(e.as_ref()))),
        };
        // A cancel during the denoise drops the picture here, publish_picture skips it.
        self.publish_picture(id, phase);
        self.end_picture();
        true
    }

    /// A fresh tracer given everything wanted so far, after the session's self check. False while one is made.
    fn open(&mut self) -> bool {
        self.status(|s| s.kernels.clear());
        let Some(mut t) = self.spare.take() else {
            if !self.start.waiting() {
                self.start.begin(if self.use_cpu { TracerPref::Cpu } else { self.pref });
            }
            return false;
        };
        if !self.from_cpu && !self.checked {
            match self.ways.judge(&mut t, self.check) {
                Verdict::Good => {}
                Verdict::Again(why) => {
                    log::warn!("tracer: {why} with the GPU's ray queries, trying the own BVH on it");
                    self.start.begin(self.pref);
                    return false;
                }
                Verdict::Bad(bad) => {
                    self.failed_check(bad);
                    return false;
                }
            }
            self.checked = true;
        }
        self.note_adapter(&t);
        let w = &self.wanted;
        t.set_cap(w.cap);
        // Turning the denoise on then needs no new samples.
        t.set_keep_guides(true);
        w.denoise.give(&mut t);
        t.set_bloom(w.bloom);
        t.set_environment(Some(feed::environment_of(w.room)));
        if let Some(c) = w.camera {
            t.set_camera(c);
        }
        if let Some(l) = &w.look {
            t.set_look(l.clone());
        }
        send_bodies(&mut t, &w.bodies);
        self.status(|s| {
            s.kernels = t.kernels().to_vec();
            s.fault = None;
            s.denoiser = Some(fundacad_tracer::denoise::active_for(w.denoise.tuning.engine));
        });
        self.published = None;
        self.spent = Duration::ZERO;
        self.trace_since = Some(Instant::now());
        self.tracer = Some(t);
        true
    }

    /// Under Auto a GPU that fails its self check gives way to the CPU.
    fn failed_check(&mut self, bad: Bad) {
        let f = gpu_failed(bad);
        if self.pref != TracerPref::Auto {
            return self.refuse(f);
        }
        log::warn!("tracer: self check failed on the GPU, {}, trying the CPU", f.text());
        self.gpu_fails += 1;
        self.use_cpu = true;
        self.start.begin_without_gpu(f);
    }

    fn note_adapter(&self, t: &Tracer) {
        log::info!("tracer: {} ({:?})", t.adapter(), t.path());
        let (adapter, cpu, buffer_limit) = (t.adapter().to_string(), t.on_cpu(), t.buffer_limit());
        avail::set_adapter(adapter.clone());
        self.status(|s| {
            s.adapter = adapter;
            s.cpu = cpu;
            s.buffer_limit = buffer_limit;
        });
    }

    /// The first fault lets the tracer go for a fresh one; a second keeps Path traced off until it is chosen again.
    fn fault(&mut self, text: String) {
        log::warn!("tracer fault: {text}");
        self.tracer = None;
        self.faults += 1;
        self.clear_frame();
        let faults = self.faults;
        self.status(|s| {
            s.fault = Some(text.clone());
            s.faults += 1;
        });
        avail::fault(faults);
        let off = if faults >= 2 { "yes" } else { "no" };
        avail::notice(crate::i18n::t_with("render.traceFault", &[("why", text.into()), ("off", off.into())]));
    }
}

fn send_bodies(t: &mut Tracer, bodies: &[Dressed]) {
    let own = bodies.iter().filter_map(|b| b.finish.as_ref());
    let programs = own.chain(bodies.iter().flat_map(|b| b.faces.iter().map(|f| &f.1))).map(|f| f.graph.used());
    t.set_pictures(&crate::viewport::pictures::atlas(programs));
    let desc = |b: &Dressed| {
        let near = b.near.as_ref().map(|g| g.rows.clone());
        let mut desc = feed::body_desc(b.traced(), b.finish.as_ref(), b.flags, &b.faces);
        if b.printed {
            feed::print(&mut desc.materials, b.finish.is_some());
        }
        fundacad_tracer::BodyDesc { near, matrix: glam::Mat4::from_translation(b.at).to_cols_array(), ..desc }
    };
    let missing = t.set_bodies(bodies.iter().map(desc).collect());
    if missing.is_empty() {
        return;
    }
    let by_key: HashMap<String, &Dressed> = bodies.iter().map(|b| (feed::mesh_key(b.traced(), &b.faces), b)).collect();
    for key in missing {
        if let Some(b) = by_key.get(&key) {
            let relief = b.raised.as_ref().map(|r| r.relief());
            t.add_mesh(&key, fundacad_tracer::Mesh { relief, ..feed::mesh_of(b.traced(), &b.faces) });
        }
    }
}

fn panic_text(e: &(dyn std::any::Any + Send)) -> String {
    e.downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| e.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "the tracer panicked".into())
}
