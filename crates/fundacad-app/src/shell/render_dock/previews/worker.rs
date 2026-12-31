//! The thread that draws the previews: each at once with a second realtime renderer, then the materials one at a time
//! on a second tracer, at about a quarter of the GPU.

#[cfg(test)]
#[path = "worker_tests.rs"]
mod tests;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use fundacad_core::qos;
use fundacad_tracer::{Quality, Tracer};
use image::Frame;

use super::{codec, key, store, Subject, Want};
use crate::viewport::material::Finish;
use crate::viewport::stage::Stage;
use crate::viewport::trace::avail::{self, Avail};
use crate::viewport::trace::{feed::page_material, studio_ball, worker::create};

pub const SLICE: Duration = Duration::from_millis(4);
// Sleeping three slices per slice keeps the preview near 25 percent GPU duty, since the user may be gaming.
const REST_PER_SLICE: u32 = 3;
const CREATE_LIMIT: Duration = Duration::from_secs(20);
const IDLE_DROP: Duration = Duration::from_secs(20);
const PREVIEW_LIMIT: Duration = Duration::from_secs(10);
/// A slow GPU keeps what it has at the limit from here on, the denoise makes a clean ball of it.
const ENOUGH_SAMPLES: u32 = 24;
/// So many below that one after the other, and the GPU is left to the view.
const TOO_SLOW_IN_A_ROW: u32 = 3;
/// How long nothing new has to be wanted before a picture is traced, so a slider drag starts none.
const SETTLE: Duration = Duration::from_millis(300);
/// The rest after a draft for each part of the time it took, so the view goes first.
const REST_PER_DRAFT: u32 = 1;
/// A draft slower than this stands in the way of the view.
const DRAFT_LIMIT: Duration = Duration::from_secs(2);
/// A stage's pipelines take two seconds to make again, so it stays longer than the tracer.
const STAGE_IDLE: Duration = Duration::from_secs(600);
/// The longest the first draft waits for the path tracer's probe, as two devices made at once upset some drivers.
const PROBE_WAIT: Duration = Duration::from_secs(10);
const PROBE_TICK: Duration = Duration::from_millis(100);

pub enum Out {
    Landed {
        key: String,
        frame: Frame,
        /// Drawn in realtime, the path traced one follows.
        draft: bool,
    },
    /// Nothing can be drawn in realtime here.
    NoStage,
    /// No tracer could start or it faulted: no more renders this session, disk hits still come.
    Dead,
}

#[derive(Debug, PartialEq)]
pub enum Job {
    Hit(String),
    /// To be drawn in realtime.
    Draft(String, Subject),
    Render(String, Arc<Finish>),
    Idle,
}

#[derive(Default)]
pub struct Queue {
    list: Vec<Want>,
    done: HashSet<String>,
    failed: HashSet<String>,
    drafted: HashSet<String>,
    slow: u32,
    dead: bool,
    /// The realtime renderer is there.
    pub drafts: bool,
}

