//! Cheaper frames while the camera moves on a machine too slow for full ones, as FundaCAD 1's motionQuality.ts.

use std::time::{Duration, Instant};

use super::camera::Camera;
use crate::prefs::render_mode::RenderMode;

#[cfg(test)]
#[path = "motion_quality_tests.rs"]
mod tests;

/// Device pixels per side against the full size, the full one first.
pub const LEVELS: [f32; 3] = [1.0, 0.75, 0.5];
/// A median frame above this, under 25 a second, is slow. Above the 33 ms of a power plan that holds a laptop to 30
/// frames a second, which fewer pixels cannot help.
pub const BUDGET_MS: f32 = 40.0;
/// Frames per verdict.
pub const WINDOW: usize = 4;
/// A level measured slow is not tried again for this long, twice as long after every try that failed.
const REMEMBER_SLOW: Duration = Duration::from_secs(30);
const MOST_DOUBLINGS: u32 = 4;
/// A step down has to take this share off the median, or pixels are not what the frame costs and it is undone for good.
const MIN_GAIN: f32 = 0.1;
/// A level this long well inside the budget may try the one above.
const PROBE: Duration = Duration::from_secs(3);
const PROBE_SHARE: f32 = 0.9;
/// A longer gap is a stall or a sleeping machine, not a frame.
const LONGEST_MS: f32 = 2000.0;

/// How long a camera move from the full size runs before the size may drop, so a nudge stays sharp.
pub const FIRST: Duration = Duration::from_millis(150);
/// How long the camera has to stay still before the full size is back.
pub const REST: Duration = Duration::from_millis(350);

#[derive(Default)]
pub struct MotionQuality {
    level: usize,
    /// Levels that turned out not to pay off are left out from the end.
    left_out: usize,
    window: Vec<f32>,
    skip: u32,
    last_median: f32,
    /// The median and level the last step down came from, until the next verdict tells whether it paid off.
    stepped: Option<(f32, usize)>,
    slow: Option<(usize, Instant)>,
    since: Option<Instant>,
    /// Whether a try led to the level, which has not held yet.
    trying: bool,
    failed: u32,
}

impl MotionQuality {
    pub fn scale(&self) -> f32 {
        LEVELS[self.level]
    }

    /// Takes the time one moving frame took.
    pub fn sample(&mut self, ms: f32, now: Instant) {
        if ms <= 0.0 || ms > LONGEST_MS {
            return;
        }
        if self.skip > 0 {
            self.skip -= 1;
            return;
        }
        self.window.push(ms);
        if self.window.len() < WINDOW {
            return;
        }
        let median = median(&self.window);
        self.window.clear();
        self.last_median = median;
        if self.trying && self.held(now) >= PROBE {
            (self.trying, self.failed) = (false, 0);
        }
        let last = LEVELS.len() - 1 - self.left_out;
        if let Some((from, level)) = self.stepped.take() {
            if median > from * (1.0 - MIN_GAIN) {
                self.left_out = LEVELS.len() - 1 - level;
                return self.go(level, now);
            }
        }
        if median > BUDGET_MS && self.level < last {
            // Straight to the level whose share of the pixels fits, every change makes the targets anew.
            let share = |l: usize| (LEVELS[l] / LEVELS[self.level]).powi(2);
            let mut next = self.level + 1;
            while next < last && median * share(next) > BUDGET_MS * 0.75 {
                next += 1;
            }
            if self.trying {
                self.failed = (self.failed + 1).min(MOST_DOUBLINGS);
            }
            self.slow = Some((next - 1, now + REMEMBER_SLOW * 2u32.pow(self.failed)));
            self.stepped = Some((median, self.level));
            return self.go(next, now);
        }
        if self.may_rise(now) {
            let up = (LEVELS[self.level - 1] / LEVELS[self.level]).powi(2);
            // Priced as if pixels were all of the frame, so a rise that passes does not bounce back.
            if median * up < BUDGET_MS * 0.75 {
                self.go(self.level - 1, now);
            } else {
                self.probe(median, now);
            }
        }
    }

