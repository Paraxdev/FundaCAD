//! The frame rate readout, FundaCAD 1's viewport/fpsMeter.ts. Rendering is on demand, so no frames reads "render
//! idle" rather than 0 fps.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

const WINDOW: Duration = Duration::from_millis(1000);
const IDLE_AFTER: Duration = Duration::from_millis(400);
pub const REFRESH: Duration = Duration::from_millis(250);

#[derive(Clone, Debug, PartialEq)]
pub enum Reading {
    Idle,
    Rate { fps: f64, ms: f64 },
}

#[derive(Default)]
pub struct FpsMeter {
    stamps: VecDeque<Instant>,
    /// The readout's own repaint draws a frame too, which must not count or it would never read idle.
    skip_next: bool,
}

impl FpsMeter {
    pub fn frame(&mut self, now: Instant) {
        if std::mem::take(&mut self.skip_next) {
            return;
        }
        self.stamps.push_back(now);
        while self.stamps.front().is_some_and(|s| now.duration_since(*s) > WINDOW) {
            self.stamps.pop_front();
        }
    }

    pub fn skip_next(&mut self) {
        self.skip_next = true;
    }

    /// None while too few frames came in to say, so the readout keeps what it shows.
    pub fn reading(&self, now: Instant) -> Option<Reading> {
        let Some(&last) = self.stamps.back() else { return Some(Reading::Idle) };
        if now.saturating_duration_since(last) > IDLE_AFTER {
            return Some(Reading::Idle);
        }
        let first = *self.stamps.front()?;
        let n = self.stamps.len();
        let span = last.duration_since(first).as_secs_f64() * 1000.;
        if n < 2 || span <= 0. {
            return None;
        }
        Some(Reading::Rate { fps: (n - 1) as f64 / span * 1000., ms: span / (n - 1) as f64 })
    }
}