impl Queue {
    /// True when `list` holds a key the last one did not.
    pub fn want(&mut self, list: Vec<Want>) -> bool {
        let new = list.iter().any(|(k, _)| !self.wants(k));
        self.list = list;
        self.done.clear();
        // The window let go of the draft of a key that was not wanted for a while.
        let wanted: HashSet<&String> = self.list.iter().map(|(k, _)| k).collect();
        self.drafted.retain(|k| wanted.contains(k));
        new
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    fn material(&self) -> Option<Arc<Finish>> {
        self.list.iter().find_map(|(_, s)| match s {
            Subject::Material(f) => Some(f.clone()),
            Subject::Place(_) => None,
        })
    }

    pub fn wants(&self, key: &str) -> bool {
        self.list.iter().any(|(k, _)| k == key)
    }

    pub fn next(&self, on_disk: impl Fn(&str) -> bool) -> Job {
        let open = self.list.iter().filter(|(k, _)| !self.done.contains(k) && !self.failed.contains(k));
        if let Some((k, _)) = open.clone().find(|(k, _)| on_disk(k)) {
            return Job::Hit(k.clone());
        }
        if self.drafts {
            if let Some((k, s)) = open.clone().find(|(k, _)| !self.drafted.contains(k)) {
                return Job::Draft(k.clone(), s.clone());
            }
        }
        let mut materials = open.filter_map(|(k, s)| match s {
            Subject::Material(f) => Some((k, f)),
            Subject::Place(_) => None,
        });
        match materials.next() {
            Some((k, f)) if !self.dead => Job::Render(k.clone(), f.clone()),
            _ => Job::Idle,
        }
    }

    pub fn drafted(&mut self, key: &str) {
        self.drafted.insert(key.to_string());
    }

    pub fn done(&mut self, key: &str) {
        self.done.insert(key.to_string());
    }

    pub fn failed(&mut self, key: &str) {
        self.failed.insert(key.to_string());
    }

    pub fn rendered(&mut self, key: &str) {
        self.slow = 0;
        self.done(key);
    }

    /// True once this GPU is too slow for previews at all.
    pub fn too_slow(&mut self, key: &str) -> bool {
        self.failed(key);
        self.slow += 1;
        self.slow >= TOO_SLOW_IN_A_ROW
    }

    pub fn die(&mut self) {
        self.dead = true;
    }
}

pub fn pace(spent: Duration) -> Duration {
    spent.max(SLICE) * REST_PER_SLICE
}

/// The cached preview of `key`; a file that does not decode is deleted so the key renders again.
pub fn serve_hit(dir: &Path, key: &str) -> Option<Frame> {
    let bytes = store::read(dir, key)?;
    match codec::decode(&bytes) {
        Ok(frame) => {
            let _ = store::touch(dir, key);
            Some(frame)
        }
        Err(e) => {
            log::warn!("preview {key}: {e}");
            let _ = std::fs::remove_file(dir.join(key::file_name(key)));
            None
        }
    }
}

pub fn spawn(out: async_channel::Sender<Out>) -> Sender<Vec<Want>> {
    let (tx, rx) = mpsc::channel();
    if let Err(e) = std::thread::Builder::new().name("previews".into()).spawn(move || run(rx, out)) {
        log::warn!("previews: no thread, {e}");
    }
    tx
}

enum Rendered {
    Pixels(Vec<u8>),
    Dropped,
    /// With the samples it had.
    TooSlow(u32),
    Fault(String),
}

/// The realtime renderer, made for the first draft.
enum Drafts {
    Waiting(Instant),
    Off,
    Ready,
    On(Box<Stage>),
}

struct Worker {
    rx: Receiver<Vec<Want>>,
    out: async_channel::Sender<Out>,
    dir: Option<PathBuf>,
    queue: Queue,
    tracer: Option<Tracer>,
    stage: Drafts,
    /// The stage was made ahead of its first draft.
    warmed: bool,
    slow_drafts: u32,
    last_render: Instant,
    last_draft: Instant,
    /// When something new was last wanted.
    asked: Instant,
    open: bool,
}

fn run(rx: Receiver<Vec<Want>>, out: async_channel::Sender<Out>) {
    qos::set(qos::Class::Background);
    let mut w = Worker {
        rx,
        out,
        dir: store::dir(),
        queue: Queue::default(),
        tracer: None,
        stage: Drafts::Waiting(Instant::now()),
        warmed: false,
        slow_drafts: 0,
        last_render: Instant::now(),
        last_draft: Instant::now(),
        asked: Instant::now(),
        open: true,
    };
    while w.open {
        w.step();
    }
}

impl Worker {
    /// Takes every list sent so far, the newest wins. False once the UI side is gone.
    fn drain(&mut self) -> bool {
        loop {
            match self.rx.try_recv() {
                Ok(list) => self.take(list),
                Err(mpsc::TryRecvError::Empty) => return true,
                Err(mpsc::TryRecvError::Disconnected) => return false,
            }
        }
    }

    fn take(&mut self, list: Vec<Want>) {
        if self.queue.want(list) {
            self.asked = Instant::now();
        }
    }

    fn send(&mut self, o: Out) {
        if self.out.send_blocking(o).is_err() {
            self.open = false;
        }
    }

    fn step(&mut self) {
        if !self.drain() {
            self.open = false;
            return;
        }
        self.ready_stage();
        let job = self.next();
        match job {
            Job::Idle => self.idle(IDLE_DROP),
            // A drag wants the next look in a moment, which would drop this one.
            Job::Render(..) if self.asked.elapsed() < SETTLE => {
                let left = SETTLE.saturating_sub(self.asked.elapsed());
                self.idle(left)
            }
            Job::Render(k, f) => self.render(k, &f),
            quick => self.quick(quick),
        }
    }

    fn on_disk(&self, k: &str) -> bool {
        self.dir.as_ref().is_some_and(|d| d.join(key::file_name(k)).is_file())
    }

    fn next(&self) -> Job {
        self.queue.next(|k| self.on_disk(k))
    }