    /// The camera came to rest. A move with time to spare lets the next one try a level up.
    pub fn settle(&mut self, now: Instant) {
        self.window.clear();
        self.stepped = None;
        let median = std::mem::take(&mut self.last_median);
        if median > 0.0 && self.may_rise(now) {
            if median < BUDGET_MS / 2.0 {
                self.go(self.level - 1, now);
            } else {
                self.probe(median, now);
            }
        }
    }

    /// The next frame pays for new targets, not for the drawing alone.
    pub fn skip_next(&mut self) {
        self.skip = 1;
    }

    fn held(&self, now: Instant) -> Duration {
        self.since.map_or(Duration::MAX, |s| now.saturating_duration_since(s))
    }

    fn may_rise(&self, now: Instant) -> bool {
        self.level > 0 && !self.slow.is_some_and(|(l, until)| l == self.level - 1 && now < until)
    }

    fn probe(&mut self, median: f32, now: Instant) {
        if median < BUDGET_MS * PROBE_SHARE && self.held(now) >= PROBE {
            self.go(self.level - 1, now);
            self.trying = true;
        }
    }

    fn go(&mut self, level: usize, now: Instant) {
        self.level = level;
        self.since = Some(now);
        self.trying = false;
        self.last_median = 0.0;
        self.window.clear();
        self.skip = 1;
    }
}

pub(super) fn median(ms: &[f32]) -> f32 {
    let mut s = ms.to_vec();
    s.sort_by(f32::total_cmp);
    let mid = s.len() / 2;
    if s.len() % 2 == 1 {
        s[mid]
    } else {
        (s[mid - 1] + s[mid]) / 2.0
    }
}

/// What the live view draws at while the camera moves, and back at rest.
#[derive(Default)]
pub struct Pace {
    quality: MotionQuality,
    /// When the view began to build the frame.
    pub began: Option<Instant>,
    lowered: Option<f32>,
    mode: Option<RenderMode>,
    seen: Option<Camera>,
    /// When the camera last moved and when the move began.
    moved: Option<(Instant, Instant)>,
}

impl Pace {
    /// The share of the full size a frame draws at, `bound` telling whether its pixels are what it costs. The second is
    /// true where the camera moved since the frame before.
    pub fn frame(&mut self, camera: &Camera, bound: bool, mode: RenderMode, now: Instant) -> (f32, bool) {
        if self.mode.replace(mode).is_some_and(|m| m != mode) {
            self.quality = MotionQuality::default();
        }
        let moved = self.seen.as_ref().is_some_and(|s| s != camera);
        if moved || self.seen.is_none() {
            self.seen = Some(camera.clone());
        }
        // Ahead of the new move, as a view that was never lowered draws no frame at rest.
        if self.moved.is_some_and(|(last, _)| now.saturating_duration_since(last) >= REST) {
            self.moved = None;
            self.quality.settle(now);
        }
        if moved {
            let began = self.moved.map_or(now, |(_, began)| began);
            self.moved = Some((now, began));
        }
        let want = match self.moved {
            Some((_, began)) if bound && (self.reduced() || now.saturating_duration_since(began) >= FIRST) => {
                self.quality.scale()
            }
            _ => 1.0,
        };
        if want != self.share() {
            self.lowered = (want < 1.0).then_some(want);
            self.quality.skip_next();
        }
        (want, moved)
    }

    /// Takes how long the frame just drawn took, where its size is the one the level asks for.
    pub fn took(&mut self, ms: f32, bound: bool, now: Instant) {
        // The rest counts from the frame's end, or one longer than the rest would end the move.
        if let Some((last, _)) = &mut self.moved {
            *last = now;
        }
        if bound && self.share() == self.quality.scale() {
            self.quality.sample(ms, now);
        }
    }

    /// True while a frame below the full size shows, which wants more frames until the full size is back.
    pub fn reduced(&self) -> bool {
        self.lowered.is_some()
    }

    fn share(&self) -> f32 {
        self.lowered.unwrap_or(1.0)
    }
}
