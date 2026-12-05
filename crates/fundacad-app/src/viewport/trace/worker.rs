//! The thread that owns the tracer, after FundaCAD 1's frames/tracer.rs: made within CREATE_LIMIT, traced in
//! TRACE_BUDGET slices, a panic or GPU fault caught and reported, let go after IDLE_DISPOSE_MS out of the mode.

use super::avail::{self, Avail};
use super::feed;
use super::rooms::Room;
use super::state::{FIRST_SAMPLE_TIMEOUT_MS, IDLE_DISPOSE_MS};
use crate::viewport::lights::Flags;
use crate::viewport::material::Finish;
use crate::viewport::scene::Body;
use fundacad_tracer::{Bloom, Camera, Denoiser, Look, Quality, Refusal, Tracer, TracerOptions};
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
const DENOISE_POLL: Duration = Duration::from_millis(16);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Run {
    Trace,
    /// Out of the trace for a while (moving, a section, a sketch): the tracer and its meshes are kept.
    Pause,
    /// Out of the mode: the tracer is let go after IDLE_DISPOSE_MS.
    Off,
}

pub enum Cmd {
    Bodies(Vec<(Arc<Body>, Option<Finish>, Flags, feed::Faces)>),
    Camera(Camera),
    Look(Look),
    Room(Room),
    Denoise(Quality),
    Bloom(Option<Bloom>),
    /// The samples a still view settles at, kept with the samples so far.
    Cap(u32),
    Size(u32, u32),
    Run(Run),
    /// Tags the frames traced after the commands before it.
    Mark(u64),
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
    pub fault: Option<String>,
    pub faults: u32,
    pub adapter: String,
}

