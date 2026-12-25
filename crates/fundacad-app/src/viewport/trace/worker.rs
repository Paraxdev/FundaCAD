//! The thread that owns the tracer, after FundaCAD 1's frames/tracer.rs: made within CREATE_LIMIT, traced in
//! TRACE_BUDGET slices, a panic or GPU fault caught and reported, let go after IDLE_DISPOSE_MS out of the mode.

#[cfg(test)]
#[path = "worker_tests.rs"]
mod tests;

use super::avail::{self, Avail};
use super::feed;
use super::prefs::{TracePrefs, TracerPref};
use super::state::{FIRST_SAMPLE_TIMEOUT_MS, IDLE_DISPOSE_MS};
use crate::viewport::lights::Flags;
use crate::viewport::material::Finish;
use crate::viewport::scene::Body;
use fundacad_core::qos;
use fundacad_tracer::{
    Bloom, Camera, Denoiser, Look, Quality, Refusal, Sampling, Tracer, TracerOptions, Tuning, CPU_WARM_LIMIT,
};
use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const TRACE_BUDGET: Duration = Duration::from_millis(12);
/// While the view keeps changing each frame is one short slice, so the picture follows the camera a frame sooner.
const MOVING_BUDGET: Duration = Duration::from_millis(4);
/// A view change this recent counts as moving.
const MOVING_FOR: Duration = Duration::from_millis(100);
/// Between slices, so the GPU is never held flat out and the viewport's own frames get through.
const SLICE_GAP: Duration = Duration::from_millis(4);
pub const CREATE_LIMIT: Duration = Duration::from_secs(60);
/// FundaCAD 1's probeNative gives up after 8 s, so a stuck driver greys the mode for no longer.
const PROBE_LIMIT: Duration = Duration::from_secs(8);
/// Making a software tracer takes seconds, its kernels compile later in `warm`.
const CPU_LIMIT: Duration = Duration::from_secs(120);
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

pub enum Cmd {
    Bodies(Vec<(Arc<Body>, Option<Finish>, Flags, feed::Faces)>),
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
    pub kernels: [bool; fundacad_tracer::KERNELS],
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

/// `f` on its own thread, given up on after `limit`.
fn within<T: Send + 'static>(limit: Duration, f: impl FnOnce() -> T + Send + 'static) -> Result<T, Refusal> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("tracer start".into())
        .spawn(move || {
            let _ = tx.send(f());
        })
        .map_err(|e| Refusal::Device(format!("no thread to start the tracer on ({e})")))?;
    rx.recv_timeout(limit).map_err(|e| match e {
        RecvTimeoutError::Timeout => {
            Refusal::Device(format!("the graphics driver did not make a device within {} s", limit.as_secs()))
        }
        RecvTimeoutError::Disconnected => Refusal::Device("the tracer panicked while starting".into()),
    })
}

/// Whether each attempt for `pref` is on the software adapter, in order; a later one runs when the one before
/// is refused.
pub fn attempts(pref: TracerPref) -> &'static [bool] {
    match pref {
        TracerPref::Auto => &[false, true],
        TracerPref::Gpu => &[false],
        TracerPref::Cpu => &[true],
    }
}

/// Why every attempt was refused: the GPU's reason, unless it only found software graphics and the software
/// adapter then failed too.
pub fn reason(refusals: Vec<Refusal>) -> Refusal {
    let mut it = refusals.into_iter();
    match (it.next(), it.last()) {
        (Some(Refusal::Cpu { .. }), Some(last)) => last,
        (Some(first), _) => first,
        (None, _) => Refusal::NoAdapter,
    }
}

