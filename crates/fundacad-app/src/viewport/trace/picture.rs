//! Render's path traced Save picture, after FundaCAD 1's RenderCamera.vue: a second accumulation the tracer thread
//! takes to the chosen samples beside the view, denoised once at the end.

use super::limits::Limits;
use super::worker::{worker, Cmd};
use fundacad_tracer::MAX_SEED;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher as _, Hasher as _};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// About a 4K frame, as FundaCAD 1's pictureMegapixels: the tracer keeps several float targets of the picture's
/// size, and the denoiser more.
pub const PICTURE_PIXELS: u64 = 3840 * 2160;
/// tracer picture.rs AOV_BYTES, the largest buffer per pixel a picture binds.
const AOV_BYTES: u64 = 32;

/// The size a picture of a `w` x `h` view at `scale` is traced at: at most `scale` times the view, PICTURE_PIXELS
/// and what a buffer of `buffer_limit` bytes holds. None for an empty view.
pub fn traced_size(w: f32, h: f32, scale: f32, buffer_limit: u64) -> Option<(u32, u32)> {
    if !(w >= 1. && h >= 1. && scale > 0.) {
        return None;
    }
    let area = f64::from(w) * f64::from(h);
    let most = PICTURE_PIXELS.min(buffer_limit / AOV_BYTES) as f64;
    let k = f64::from(scale).min((most / area).sqrt());
    let mut k = (k * 1000.).floor() / 1000.;
    for _ in 0..64 {
        let (pw, ph) = ((f64::from(w) * k).round() as u32, (f64::from(h) * k).round() as u32);
        if pw >= 1 && ph >= 1 && fundacad_tracer::picture_refusal(pw, ph, buffer_limit).is_none() {
            return Some((pw, ph));
        }
        k *= 0.98;
    }
    None
}

/// Whether a picture of this size can be traced with buffers of `buffer_limit` bytes.
pub fn fits((w, h): (u32, u32), buffer_limit: u64) -> bool {
    u64::from(w) * u64::from(h) <= PICTURE_PIXELS && fundacad_tracer::picture_refusal(w, h, buffer_limit).is_none()
}

/// The finished picture, sRGB RGBA rows top first.
#[derive(Clone)]
pub struct Shot {
    pub pixels: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// Where the tracer thread is with picture `id`.
#[derive(Clone)]
pub enum Phase {
    Tracing { samples: u32, total: u32 },
    Denoising { total: u32 },
    Done(Result<Arc<Shot>, String>),
}

#[derive(Clone)]
pub struct Status {
    pub id: u64,
    pub phase: Phase,
}

/// What a picture asks the tracer for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Request {
    pub id: u64,
    pub width: u32,
    pub height: u32,
    /// How much of the view's height it holds.
    pub share: f32,
    pub limits: Limits,
}

static NEXT: AtomicU64 = AtomicU64::new(1);
/// The picture asked for last; news of any other is stale.
static REQUESTED: AtomicU64 = AtomicU64::new(0);

/// The values a picture is traced with, a seed of its own when it asks for one.
pub fn seeded(limits: Limits, random: u64) -> Limits {
    let seed = if limits.new_seed { (random % (u64::from(MAX_SEED) + 1)) as u32 } else { limits.seed };
    Limits { seed, ..limits }
}

/// Starts a picture of the middle `share` of the view's height on the tracer thread, returning its id.
pub fn start((width, height): (u32, u32), share: f32, limits: Limits) -> u64 {
    let limits = seeded(limits, RandomState::new().build_hasher().finish());
    let samples = limits.sample_cap.max(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    REQUESTED.store(id, Ordering::Relaxed);
    let w = worker();
    *w.shared.picture.lock().unwrap_or_else(|p| p.into_inner()) =
        Some(Status { id, phase: Phase::Tracing { samples: 0, total: samples } });
    w.send(Cmd::Picture(Request { id, width, height, share, limits }));
    id
}

pub fn cancel(id: u64) {
    let w = worker();
    // Seen by the worker between slices and after the denoise, which a queued command would wait behind.
    w.shared.cancelled.store(id, Ordering::Relaxed);
    let _ = REQUESTED.compare_exchange(id, 0, Ordering::Relaxed, Ordering::Relaxed);
    w.send(Cmd::CancelPicture(id));
    let mut s = w.shared.picture.lock().unwrap_or_else(|p| p.into_inner());
    if s.as_ref().is_some_and(|s| s.id == id) {
        *s = None;
    }
}

/// Picture `id`'s phase, None once cancelled or taken.
pub fn status(id: u64) -> Option<Phase> {
    if !is_current(id, REQUESTED.load(Ordering::Relaxed)) {
        return None;
    }
    let w = worker();
    let mut s = w.shared.picture.lock().unwrap_or_else(|p| p.into_inner());
    let phase = s.as_ref().filter(|s| s.id == id).map(|s| s.phase.clone())?;
    if matches!(phase, Phase::Done(_)) {
        *s = None;
    }
    Some(phase)
}

/// Whether news of picture `id` is for the one asked for last, `requested`, 0 once that was cancelled.
pub fn is_current(id: u64, requested: u64) -> bool {
    id != 0 && id == requested
}

/// Slices with no new sample before a picture counts as stuck: about a minute of PICTURE_SLICE on a GPU, longer on
/// the software adapter, whose kernels compile at their first dispatch.
pub fn stall_slices(cpu: bool) -> u32 {
    if cpu {
        6000
    } else {
        1500
    }
}

/// The stalled slice count after one that left the samples at `samples`, the most so far being `best`. A restart
/// to 0 does not count as progress, so a picture restarted over and over is stuck too.
pub fn stalled_after(stalled: u32, best: u32, samples: u32) -> u32 {
    if samples > best {
        0
    } else {
        stalled + 1
    }
}

/// The share of the bar filled for `done` of `total` samples.
pub fn fraction(done: u32, total: u32) -> f32 {
    if total == 0 {
        0.
    } else {
        (done.min(total) as f32 / total as f32).clamp(0., 1.)
    }
}
