//! Making a tracer without waiting for it: each adapter has one attempt at a time on a thread of its own, and a
//! graphics card that answers late is still taken, also over the software tracer that stood in for it.

use super::avail::Avail;
use super::prefs::TracerPref;
use fundacad_core::qos;
use fundacad_tracer::Refusal;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Why an attempt gave no tracer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fail {
    Refused(Refusal),
    /// The software adapter did not get its kernels ready.
    WarmUp(String),
    /// The software adapter ended its trial process.
    CpuCrashed(String),
    /// The software adapter drew the self check wrong.
    CpuDrew(String),
}

impl Fail {
    pub fn text(&self) -> String {
        match self {
            Fail::Refused(r) => r.to_string(),
            Fail::WarmUp(why) | Fail::CpuCrashed(why) | Fail::CpuDrew(why) => why.clone(),
        }
    }

    pub fn avail(&self) -> Avail {
        let (class, storage) = match self {
            Fail::Refused(r) => (r.class(), r.storage_buffers()),
            Fail::WarmUp(_) | Fail::CpuCrashed(_) => (Some("warmup"), None),
            Fail::CpuDrew(_) => (Some("cpucheck"), None),
        };
        Avail::Refused { class, storage, text: self.text() }
    }
}

/// Makes a tracer ready to trace, on the software adapter when true.
pub type Make<T> = Arc<dyn Fn(bool) -> Result<T, Fail> + Send + Sync>;

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// A graphics card that took this long is late, which the mode then says.
    pub late: Duration,
    /// How long Auto waits for the graphics card before the software adapter starts beside it.
    pub stand_in: Duration,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Step<T> {
    Idle,
    /// Still on its way, as the mode reads until then.
    Wait(Avail),
    Made(T, Made),
    Failed(Fail),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Made {
    Gpu,
    Cpu,
}

struct Pending<T> {
    rx: Receiver<Result<T, Fail>>,
    since: Instant,
}

/// The one attempt an adapter has. Its thread cannot be stopped, so a new start waits for the one still running.
struct Slot<T>(Option<Pending<T>>);

impl<T: Send + 'static> Slot<T> {
    fn start(&mut self, make: &Make<T>, cpu: bool, now: Instant) {
        let make = make.clone();
        let rx = match launch(move || make(cpu)) {
            Ok(rx) => rx,
            Err(e) => {
                let (tx, rx) = mpsc::channel();
                let _ = tx.send(Err(Fail::Refused(e)));
                rx
            }
        };
        self.0 = Some(Pending { rx, since: now });
    }

    fn answer(&mut self) -> Option<Result<T, Fail>> {
        let got = match self.0.as_ref()?.rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => {
                Err(Fail::Refused(Refusal::Device("the tracer panicked while starting".into())))
            }
        };
        self.0 = None;
        Some(got)
    }

    fn waited(&self, now: Instant) -> Option<Duration> {
        self.0.as_ref().map(|p| now.saturating_duration_since(p.since))
    }
}

/// `f` on its own thread, its answer in the channel.
pub fn launch<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> Result<Receiver<R>, Refusal> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("tracer start".into())
        .spawn(move || {
            qos::set(qos::Class::Waited);
            let _ = tx.send(f());
        })
        .map_err(|e| Refusal::Device(format!("no thread to start the tracer on ({e})")))?;
    Ok(rx)
}

struct Goal {
    pref: TracerPref,
    gpu: Option<Fail>,
    cpu: Option<Fail>,
    /// A software tracer or a refusal went out, only a late graphics card still changes that.
    answered: bool,
}

pub struct Start<T> {
    make: Make<T>,
    pub limits: Limits,
    gpu: Slot<T>,
    cpu: Slot<T>,
    goal: Option<Goal>,
}

