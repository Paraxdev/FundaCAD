//! What the console shows and the problem report quotes of this run's log, FundaCAD 1's ui/logStore.ts: the newest
//! lines, user names hidden, the least severe going first once there are too many.

#[cfg(test)]
#[path = "entries_tests.rs"]
mod tests;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

pub const MAX: usize = 500;
/// One entry's text, a shader compiler can answer with a whole file.
pub const TEXT_CAP: usize = 16 << 10;
/// The target of what the person was told, see [`notice`].
const NOTICE: &str = "notice";

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: u64,
    pub level: log::Level,
    /// Since the start, as the log file counts.
    pub at: Duration,
    /// The module it came from, or [`NOTICE`].
    pub source: String,
    pub text: String,
}

impl Entry {
    /// The person was told it.
    pub fn is_notice(&self) -> bool {
        self.source == NOTICE
    }

    /// As the log file has it.
    pub fn line(&self) -> String {
        line(self.at, self.level, &self.source, &self.text)
    }
}

pub fn line(at: Duration, level: log::Level, source: &str, text: impl std::fmt::Display) -> String {
    let what = if source == NOTICE { "toast: " } else { "" };
    format!("{:>8.3} [{level}] {what}{text}", at.as_secs_f64())
}

#[derive(Default)]
struct Ring {
    entries: VecDeque<Entry>,
    last: u64,
}

impl Ring {
    const fn new() -> Self {
        Ring { entries: VecDeque::new(), last: 0 }
    }

    fn push(&mut self, level: log::Level, at: Duration, source: &str, text: &str) {
        if self.entries.len() >= MAX {
            let least = self.entries.iter().map(|e| e.level).max();
            if let Some(gone) = self.entries.iter().position(|e| Some(e.level) == least) {
                self.entries.remove(gone);
            }
        }
        self.last += 1;
        let text = super::report::cut(&super::report::redact(text), TEXT_CAP);
        self.entries.push_back(Entry { id: self.last, level, at, source: source.to_owned(), text });
    }
}

/// Goes up with every change, so a view can tell when to redraw.
static CHANGES: AtomicUsize = AtomicUsize::new(0);

#[cfg(not(test))]
fn with<T>(f: impl FnOnce(&mut Ring) -> T) -> Option<T> {
    static RING: std::sync::Mutex<Ring> = std::sync::Mutex::new(Ring::new());
    super::logfile::guard(&RING).map(|mut r| f(&mut r))
}

/// Each test has entries of its own.
#[cfg(test)]
fn with<T>(f: impl FnOnce(&mut Ring) -> T) -> Option<T> {
    thread_local!(static RING: std::cell::RefCell<Ring> = const { std::cell::RefCell::new(Ring::new()) });
    RING.with(|r| r.try_borrow_mut().ok().map(|mut r| f(&mut r)))
}

pub fn push(level: log::Level, at: Duration, source: &str, text: &str) {
    with(|r| r.push(level, at, source, text));
    CHANGES.fetch_add(1, Ordering::Relaxed);
}

pub fn clear() {
    with(|r| r.entries.clear());
    CHANGES.fetch_add(1, Ordering::Relaxed);
}

/// Oldest first.
pub fn all() -> Vec<Entry> {
    with(|r| r.entries.iter().cloned().collect()).unwrap_or_default()
}

/// Logs what the person is told, and gives the entry it became.
pub fn notice(level: log::Level, text: &str) -> Option<u64> {
    log::log!(target: NOTICE, level, "{text}");
    // No test starts the logger.
    #[cfg(test)]
    push(level, Duration::ZERO, NOTICE, text);
    with(|r| r.entries.iter().rev().find(|e| e.level == level && e.source == NOTICE).map(|e| e.id))?
}

pub fn changes() -> usize {
    CHANGES.load(Ordering::Relaxed)
}
