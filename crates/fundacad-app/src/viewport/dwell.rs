//! FundaCAD 1's DwellIntent (viewport/clickIntent.ts): under the default filter a body lights and is taken whole on
//! arrival, and once the cursor has rested on it for the hover delay the face or edge under it is what a click takes.

#[cfg(test)]
#[path = "dwell_tests.rs"]
mod tests;

use std::time::{Duration, Instant};

use gpui::*;

use super::Viewport;
use crate::selection::Pick;

/// FundaCAD 1's default hover delay, 800 ms.
pub const HOVER_DWELL: Duration = Duration::from_millis(800);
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
                cx.background_executor().timer(HOVER_DWELL + SLACK).await;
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
        self.dwell.dwelt(body, Instant::now(), HOVER_DWELL)
    }

    /// Whether the cursor has rested on the body of the face a click would hit.
    pub(super) fn dwelt_under(&self, face: Option<&Pick>) -> bool {
        face.and_then(Pick::body).is_some_and(|b| self.dwelt_on(b))
    }
}
