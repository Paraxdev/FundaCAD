//! Tells when the view stays slow although a moving frame is lowered, FundaCAD 1's stutterWatch.ts.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

#[cfg(test)]
#[path = "stutter_tests.rs"]
mod tests;

/// About 22 frames a second. A power plan that holds a laptop to 30 sits at 33 ms and is not slow.
pub const SLOW_MS: f32 = 45.0;
/// How much moving a verdict needs behind it, and how many frames at least.
pub const WINDOW_MS: f32 = 3000.0;
const FEWEST: usize = 12;
/// A longer gap is a stall, not a frame.
const LONGEST_MS: f32 = 2000.0;
/// How long after a load, a rebuild or a resize the frames say nothing about the machine.
pub const CALM: Duration = Duration::from_secs(3);
/// No frame for this long, and the machine may have been asleep.
const ASLEEP: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct Stutter {
    frames: VecDeque<f32>,
    total: f32,
    busy: Option<Instant>,
    drawn: Option<Instant>,
}

impl Stutter {
    /// A frame is drawn at `now`, `busy` where something besides the camera keeps the machine at work.
    pub fn drawn(&mut self, busy: bool, now: Instant) {
        let slept = self.drawn.replace(now).is_none_or(|d| now.saturating_duration_since(d) >= ASLEEP);
        if busy || slept {
            self.busy = Some(now);
            self.reset();
        }
    }

    /// Takes the time a moving frame took, true once the last seconds of moving were slow.
    pub fn sample(&mut self, ms: f32, now: Instant) -> bool {
        if ms <= 0.0 || ms > LONGEST_MS || self.busy.is_some_and(|b| now.saturating_duration_since(b) < CALM) {
            return false;
        }
        self.frames.push_back(ms);
        self.total += ms;
        while self.frames.len() > FEWEST && self.total - self.frames[0] >= WINDOW_MS {
            self.total -= self.frames.pop_front().expect("more than the fewest");
        }
        self.frames.len() >= FEWEST
            && self.total >= WINDOW_MS
            && super::motion_quality::median(self.frames.make_contiguous()) > SLOW_MS
    }

    pub fn reset(&mut self) {
        (self.frames, self.total) = Default::default();
    }
}