    /// Drafts start once the path tracer's probe has let go of the driver.
    fn ready_stage(&mut self) {
        let Drafts::Waiting(since) = self.stage else { return };
        let busy = match avail::get() {
            Avail::Probing => since.elapsed() < PROBE_WAIT,
            // The driver is stuck making a device already.
            Avail::Late | Avail::StandIn => true,
            _ => false,
        };
        if !busy {
            self.stage = Drafts::Ready;
            self.queue.drafts = true;
        }
    }

    /// A disk hit or a draft, neither of which takes longer than a few frames.
    fn quick(&mut self, job: Job) {
        match job {
            Job::Hit(k) => match self.dir.as_deref().and_then(|d| serve_hit(d, &k)) {
                Some(frame) => {
                    self.queue.done(&k);
                    self.send(Out::Landed { key: k, frame, draft: false });
                }
                None if self.on_disk(&k) => self.queue.failed(&k),
                None => {}
            },
            Job::Draft(k, s) => self.draft(k, &s),
            Job::Render(..) | Job::Idle => {}
        }
    }

    fn draft(&mut self, k: String, s: &Subject) {
        let began = Instant::now();
        let new = !matches!(self.stage, Drafts::On(_));
        if new && !self.make_stage() {
            return;
        }
        let Drafts::On(stage) = &mut self.stage else { return };
        let drawn = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match s {
            Subject::Material(f) => stage.material(f, key::size(&k)),
            Subject::Place(p) => stage.place(p),
        }));
        self.queue.drafted(&k);
        self.last_draft = Instant::now();
        let spent = began.elapsed();
        if new {
            log::info!("previews: the first one drawn in realtime took {} ms", spent.as_millis());
        }
        let rgba = match drawn {
            Ok(Ok(rgba)) => rgba,
            Ok(Err(why)) if stage.faulted() => return self.no_stage(&why),
            Ok(Err(why)) => {
                log::warn!("previews: {k} not drawn, {why}");
                if matches!(s, Subject::Place(_)) {
                    self.queue.failed(&k);
                }
                return;
            }
            Err(_) => return self.no_stage("it panicked"),
        };
        match s {
            Subject::Place(_) => self.land(k, &rgba),
            Subject::Material(_) => {
                let (w, h) = key::size(&k);
                if let Some(frame) = codec::frame(rgba, w, h) {
                    self.send(Out::Landed { key: k, frame, draft: true });
                }
                self.slow_drafts = if spent > DRAFT_LIMIT { self.slow_drafts + 1 } else { 0 };
                if self.slow_drafts >= TOO_SLOW_IN_A_ROW {
                    return self.no_stage("this GPU is too slow for it");
                }
            }
        }
        std::thread::sleep(spent.min(DRAFT_LIMIT) * REST_PER_DRAFT);
    }

    fn make_stage(&mut self) -> bool {
        self.warmed = true;
        match std::panic::catch_unwind(Stage::new) {
            Ok(Ok(stage)) => self.stage = Drafts::On(Box::new(stage)),
            Ok(Err(why)) => self.no_stage(&why),
            Err(_) => self.no_stage("it panicked while starting"),
        }
        matches!(self.stage, Drafts::On(_))
    }

    /// Draws one picture nobody sees, so the first drag of a slider waits for no pipeline though every tile was on disk.
    fn warm(&mut self) {
        let Some(f) = self.queue.material() else { return };
        if !self.make_stage() {
            return;
        }
        let Drafts::On(stage) = &mut self.stage else { return };
        let drawn = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            stage.material(&f, (studio_ball::SIDE, studio_ball::SIDE))
        }));
        self.last_draft = Instant::now();
        match drawn {
            Ok(Err(why)) if stage.faulted() => self.no_stage(&why),
            Err(_) => self.no_stage("it panicked"),
            _ => {}
        }
    }

    fn no_stage(&mut self, why: &str) {
        log::info!("previews: nothing is drawn in realtime, {why}");
        self.stage = Drafts::Off;
        self.queue.drafts = false;
        self.send(Out::NoStage);
    }

    fn idle(&mut self, most: Duration) {
        if self.tracer.is_some() && self.last_render.elapsed() >= IDLE_DROP {
            self.tracer = None;
        }
        if matches!(self.stage, Drafts::On(_)) && self.last_draft.elapsed() >= STAGE_IDLE {
            self.stage = Drafts::Ready;
        }
        if matches!(self.stage, Drafts::Ready) && !self.warmed {
            self.warm();
        }
        let waits = matches!(self.stage, Drafts::Waiting(_)) && !self.queue.is_empty();
        let most = if waits { most.min(PROBE_TICK) } else { most };
        match self.rx.recv_timeout(most) {
            Ok(list) => self.take(list),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => self.open = false,
        }
    }

    fn render(&mut self, k: String, f: &Finish) {
        if self.tracer.is_none() {
            // Only on a GPU whatever the choice: a preview on the software adapter outlasts PREVIEW_LIMIT, and its
            // compile would race the viewport's.
            match create(CREATE_LIMIT) {
                Ok(t) => self.tracer = Some(t),
                Err(e) => {
                    log::info!("previews: no tracer, {e}");
                    return self.die();
                }
            }
        }
        let rendered = self.trace(&k, f);
        self.last_render = Instant::now();
        match rendered {
            Rendered::Pixels(rgba) => self.land(k, &rgba),
            Rendered::Dropped => {}
            Rendered::TooSlow(samples) => {
                log::info!("previews: {k} had {samples} samples after {} s, skipped", PREVIEW_LIMIT.as_secs());
                if self.queue.too_slow(&k) {
                    log::info!("previews: this GPU is too slow for them, none until the next start");
                    self.die();
                }
            }
            Rendered::Fault(f) => {
                log::warn!("previews: tracer fault, {f}");
                self.die();
            }
        }
    }

    fn die(&mut self) {
        self.tracer = None;
        self.queue.die();
        self.send(Out::Dead);
    }

    // Traced in short slices with rests between, and given up when the newest list no longer wants it.
    fn trace(&mut self, k: &str, f: &Finish) -> Rendered {
        let mut started = Instant::now();
        let (w, h) = key::size(k);
        let t = self.tracer.as_mut().expect("made in render");
        t.take_build_time();
        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            studio_ball::stage(t, page_material(Some(f)), (w, h));
            t.set_bloom(None);
            t.set_denoise(Quality::Standard);
            t.begin_picture(w, h, studio_ball::SAMPLES, Quality::Standard)
        }));
        let mut p = match run {
            Ok(Ok(p)) => p,
            Ok(Err(e)) => return Rendered::Fault(e),
            Err(_) => return Rendered::Fault("the tracer panicked while staging".into()),
        };
        loop {
            let slice = Instant::now();
            let t = self.tracer.as_mut().expect("made in render");
            let done = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| t.trace_picture(&mut p, SLICE))) {
                Ok(done) => done,
                Err(_) => return Rendered::Fault("the tracer panicked".into()),
            };
            // Building a kernel takes a phone many seconds, once, and says nothing about the next preview.
            started += t.take_build_time();
            if let Some(f) = t.fault() {
                return Rendered::Fault(f);
            }
            if done {
                break;
            }
            if started.elapsed() > PREVIEW_LIMIT {
                if p.samples() < ENOUGH_SAMPLES || !p.stop() {
                    return Rendered::TooSlow(p.samples());
                }
                // The next pass only reads the denoise's input.
                continue;
            }
            std::thread::sleep(pace(slice.elapsed()));
            if !self.drain() {
                self.open = false;
                return Rendered::Dropped;
            }
            if !self.queue.wants(k) {
                return Rendered::Dropped;
            }
            let aside = Instant::now();
            while let quick @ (Job::Hit(_) | Job::Draft(..)) = self.next() {
                self.quick(quick);
                if !self.drain() || !self.open {
                    self.open = false;
                    return Rendered::Dropped;
                }
            }
            started += aside.elapsed();
        }
        p.denoise();
        let t = self.tracer.as_mut().expect("made in render");
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| t.finish_picture(p))) {
            Ok(rgba) => Rendered::Pixels(rgba),
            Err(_) => Rendered::Fault("the tracer panicked while finishing".into()),
        }
    }

    fn land(&mut self, k: String, rgba: &[u8]) {
        let (w, h) = key::size(&k);
        let bytes = match codec::encode(rgba, w, h) {
            Ok(b) => b,
            Err(e) => {
                log::warn!("previews: {k} not encoded, {e}");
                return self.queue.failed(&k);
            }
        };
        if let Some(d) = self.dir.as_deref() {
            if let Err(e) = store::write(d, &k, &bytes) {
                log::warn!("previews: {k} not stored, {e}");
            }
            let _ = store::prune(d, store::CAP, store::FLOOR, key::RENDER_VERSION);
        }
        self.queue.rendered(&k);
        // Decoded from the stored bytes, so the first sight matches every later disk hit.
        match codec::decode(&bytes) {
            Ok(frame) => self.send(Out::Landed { key: k, frame, draft: false }),
            Err(e) => log::warn!("previews: {k} not decoded, {e}"),
        }
    }
}