/// FUNDACAD_TRACER=software keeps the BVH path on a ray query adapter, off refuses, both for measuring.
pub(crate) fn create(limit: Duration, pref: TracerPref) -> Result<Tracer, Refusal> {
    let mode = std::env::var("FUNDACAD_TRACER").unwrap_or_default();
    if mode == "off" {
        return Err(Refusal::Device("the native tracer is off (FUNDACAD_TRACER=off)".into()));
    }
    let mut refusals = Vec::new();
    for &cpu in attempts(pref) {
        let opts = TracerOptions { software: mode == "software", cpu, ..Default::default() };
        let limit = if cpu { limit.max(CPU_LIMIT) } else { limit };
        match within(limit, move || Tracer::new(opts)).unwrap_or_else(Err) {
            Ok(t) => return Ok(t),
            Err(e) => {
                log::info!("tracer: {} refused, {e}", if cpu { "software adapter" } else { "GPU" });
                refusals.push(e);
            }
        }
    }
    Err(reason(refusals))
}

/// A software tracer for Auto once the GPU failed its self check.
fn cpu_after_self_check(pref: TracerPref, t: &Tracer) -> bool {
    pref == TracerPref::Auto && !t.on_cpu()
}

fn refused(r: &Refusal) -> Avail {
    Avail::Refused { class: r.class(), storage: r.storage_buffers(), text: r.to_string() }
}

struct Wanted {
    bodies: Vec<(Arc<Body>, Option<Finish>, Flags, feed::Faces)>,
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
    /// A command came since the last slice, so a settled picture is resolved again.
    poked: bool,
    mark: u64,
    traced_mark: u64,
    off_since: Option<Instant>,
    trace_since: Option<Instant>,
    checked: bool,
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
    let s = shared.clone();
    if let Err(p) = catch_unwind(AssertUnwindSafe(|| serve(rx, s, pref))) {
        log::warn!("tracer thread panicked: {}", panic_text(p.as_ref()));
        *shared.frame.lock().unwrap_or_else(|p| p.into_inner()) = None;
        avail::set(Avail::Fault);
    }
}