impl<T: Send + 'static> Start<T> {
    pub fn new(make: Make<T>, limits: Limits) -> Self {
        Start { make, limits, gpu: Slot(None), cpu: Slot(None), goal: None }
    }

    pub fn begin(&mut self, pref: TracerPref) {
        self.goal = Some(Goal { pref, gpu: None, cpu: None, answered: false });
    }

    /// Auto without the graphics card, which failed for `why`.
    pub fn begin_without_gpu(&mut self, why: Fail) {
        self.goal = Some(Goal { pref: TracerPref::Auto, gpu: Some(why), cpu: None, answered: false });
    }

    /// The graphics card once more behind a stand-in that traces on, which only another tracer then replaces.
    pub fn begin_behind(&mut self, now: Instant) {
        self.gpu.start(&self.make, false, now);
        self.goal = Some(Goal { pref: TracerPref::Auto, gpu: None, cpu: None, answered: true });
    }

    /// While neither a tracer nor a refusal came yet.
    pub fn waiting(&self) -> bool {
        self.goal.as_ref().is_some_and(|g| !g.answered)
    }

    pub fn poll(&mut self, now: Instant) -> Step<T> {
        let Some(g) = &mut self.goal else {
            // What nobody waits for any more is let go here.
            self.gpu.answer();
            self.cpu.answer();
            return Step::Idle;
        };
        if g.pref == TracerPref::Cpu {
            self.gpu.answer();
        } else if g.gpu.is_none() {
            if self.gpu.0.is_none() && !g.answered {
                self.gpu.start(&self.make, false, now);
            }
            let waited = self.gpu.waited(now).unwrap_or_default();
            match self.gpu.answer() {
                Some(Ok(t)) => {
                    if waited >= self.limits.late {
                        log::info!("tracer: the GPU answered after {:.0} s", waited.as_secs_f64());
                    }
                    self.goal = None;
                    return Step::Made(t, Made::Gpu);
                }
                Some(Err(f)) => {
                    log::info!("tracer: GPU refused, {}", f.text());
                    g.gpu = Some(f);
                }
                None => {}
            }
        }
        let hopes = g.pref != TracerPref::Cpu && g.gpu.is_none();
        let gpu_waited = if hopes { self.gpu.waited(now) } else { None };
        if g.answered && gpu_waited.is_none() {
            self.goal = None;
            self.cpu.answer();
            return Step::Idle;
        }
        let cpu_turn = match g.pref {
            TracerPref::Gpu => false,
            TracerPref::Cpu => true,
            TracerPref::Auto => gpu_waited.is_none_or(|w| w >= self.limits.stand_in),
        };
        if g.answered || g.pref == TracerPref::Gpu {
            self.cpu.answer();
        } else if cpu_turn && g.cpu.is_none() {
            if self.cpu.0.is_none() {
                self.cpu.start(&self.make, true, now);
            }
            match self.cpu.answer() {
                Some(Ok(t)) => {
                    g.answered = true;
                    return Step::Made(t, Made::Cpu);
                }
                Some(Err(f)) => {
                    log::info!("tracer: software adapter refused, {}", f.text());
                    g.cpu = Some(f);
                }
                None => {
                    return Step::Wait(if gpu_waited.is_some() { Avail::StandIn } else { Avail::Preparing });
                }
            }
        }
        if g.answered {
            return Step::Idle;
        }
        if let Some(waited) = gpu_waited {
            // A refusal can be tried again, so it goes out though the graphics card may still answer.
            if let Some(f @ (Fail::WarmUp(_) | Fail::CpuCrashed(_))) = &g.cpu {
                g.answered = true;
                return Step::Failed(f.clone());
            }
            return Step::Wait(if waited >= self.limits.late { Avail::Late } else { Avail::Probing });
        }
        let g = self.goal.take().expect("matched above");
        Step::Failed(reason(g.gpu, g.cpu))
    }
}

/// Why every attempt failed: the software adapter's warm up or crash, which can be tried again, else the GPU's reason,
/// unless it only found software graphics and the software adapter then failed too.
pub fn reason(gpu: Option<Fail>, cpu: Option<Fail>) -> Fail {
    match (gpu, cpu) {
        (_, Some(f @ (Fail::WarmUp(_) | Fail::CpuCrashed(_))))
        | (Some(Fail::Refused(Refusal::Cpu { .. })), Some(f)) => f,
        (Some(f), _) | (None, Some(f)) => f,
        (None, None) => Fail::Refused(Refusal::NoAdapter),
    }
}
