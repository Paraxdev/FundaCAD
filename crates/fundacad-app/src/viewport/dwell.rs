//! FundaCAD 1's DwellIntent (viewport/clickIntent.ts): under the default filter a body lights and is taken whole on
//! arrival, and once the cursor has rested on it for the hover delay the face or edge under it is what a click takes.

#[cfg(test)]
#[path = "dwell_tests.rs"]
mod tests;

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use gpui::*;

use super::Viewport;
use crate::selection::Pick;

/// FundaCAD 1's default hover delay, 800 ms.
pub const HOVER_DWELL: Duration = Duration::from_millis(800);
pub const MIN_DWELL_MS: u64 = 200;
pub const MAX_DWELL_MS: u64 = 2000;
/// FundaCAD 1's `fundacad.hoverDwellMs`.
pub const DWELL_KEY: &str = "hoverDwellMs";

#[cfg(not(test))]
static DWELL_MS: AtomicU64 = AtomicU64::new(800);

// Tests run side by side in one process, so each thread has a delay of its own.
#[cfg(test)]
thread_local!(static DWELL_MS: AtomicU64 = const { AtomicU64::new(800) });

fn chosen<R>(f: impl FnOnce(&AtomicU64) -> R) -> R {
    #[cfg(not(test))]
    return f(&DWELL_MS);
    #[cfg(test)]
    DWELL_MS.with(f)
}

/// FundaCAD 1's asDwellMs: a number or a numeric string, rounded into the slider's range, None for anything else.
pub fn as_dwell_ms(v: &serde_json::Value) -> Option<u64> {
    let n = match v {
        serde_json::Value::Number(n) => n.as_f64()?,
        serde_json::Value::String(s) if !s.trim().is_empty() => s.trim().parse::<f64>().ok()?,
        _ => return None,
    };
    n.is_finite().then(|| n.clamp(MIN_DWELL_MS as f64, MAX_DWELL_MS as f64).round() as u64)
}

/// The hover delay the person chose.
pub fn hover_dwell() -> Duration {
    Duration::from_millis(chosen(|ms| ms.load(Ordering::Relaxed)))
}

/// Puts the stored hover delay on the view, at startup.
pub fn apply_stored() {
    let stored = crate::settings::read::<serde_json::Value>(DWELL_KEY);
    let ms = stored.as_ref().and_then(as_dwell_ms).unwrap_or(HOVER_DWELL.as_millis() as u64);
    chosen(|d| d.store(ms, Ordering::Relaxed));
}

/// Stores a new hover delay, kept in range.
pub fn set_dwell_ms(ms: u64) {
    let ms = ms.clamp(MIN_DWELL_MS, MAX_DWELL_MS);
    chosen(|d| d.store(ms, Ordering::Relaxed));
    crate::settings::write(DWELL_KEY, &ms);
}
/// The timer fires a little after the delay so the repaint finds it elapsed.
const SLACK: Duration = Duration::from_millis(20);

#[derive(Default)]
pub struct Dwell {
    cur: Option<(String, Instant)>,
}

impl Dwell {
    /// The cursor is over `body`, or over none. True when this starts a new pause, the moment to arm a timer.
    pub fn hover(&mut self, body: Option<&str>, now: Instant) -> bool {
        let Some(body) = body else {
            self.cur = None;
            return false;
        };
        if self.cur.as_ref().is_some_and(|(b, _)| b == body) {
            return false;
        }
        self.cur = Some((body.to_string(), now));
        true
    }

    /// A drag with a button held, an orbit or a box, is not a pause, so an earlier hover must not count after it.
    pub fn clear(&mut self) {
        self.cur = None;
    }

    pub fn is_on(&self, body: &str) -> bool {
        self.cur.as_ref().is_some_and(|(b, _)| b == body)
    }

    pub fn dwelt(&self, body: &str, now: Instant, wait: Duration) -> bool {
        self.cur.as_ref().is_some_and(|(b, since)| b == body && now.saturating_duration_since(*since) >= wait)
    }
}

impl Viewport {
    pub(super) fn note_dwell(&mut self, body: Option<usize>, cx: &mut Context<Self>) {
        let id = body.and_then(|b| self.scene.bodies.get(b)).map(|b| b.source.id.clone());
        if self.dwell.hover(id.as_deref(), Instant::now()) {
            self.dwell_timer = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(hover_dwell() + SLACK).await;
                let _ = this.update(cx, |v, cx| {
                    if id.as_deref().is_some_and(|id| v.dwell.is_on(id)) {
                        cx.notify();
                    }
                });
            }));
        } else if id.is_none() {
            self.dwell_timer = None;
        }
    }

    pub(super) fn stop_dwell(&mut self) {
        self.dwell.clear();
        self.dwell_timer = None;
    }

    pub(super) fn dwelt_on(&self, body: &str) -> bool {
        self.dwell.dwelt(body, Instant::now(), hover_dwell())
    }

    /// Whether the cursor has rested on the body of the face a click would hit.
    pub(super) fn dwelt_under(&self, face: Option<&Pick>) -> bool {
        face.and_then(Pick::body).is_some_and(|b| self.dwelt_on(b))
    }
}
