//! The thread that renders previews one at a time on a second tracer of its own, at about a quarter of the GPU.

#[cfg(test)]
#[path = "worker_tests.rs"]
mod tests;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use fundacad_core::qos;
use fundacad_tracer::{PageMaterial, Quality, Tracer};
use image::Frame;

use super::{codec, key, store};
use crate::viewport::trace::{studio_ball, worker::create};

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

pub enum Out {
    Landed {
        key: String,
        frame: Frame,
    },
    /// No tracer could start or it faulted: no more renders this session, disk hits still come.
    Dead,
}

#[derive(Debug, PartialEq)]
pub enum Job {
    Hit(String),
    Render(String, PageMaterial),
    Idle,
}

#[derive(Default)]
pub struct Queue {
    list: Vec<(String, PageMaterial)>,
    done: HashSet<String>,
    failed: HashSet<String>,
    slow: u32,
    dead: bool,
}

impl Queue {
    pub fn want(&mut self, list: Vec<(String, PageMaterial)>) {
        self.list = list;
        self.done.clear();
    }

    pub fn wants(&self, key: &str) -> bool {
        self.list.iter().any(|(k, _)| k == key)
    }

    pub fn next(&self, on_disk: impl Fn(&str) -> bool) -> Job {
        let mut open = self.list.iter().filter(|(k, _)| !self.done.contains(k) && !self.failed.contains(k));
        if let Some((k, _)) = open.clone().find(|(k, _)| on_disk(k)) {
            return Job::Hit(k.clone());
        }
        match open.next() {
            Some((k, m)) if !self.dead => Job::Render(k.clone(), m.clone()),
            _ => Job::Idle,
        }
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

pub fn spawn(out: async_channel::Sender<Out>) -> Sender<Vec<(String, PageMaterial)>> {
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

struct Worker {
    rx: Receiver<Vec<(String, PageMaterial)>>,
    out: async_channel::Sender<Out>,
    dir: Option<PathBuf>,
    queue: Queue,
    tracer: Option<Tracer>,
    last_render: Instant,
    open: bool,
}

fn run(rx: Receiver<Vec<(String, PageMaterial)>>, out: async_channel::Sender<Out>) {
    qos::set(qos::Class::Background);
    let mut w = Worker {
        rx,
        out,
        dir: store::dir(),
        queue: Queue::default(),
        tracer: None,
        last_render: Instant::now(),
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
                Ok(list) => self.queue.want(list),
                Err(mpsc::TryRecvError::Empty) => return true,
                Err(mpsc::TryRecvError::Disconnected) => return false,
            }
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
        let dir = self.dir.clone();
        let on_disk = |k: &str| dir.as_ref().is_some_and(|d| d.join(key::file_name(k)).is_file());
        match self.queue.next(on_disk) {
            Job::Idle => self.idle(),
            Job::Hit(k) => match self.dir.as_deref().and_then(|d| serve_hit(d, &k)) {
                Some(frame) => {
                    self.queue.done(&k);
                    self.send(Out::Landed { key: k, frame });
                }
                None if on_disk(&k) => self.queue.failed(&k),
                None => {}
            },
            Job::Render(k, m) => self.render(k, m),
        }
    }

    fn idle(&mut self) {
        if self.tracer.is_some() && self.last_render.elapsed() >= IDLE_DROP {
            self.tracer = None;
        }
        match self.rx.recv_timeout(IDLE_DROP) {
            Ok(list) => self.queue.want(list),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => self.open = false,
        }
    }

    fn render(&mut self, k: String, m: PageMaterial) {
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
        let rendered = self.trace(&k, m);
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
    fn trace(&mut self, k: &str, m: PageMaterial) -> Rendered {
        let mut started = Instant::now();
        let (w, h) = key::size(k);
        let t = self.tracer.as_mut().expect("made in render");
        t.take_build_time();
        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            studio_ball::stage(t, m, (w, h));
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
            Ok(frame) => self.send(Out::Landed { key: k, frame }),
            Err(e) => log::warn!("previews: {k} not decoded, {e}"),
        }
    }
}
