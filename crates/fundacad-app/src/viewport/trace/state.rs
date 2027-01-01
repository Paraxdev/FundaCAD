//! When the traced picture runs and shows, FundaCAD 1's state.ts and host.ts as pure functions of time in ms.

/// The view counts as still this long after its last change.
pub const STILL_MS: f64 = 150.0;
/// Realtime and the trace can differ over the whole view, so each swap is half a flash (WCAG 2.3.1 counts them a
/// second): the trace comes back no sooner than this after it gave way.
pub const TRACE_RETURN_MS: f64 = 1100.0;
/// A return that the next move drops within this long is a flash pair of its own: a move rhythm is under way.
pub const RHYTHM_PAIR_MS: f64 = 1000.0;
/// In a move rhythm the trace waits for the view to rest this long, so stepping a zoom shows it once.
pub const RHYTHM_STILL_MS: f64 = 2.0 * TRACE_RETURN_MS;
pub const CROSSFADE_MS: f64 = 120.0;
/// Realtime stands until the traced picture has this many samples, as fewer are mostly noise.
pub const CLEAN_SAMPLES: u32 = 32;
/// A slow GPU shows what it has this long after its first sample.
pub const CLEAN_WAIT_MS: f64 = 2500.0;
/// No sample this long after the tracer started reads as a hung GPU.
pub const FIRST_SAMPLE_TIMEOUT_MS: f64 = 10_000.0;
/// Out of Path traced this long frees the tracer's device.
pub const IDLE_DISPOSE_MS: f64 = 60_000.0;
pub const CAP: u32 = 256;

/// The samples a still view settles at, `stored` unless FUNDACAD_TRACE_CAP asks for another count (gallery renders).
pub fn cap(stored: u32) -> u32 {
    static CAP_ENV: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();
    CAP_ENV
        .get_or_init(|| std::env::var("FUNDACAD_TRACE_CAP").ok().and_then(|v| v.parse().ok()).filter(|c| *c > 0))
        .unwrap_or(stored.max(1))
}

fn scale_env() -> Option<f32> {
    static SCALE_ENV: std::sync::OnceLock<Option<f32>> = std::sync::OnceLock::new();
    *SCALE_ENV.get_or_init(|| {
        std::env::var("FUNDACAD_TRACE_SCALE").ok().and_then(|v| v.parse().ok()).filter(|k: &f32| *k > 0.0 && *k <= 1.0)
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraceState {
    Off,
    Hidden,
    Paused,
    Moving,
    Done,
    Trace,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Inputs {
    pub pathtraced: bool,
    pub visible: bool,
    pub sectioned: bool,
    pub xray: bool,
    pub wireframe: bool,
    pub sketch_open: bool,
    pub realtime_while_moving: bool,
    pub still_ms: f64,
    pub dragging: bool,
    pub editing: bool,
    pub samples: u32,
    pub cap: u32,
}

pub fn trace_state(i: &Inputs) -> TraceState {
    if !i.pathtraced {
        return TraceState::Off;
    }
    if !i.visible {
        return TraceState::Hidden;
    }
    if i.sectioned || i.xray || i.wireframe || i.sketch_open {
        return TraceState::Paused;
    }
    if i.realtime_while_moving && (i.still_ms < STILL_MS || i.dragging || i.editing) {
        return TraceState::Moving;
    }
    if i.samples >= i.cap {
        return TraceState::Done;
    }
    TraceState::Trace
}

/// The share of the view's device pixels traced: `stored` when above 0, else FundaCAD 1's three quarters, half on a
/// dense or tall screen. A print is traced whole, its lines fade out in a smaller picture sooner than in Realtime.
pub fn render_scale(dpr: f32, css_height: f32, stored: f32, printed: bool) -> f32 {
    if let Some(k) = scale_env() {
        return k;
    }
    if stored > 0.0 {
        return stored.min(1.0);
    }
    if printed {
        1.0
    } else if dpr > 1.5 || css_height * dpr > 1440.0 {
        0.5
    } else {
        0.75
    }
}

/// Whether a traced picture of `samples` is clean enough to take Realtime's place, `finished` when it is denoised or
/// no more come.
pub fn clean(samples: u32, finished: bool, traced_ms: f64) -> bool {
    samples > 0 && (finished || samples >= CLEAN_SAMPLES || traced_ms >= CLEAN_WAIT_MS)
}

/// The picture under way: its mark, when its first sample was seen and whether it was ready to show, which it stays.
#[derive(Clone, Copy, Debug, Default)]
pub struct Came(Option<(u64, f64, bool)>);

impl Came {
    /// Whether the picture `mark` can show with its `samples`, `fewer` when any will do.
    pub fn ready(&mut self, mark: u64, now: f64, fewer: bool, samples: u32, finished: bool) -> bool {
        let (since, was) = self.0.filter(|c| c.0 == mark).map_or((now, false), |c| (c.1, c.2));
        let ready = was || fewer || clean(samples, finished, now - since);
        self.0 = Some((mark, since, ready));
        ready
    }
}

/// Whether the traced picture is up, with FundaCAD 1's return delay and move rhythm.
#[derive(Clone, Debug)]
pub struct Shown {
    pub on: bool,
    up_at: f64,
    left_at: f64,
    rhythm_still: f64,
}

impl Default for Shown {
    fn default() -> Self {
        Shown { on: false, up_at: 0.0, left_at: f64::NEG_INFINITY, rhythm_still: 0.0 }
    }
}

impl Shown {
    /// A frame while tracing or done: `up` once the picture is clean enough, `hold` with Realtime while moving off.
    pub fn tracing(&mut self, now: f64, up: bool, hold: bool, still_ms: f64) {
        let back = now - self.left_at >= TRACE_RETURN_MS && (hold || still_ms >= self.rhythm_still);
        self.set(now, up && (self.on || back), false);
    }

    pub fn set(&mut self, now: f64, on: bool, moved: bool) {
        if on == self.on {
            return;
        }
        self.on = on;
        if on {
            self.up_at = now;
        } else {
            if now - self.up_at >= RHYTHM_PAIR_MS {
                self.rhythm_still = 0.0;
            } else if moved && self.left_at > f64::NEG_INFINITY {
                self.rhythm_still = RHYTHM_STILL_MS;
            }
            self.left_at = now;
        }
    }

    /// How far in the traced picture is, 0 to 1, fading in over CROSSFADE_MS.
    pub fn opacity(&self, now: f64) -> f32 {
        if !self.on {
            0.0
        } else {
            ((now - self.up_at) / CROSSFADE_MS).clamp(0.0, 1.0) as f32
        }
    }
}

/// The trace waiting for the kernel its scene needs to be built.
#[derive(Clone, Copy, Debug, Default)]
pub struct Preparing {
    mark: Option<u64>,
}

impl Preparing {
    /// `kernels` are the built ones, none before a tracer opened, and `sampled` whether `mark` has a sample yet. Once
    /// a mark waited it counts as waiting up to its first sample, so the held picture does not drop out in between.
    pub fn step(&mut self, mark: u64, kernels: &[bool], need: usize, sampled: bool) -> bool {
        let missing = kernels.contains(&true) && !kernels[need];
        if sampled {
            self.mark = None;
        } else if missing {
            self.mark = Some(mark);
        }
        self.mark == Some(mark)
    }
}

/// How far a frame that just replaced another is in, 0 to 1.
pub fn crossfade(since_ms: f64) -> f32 {
    (since_ms / CROSSFADE_MS).clamp(0.0, 1.0) as f32
}
