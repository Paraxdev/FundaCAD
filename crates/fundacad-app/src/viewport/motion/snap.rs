//! FundaCAD 1's zoomSnap: a zoom's last stretch moves nothing a person can see but keeps restarting Path traced, so it
//! lands early. Scaling about an anchor shifts a point by the log left, times its pixels from the anchor's pixel,
//! times anchor depth over point depth, so the log that may be dropped follows from the nearest surface in view.

use std::time::{Duration, Instant};

use glam::{Vec2, Vec3};

use super::super::camera::{fov_y, Camera};
use super::super::clip;

#[cfg(test)]
#[path = "snap_tests.rs"]
mod tests;

type Box3 = (Vec3, Vec3);

/// What a landing adds to its frame, on top of the spring's own step that frame.
pub const ZOOM_SNAP_PX: f32 = 0.1;
/// How many times the largest possible snap a zoom has left when it starts looking.
pub const SWEEP_FROM: f32 = 8.0;
pub const RAY_BUDGET: Duration = Duration::from_millis(2);
const RAYS: usize = 45;
const RAY_TRUST: f32 = 8.0;
const GOLDEN: f32 = 0.618_034;

/// What the sweep looks at: the view's size, the depth of the model or the plane under a pixel for a camera, a ray
/// budget a frame and the clock it is spent by.
pub struct Look<'a> {
    pub size: Vec2,
    pub depth_under: &'a dyn Fn(&Camera, Vec2) -> Option<f32>,
    pub budget: Duration,
    pub now: &'a dyn Fn() -> Instant,
}

/// The frame's corners, edge midpoints and centre, where a wall beside the eye is nearest, then points that share no
/// column or row, so a bar of either direction wider than about a sixteenth of the frame meets one.
fn ray_pixel(k: usize, size: Vec2) -> Vec2 {
    if k < 9 {
        return Vec2::new((k % 3) as f32 / 2.0 * size.x, (k / 3) as f32 / 2.0 * size.y);
    }
    let i = k as f32 - 8.5;
    Vec2::new(i / (RAYS - 9) as f32 * size.x, (i * GOLDEN).fract() * size.y)
}

/// Looks for the nearest surface in view a budget at a time, as a ray over a big model can take milliseconds.
#[derive(Clone, Debug)]
pub struct NearestSweep {
    /// The zoom's goal when the look started, to tell when a stream of small steps has outrun it.
    pub goal: f32,
    /// Rays a frame an earlier look managed, 0 for none, and whether that look was on this model.
    before: f32,
    before_here: bool,
    cast: usize,
    frames: usize,
    gave_up: bool,
    was_slow: bool,
    seen: Option<f32>,
    /// What the part boxes say, worked out once the rays are in, as the rest of the tail barely moves the view.
    pub boxes: Option<(f32, bool)>,
}

impl NearestSweep {
    pub fn new(goal: f32, before: f32, before_here: bool) -> Self {
        Self { goal, before, before_here, cast: 0, frames: 0, gave_up: false, was_slow: false, seen: None, boxes: None }
    }

    /// True once every ray is in. Casts at least one each frame, until the rest of them, at the pace so far, would
    /// come after `frames_left`, when the spring has landed anyway.
    pub fn advance(&mut self, cam: &Camera, look: &Look, frames_left: impl FnOnce() -> usize) -> bool {
        if self.cast >= RAYS {
            return true;
        }
        if self.gave_up {
            return false;
        }
        let mut frames_left = Some(frames_left);
        let mut left = None;
        let mut left_now = || *left.get_or_insert_with(|| frames_left.take().map_or(0, |f| f()));
        if self.frames == 0 && self.before > 0.0 {
            self.was_slow = self.late(self.before, left_now());
            self.gave_up = self.was_slow && self.before_here;
            if self.gave_up {
                return false;
            }
        }
        self.frames += 1;
        let until = (look.now)() + look.budget;
        while self.cast < RAYS {
            let at = ray_pixel(self.cast, look.size);
            self.cast += 1;
            if let Some(d) = (look.depth_under)(cam, at).filter(|d| *d > 0.0) {
                self.seen = Some(self.seen.map_or(d, |s| s.min(d)));
            }
            if (look.now)() >= until {
                break;
            }
        }
        if self.cast >= RAYS {
            return true;
        }
        if self.paced() {
            self.gave_up = self.late(self.cast as f32 / self.frames as f32, left_now());
        }
        false
    }

    /// Rays a frame, once all are in or the pace so far counts, else 0.
    pub fn pace(&self) -> f32 {
        if self.cast >= RAYS || self.paced() {
            self.cast as f32 / self.frames as f32
        } else {
            0.0
        }
    }

    /// One slow ray can be a hitch rather than the model, so the pace counts from a second frame, or from the first
    /// when the model was slow before it changed.
    fn paced(&self) -> bool {
        self.frames > 1 || (self.frames == 1 && self.was_slow)
    }

    fn late(&self, pace: f32, frames_left: usize) -> bool {
        (RAYS - self.cast) as f32 > frames_left as f32 * pace
    }

    pub fn nearest(&self) -> Option<f32> {
        self.seen
    }
}

fn holds((lo, hi): Box3, p: Vec3) -> bool {
    p.cmpge(lo).all() && p.cmple(hi).all()
}

/// The nearest depth in the frustum of the parts whose box the eye is outside of, NaN for none, as nothing of theirs
/// can be nearer, and whether a box holds the eye, which bounds nothing.
pub fn parts_floor(cam: &Camera, aspect: f32, parts: &[Box3]) -> (f32, bool) {
    let eye = cam.eye();
    let inside = parts.iter().any(|b| holds(*b, eye));
    let outside: Vec<Box3> = parts.iter().copied().filter(|b| !holds(*b, eye)).collect();
    (clip::seen_near_depth(cam, aspect, fov_y(), &outside), inside)
}

/// The depth to answer to. Rays can pass between thin parts, so they are trusted only to within `RAY_TRUST`, and only
/// inside a box, where `floor` cannot speak for that part.
pub fn nearest_bound(seen: Option<f32>, floor: f32, inside: bool, anchor_depth: f32) -> Option<f32> {
    if floor.is_nan() && !inside {
        return seen;
    }
    let known = seen.map_or(anchor_depth, |s| s.min(anchor_depth));
    let trusted = if inside { known / RAY_TRUST } else { known };
    Some(known.min(trusted).min(if floor.is_nan() { known } else { floor }))
}

/// The log left that shifts nothing in view by more than `ZOOM_SNAP_PX`.
pub fn zoom_snap_log(cam: &Camera, size: Vec2, anchor: Vec3, nearest: Option<f32>, ortho: bool) -> f32 {
    let at = cam.pixel(anchor, size).unwrap_or(size * 0.5);
    let reach = Vec2::new(at.x.max(size.x - at.x), at.y.max(size.y - at.y)).length();
    let log = ZOOM_SNAP_PX / reach.max(1.0);
    match nearest {
        Some(n) if !ortho => log / (cam.depth(anchor) / n).max(1.0),
        _ => log,
    }
}