#[derive(Default)]
pub struct Shared {
    pub frame: Mutex<Option<Arc<Frame>>>,
    pub status: Mutex<Status>,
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

/// The one tracer thread, started on first use, which probes this machine at once.
pub fn worker() -> &'static Worker {
    WORKER.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Shared::default());
        let s = shared.clone();
        // Tests never make a GPU device: the mode stays greyed as probing.
        if cfg!(test) {
            return Worker { tx: Mutex::new(tx), shared };
        }
        if let Err(e) = std::thread::Builder::new().name("tracer".into()).spawn(move || run(rx, s)) {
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

/// FUNDACAD_TRACER=software keeps the BVH path on a ray query adapter, off refuses, both for measuring.
pub(crate) fn create(limit: Duration) -> Result<Tracer, Refusal> {
    let mode = std::env::var("FUNDACAD_TRACER").unwrap_or_default();
    if mode == "off" {
        return Err(Refusal::Device("the native tracer is off (FUNDACAD_TRACER=off)".into()));
    }
    let opts = TracerOptions { software: mode == "software", ..Default::default() };
    within(limit, move || Tracer::new(opts)).unwrap_or_else(Err)
}

fn refused(r: &Refusal) -> Avail {
    Avail::Refused { class: r.class(), storage: r.storage_buffers(), text: r.to_string() }
}

#[derive(Default)]
struct Wanted {
    bodies: Vec<(Arc<Body>, Option<Finish>, Flags, feed::Faces)>,
    camera: Option<Camera>,
    look: Option<Look>,
    room: Room,
    denoise: Quality,
    bloom: Option<Bloom>,
    cap: u32,
    size: (u32, u32),
}

struct Loop {
    shared: Arc<Shared>,
    tracer: Option<Tracer>,
    /// The probe's tracer, kept for the first trace so it does not make a second device.
    spare: Option<Tracer>,
    wanted: Wanted,
    running: bool,
    /// A command came since the last slice, so a settled picture is resolved again.
    poked: bool,
    mark: u64,
    traced_mark: u64,
    off_since: Option<Instant>,
    trace_since: Option<Instant>,
    checked: bool,
    published: Option<(u32, bool, u64, u64)>,
    seq: u64,
    faults: u32,
    prof: Option<super::prof::WorkerProf>,
    /// The last camera change, the view counts as moving for MOVING_FOR after it.
    moved_at: Option<Instant>,
}

fn run(rx: Receiver<Cmd>, shared: Arc<Shared>) {
    let s = shared.clone();
    if let Err(p) = catch_unwind(AssertUnwindSafe(|| serve(rx, s))) {
        log::warn!("tracer thread panicked: {}", panic_text(p.as_ref()));
        *shared.frame.lock().unwrap_or_else(|p| p.into_inner()) = None;
        avail::set(Avail::Fault);
    }
}

fn serve(rx: Receiver<Cmd>, shared: Arc<Shared>) {
    if let Some(dir) = crate::settings::user_dir().map(|d| fundacad_tracer::oidn::dir_in(&d)).filter(|d| d.is_dir()) {
        if let Err(e) = fundacad_tracer::oidn::load(&dir) {
            log::warn!("tracer: Open Image Denoise did not load: {e}");
        }
    }
    let spare = match create(PROBE_LIMIT) {
        Ok(t) => {
            log::info!("tracer: {} ({:?})", t.adapter(), t.path());
            shared.status.lock().unwrap_or_else(|p| p.into_inner()).adapter = t.adapter().to_string();
            avail::set(Avail::Ready);
            t
        }
        Err(e) => {
            log::warn!("tracer: none, {e}");
            avail::set(refused(&e));
            return;
        }
    };
    let mut l = Loop {
        shared,
        tracer: None,
        spare: Some(spare),
        wanted: Wanted { cap: super::state::CAP, ..Default::default() },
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
    };
    loop {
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
                return;
            }
            l.step();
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
        self.running && avail::get() == Avail::Ready && self.tracer.as_ref().is_none_or(|t| !self.settled(t))
    }

    fn settled(&self, t: &Tracer) -> bool {
        t.done()
            && !t.denoising()
            && (t.denoised() || self.wanted.denoise == Quality::Off || t.denoise_error().is_some())
    }

    fn take(&mut self, c: Cmd) {
        self.poked = true;
        let t = self.tracer.as_mut();
        match c {
            Cmd::Bodies(b) => {
                self.wanted.bodies = b;
                if let Some(t) = t {
                    send_bodies(t, &self.wanted.bodies);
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
                    if let Some(t) = t {
                        t.set_environment(Some(feed::environment_of(r)));
                    }
                }
            }
            Cmd::Denoise(q) => {
                self.wanted.denoise = q;
                if let Some(t) = t {
                    t.set_denoise(q);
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
                    t.set_cap(c);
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
            Cmd::All(cs) => cs.into_iter().for_each(|c| self.take(c)),
        }
    }

    fn status(&self, f: impl FnOnce(&mut Status)) {
        f(&mut self.shared.status.lock().unwrap_or_else(|p| p.into_inner()));
    }

    fn step(&mut self) {
        if !self.running {
            if self.off_since.is_some_and(|t| t.elapsed().as_secs_f64() * 1e3 > IDLE_DISPOSE_MS) {
                self.tracer = None;
                self.spare = None;
                self.off_since = None;
                *self.shared.frame.lock().unwrap_or_else(|p| p.into_inner()) = None;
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
        let poked = std::mem::take(&mut self.poked) || rested;
        if !poked && self.traced_mark == self.mark {
            let t = self.tracer.as_mut().expect("opened above");
            if t.denoising() {
                t.poll_denoise();
                if t.denoising() {
                    std::thread::sleep(DENOISE_POLL);
                    return;
                }
            } else if self.published.is_some() && self.settled(self.tracer.as_ref().expect("opened above")) {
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
        let started = *self.trace_since.get_or_insert_with(Instant::now);
        let advancing = Instant::now();
        let budget = if moving { MOVING_BUDGET } else { TRACE_BUDGET };
        let out = catch_unwind(AssertUnwindSafe(|| t.advance(w, h, budget)));
        if let Some(p) = self.prof.as_mut() {
            p.advanced(advancing.elapsed());
            p.tick((w, h));
        }
        let fault = match &out {
            Err(p) => Some(panic_text(p.as_ref())),
            Ok(_) => t.fault(),
        };
        let out = out.ok().flatten();
        let fault = fault.or_else(|| {
            (t.samples() == 0 && !t.coarse_out() && started.elapsed().as_secs_f64() * 1e3 > FIRST_SAMPLE_TIMEOUT_MS)
                .then(|| "no sample came within 10 s".to_string())
        });
        if let Some(f) = fault {
            return self.fault(f);
        }
        let (samples, denoised) = (t.samples(), t.denoised());
        let (by, error) = (t.denoised_by(), t.denoise_error().map(str::to_string));
        let key = (samples, denoised, t.generation(), self.traced_mark);
        let settled = self.settled(self.tracer.as_ref().expect("opened above"));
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
        });
        if self.busy() {
            std::thread::sleep(SLICE_GAP);
        }
    }

    /// A fresh tracer given everything wanted so far, after the session's self check.
    fn open(&mut self) -> bool {
        let made = match self.spare.take() {
            Some(t) => Ok(t),
            None => create(CREATE_LIMIT),
        };
        let mut t = match made {
            Ok(t) => t,
            Err(e) => {
                avail::notice(crate::i18n::t_with("render.trace.couldNotStart", &[("reason", e.to_string().into())]));
                avail::set(refused(&e));
                return false;
            }
        };
        if !self.checked {
            self.checked = true;
            match t.self_check() {
                Ok(c) if !c.passed => {
                    log::warn!("tracer: self check failed, {} over {}", c.diff, c.threshold);
                    let why = "the self check failed".to_string();
                    avail::notice(crate::i18n::t_with("render.trace.couldNotStart", &[("reason", why.into())]));
                    avail::set(Avail::Refused {
                        class: Some("selfcheck"),
                        storage: None,
                        text: "the self check failed".into(),
                    });
                    return false;
                }
                Ok(_) => {}
                Err(e) => log::warn!("tracer: no self check, {e}"),
            }
        }
        let w = &self.wanted;
        t.set_cap(w.cap);
        t.set_denoise(w.denoise);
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
            s.fault = None;
            s.denoiser = Some(fundacad_tracer::denoise::active());
        });
        self.published = None;
        self.trace_since = Some(Instant::now());
        self.tracer = Some(t);
        true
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
            s.faults = faults;
        });
        avail::fault(faults);
        let off = if faults >= 2 { "yes" } else { "no" };
        avail::notice(crate::i18n::t_with("render.traceFault", &[("why", text.into()), ("off", off.into())]));
    }
}

fn send_bodies(t: &mut Tracer, bodies: &[(Arc<Body>, Option<Finish>, Flags, feed::Faces)]) {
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