fn serve(rx: Receiver<Cmd>, shared: Arc<Shared>, pref: TracerPref) {
    if let Some(dir) = crate::settings::user_dir().map(|d| fundacad_tracer::oidn::dir_in(&d)).filter(|d| d.is_dir()) {
        if let Err(e) = fundacad_tracer::oidn::load(&dir) {
            log::warn!("tracer: Open Image Denoise did not load: {e}");
        }
    }
    let mut l = Loop::new(shared, pref);
    loop {
        if std::mem::take(&mut l.reprobe) {
            let mut cmds = Vec::new();
            rx.try_iter().for_each(|c| flatten(c, &mut cmds));
            cmds.into_iter().for_each(|c| l.take(c));
            if l.probed != Some(l.pref) {
                l.probed = Some(l.pref);
                if let Err(p) = catch_unwind(AssertUnwindSafe(|| l.probe())) {
                    l.tracer = None;
                    l.spare = None;
                    let r = Refusal::Device(format!("the tracer panicked while starting: {}", panic_text(p.as_ref())));
                    log::warn!("tracer: {r}");
                    avail::set(refused(&r));
                }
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
            if avail::get() != Avail::Ready {
                l.tracer = None;
                l.spare = None;
                l.abandon_picture();
                return;
            }
            if !l.reprobe {
                l.step();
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
            running: false,
            poked: false,
            mark: 0,
            traced_mark: 0,
            off_since: None,
            trace_since: None,
            checked: false,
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
                self.wanted.look = Some(l);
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
                }
            }
            Cmd::Picture(r) => {
                self.picture = None;
                self.picture_wanted = Some(r);
            }
            Cmd::CancelPicture(id) => self.drop_picture(id),
            Cmd::All(cs) => cs.into_iter().for_each(|c| self.take(c)),
        }
    }

    /// Makes the spare tracer where the choice runs. The mode stays up through a probe that follows a working one,
    /// so changing the choice while tracing does not drop to Realtime unless the new choice is refused.
    fn probe(&mut self) {
        self.tracer = None;
        self.spare = None;
        self.checked = false;
        self.use_cpu = false;
        self.gpu_fails = 0;
        self.faults = 0;
        self.published = None;
        *self.shared.frame.lock().unwrap_or_else(|p| p.into_inner()) = None;
        if avail::get() != Avail::Ready {
            avail::set(Avail::Probing);
        }
        match create(PROBE_LIMIT, self.pref) {
            Ok(t) => {
                self.note_adapter(&t);
                // The software adapter compiles the kernels at their first dispatch, so they run and the check runs
                // here, where the mode reads as preparing, and the first trace starts at once.
                let t = if t.on_cpu() {
                    if avail::get() != Avail::Ready {
                        avail::set(Avail::Preparing);
                    }
                    self.warm(t).and_then(|t| self.check(t))
                } else {
                    Some(t)
                };
                if let Some(t) = t {
                    self.spare = Some(t);
                    avail::set(Avail::Ready);
                }
            }
            Err(e) => {
                log::warn!("tracer: none, {e}");
                avail::set(refused(&e));
            }
        }
    }

    fn status(&self, f: impl FnOnce(&mut Status)) {
        f(&mut self.shared.status.lock().unwrap_or_else(|p| p.into_inner()));
    }

    fn step(&mut self) {
        // The view keeps tracing between the picture's slices, so it is not frozen while a long picture runs.
        if self.step_picture() && !self.running {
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
                *self.shared.frame.lock().unwrap_or_else(|p| p.into_inner()) = None;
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
        self.spent += took.saturating_sub(built) + SLICE_GAP;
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
            s.kernels = kernels;
        });
        if self.busy() {
            std::thread::sleep(SLICE_GAP);
        }
    }

    fn cancelled(&self, id: u64) -> bool {
        self.shared.cancelled.load(std::sync::atomic::Ordering::Relaxed) == id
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
        if let Some(r) = self.picture_wanted.take().filter(|r| !self.cancelled(r.id)) {
            if self.tracer.is_none() && !self.open() {
                let why = avail::block_text().unwrap_or_else(|| "the native tracer did not start".into());
                self.fail_picture(r.id, why);
                return false;
            }
            let t = self.tracer.as_mut().expect("opened above");
            let l = r.limits;
            match t.begin_picture(r.width, r.height, l.sample_cap, l.denoise.quality()) {
                Ok(mut p) => {
                    let look = feed::traced_look(self.wanted.look.unwrap_or_default(), &l);
                    p.configure(look, l.tuning(), l.sampling());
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

    /// A fresh tracer given everything wanted so far, after the session's self check.
    fn open(&mut self) -> bool {
        self.status(|s| s.kernels = Default::default());
        let made = match self.spare.take() {
            Some(t) => Ok(t),
            None => create(CREATE_LIMIT, if self.use_cpu { TracerPref::Cpu } else { self.pref }),
        };
        let t = match made {
            Ok(t) => t,
            Err(e) => {
                avail::notice(crate::i18n::t_with("render.trace.couldNotStart", &[("reason", e.to_string().into())]));
                avail::set(refused(&e));
                return false;
            }
        };
        let Some(mut t) = self.warm(t).and_then(|t| self.check(t)) else { return false };
        if avail::get() == Avail::Preparing {
            avail::set(Avail::Ready);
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
        if let Some(l) = w.look {
            t.set_look(l);
        }
        send_bodies(&mut t, &w.bodies);
        self.status(|s| {
            s.kernels = t.kernels();
            s.fault = None;
            s.denoiser = Some(fundacad_tracer::denoise::active_for(w.denoise.tuning.engine));
        });
        self.published = None;
        self.spent = Duration::ZERO;
        self.trace_since = Some(Instant::now());
        self.tracer = Some(t);
        true
    }

    /// The self check, once a probe and again when the GPU is retried. Under Auto a GPU that fails it gives way to
    /// the CPU. A software tracer checks on itself, so its kernels compile once, and a pass is remembered for its
    /// adapter, driver, kernels and this build. A check that errors refuses as a failed one does. None when refused.
    fn check(&mut self, mut t: Tracer) -> Option<Tracer> {
        if self.checked {
            return Some(t);
        }
        self.checked = true;
        let remembered = t.on_cpu().then(|| super::checked::key(&t));
        if let Some(key) = &remembered {
            if super::checked::passed(key) {
                log::info!("tracer: the self check passed before on {}", t.adapter());
                return Some(t);
            }
        }
        let c = if t.on_cpu() { t.self_check_here() } else { t.self_check() };
        let why = match c {
            Ok(c) if c.passed => {
                if let Some(key) = &remembered {
                    super::checked::remember(key);
                }
                return Some(t);
            }
            Ok(c) => format!("the self check drew {:.1} off where {:.1} is allowed", c.diff, c.threshold),
            Err(e) => e,
        };
        if cpu_after_self_check(self.pref, &t) {
            log::warn!("tracer: self check failed on the GPU, {why}, trying the CPU");
            drop(t);
            self.gpu_fails += 1;
            return match create(CREATE_LIMIT, TracerPref::Cpu) {
                Ok(cpu) => {
                    self.use_cpu = true;
                    self.checked = false;
                    self.note_adapter(&cpu);
                    self.warm(cpu).and_then(|cpu| self.check(cpu))
                }
                Err(_) => self.refuse_self_check(why),
            };
        }
        log::warn!("tracer: self check failed, {why}");
        self.refuse_self_check(why)
    }

    /// A software tracer's kernels run once with a limit of their own, as WARP compiles them for minutes at their
    /// first dispatch, longer than a frame may wait. None when refused.
    fn warm(&self, mut t: Tracer) -> Option<Tracer> {
        if !t.on_cpu() || t.warm() {
            return Some(t);
        }
        avail::set(Avail::Preparing);
        match t.warm_up(CPU_WARM_LIMIT) {
            Ok(took) => {
                log::info!("tracer: the software adapter compiled its kernels in {:.0} s", took.as_secs_f64());
                Some(t)
            }
            Err(e) => {
                let why = format!(
                    "the software adapter did not compile the kernels within {} minutes, {e}",
                    CPU_WARM_LIMIT.as_secs() / 60
                );
                log::warn!("tracer: {why}");
                avail::notice(crate::i18n::t_with("render.trace.couldNotStart", &[("reason", why.clone().into())]));
                avail::set(Avail::Refused { class: Some("warmup"), storage: None, text: why });
                None
            }
        }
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

    fn refuse_self_check(&self, why: String) -> Option<Tracer> {
        avail::notice(crate::i18n::t_with("render.trace.couldNotStart", &[("reason", why.clone().into())]));
        avail::set(Avail::Refused { class: Some("selfcheck"), storage: None, text: why });
        None
    }

    /// The first fault lets the tracer go for a fresh one; a second keeps Path traced off until restart.
    fn fault(&mut self, text: String) {
        log::warn!("tracer fault: {text}");
        self.tracer = None;
        self.faults += 1;
        *self.shared.frame.lock().unwrap_or_else(|p| p.into_inner()) = None;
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

fn send_bodies(t: &mut Tracer, bodies: &[(Arc<Body>, Option<Finish>, Flags, feed::Faces)]) {
    let own = bodies.iter().filter_map(|b| b.1.as_ref());
    let programs = own.chain(bodies.iter().flat_map(|b| b.3.iter().map(|f| &f.1))).map(|f| f.graph.used());
    t.set_pictures(&crate::viewport::pictures::atlas(programs));
    let missing =
        t.set_bodies(bodies.iter().map(|(b, f, r, faces)| feed::body_desc(b, f.as_ref(), *r, faces)).collect());
    if missing.is_empty() {
        return;
    }
    let by_key: HashMap<String, (&Arc<Body>, &feed::Faces)> =
        bodies.iter().map(|(b, _, _, faces)| (feed::mesh_key(b, faces), (b, faces))).collect();
    for key in missing {
        if let Some((b, faces)) = by_key.get(&key) {
            t.add_mesh(&key, feed::mesh_of(b, faces));
        }
    }
}

fn panic_text(e: &(dyn std::any::Any + Send)) -> String {
    e.downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| e.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "the tracer panicked".into())
}
