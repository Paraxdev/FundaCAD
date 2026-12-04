//! A drag's rebuilds coalesced, so a handle sends the engine its newest values at a steady pace and once more on
//! release.

#[cfg(test)]
#[path = "throttle_tests.rs"]
mod tests;

/// How often a handle's drag rebuilds the body at most. FC1 waits 120 ms after the last change; a drag here
/// rebuilds while it goes on as well, at this pace, and once more on release.
pub const REBUILD_GAP_MS: u64 = 60;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Flush {
    Now,
    /// Hold the change, and send it this many ms on unless another flush comes first.
    After(u64),
    /// Held already, a flush is on its way.
    Held,
}

/// A drag's rebuilds coalesced: the times, in ms, of the last change sent and of the flush waiting.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Throttle {
    sent: Option<u64>,
    due: Option<u64>,
}

impl Throttle {
    /// A change at `now`: send it, or hold it for the flush the gap allows.
    pub fn change(&mut self, now: u64) -> Flush {
        if self.due.is_some() {
            return Flush::Held;
        }
        match self.sent {
            Some(t) if now < t + REBUILD_GAP_MS => {
                let wait = t + REBUILD_GAP_MS - now;
                self.due = Some(now + wait);
                Flush::After(wait)
            }
            _ => {
                self.sent = Some(now);
                Flush::Now
            }
        }
    }

    /// The held change went out at `now`, by its timer or a release.
    pub fn flushed(&mut self, now: u64) {
        self.sent = Some(now);
        self.due = None;
    }

    #[cfg(test)]
    pub fn holding(&self) -> bool {
        self.due.is_some()
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}
