//! Render's path traced Save picture, after FundaCAD 1's RenderCamera.vue: a second accumulation the tracer thread
//! takes to the chosen samples beside the view, denoised once at the end.

use super::worker::{worker, Cmd};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// FundaCAD 1's SAMPLES.
pub const SAMPLES: [u32; 3] = [64, 256, 1024];
pub const DEFAULT_SAMPLES: u32 = 256;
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    pub id: u64,
    pub width: u32,
    pub height: u32,
    pub samples: u32,
}

static NEXT: AtomicU64 = AtomicU64::new(1);
/// The picture asked for last; news of any other is stale.
static REQUESTED: AtomicU64 = AtomicU64::new(0);

/// Starts a picture on the tracer thread, returning its id.
pub fn start(width: u32, height: u32, samples: u32) -> u64 {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    REQUESTED.store(id, Ordering::Relaxed);
    let w = worker();
    *w.shared.picture.lock().unwrap_or_else(|p| p.into_inner()) =
        Some(Status { id, phase: Phase::Tracing { samples: 0, total: samples.max(1) } });
    w.send(Cmd::Picture(Request { id, width, height, samples: samples.max(1) }));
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
