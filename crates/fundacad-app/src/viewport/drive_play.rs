//! Playing a mechanism: its drive runs through the range of motion the card shows, one pose per build.

#[cfg(test)]
#[path = "drive_play_tests.rs"]
mod tests;

use std::time::{Duration, Instant};

use gpui::{Context, Task};

use super::contact_stop::{End, Range};
use super::Viewport;
use crate::i18n::{self, tr};

const FRAME: Duration = Duration::from_millis(16);
/// What one pose may move on at most, in seconds, so a slow build gives small steps and not jumps.
const LONGEST: f64 = 0.1;
/// Degrees per second, and the seconds a slide takes for the length of the whole model.
const TURN: f64 = 60.0;
const SLIDE: f64 = 4.0;

#[derive(Default)]
pub(super) struct Play {
    down: bool,
    wrote: f64,
    task: Option<Task<()>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Next {
    Go(f64),
    /// Up to where the search has come.
    Wait,
    /// At the end `ends[i]`.
    Stop(f64, usize),
}

/// How far the drive may go on side `i`, and whether that is the end and not just as far as the search has come.
fn reach(r: &Range, i: usize) -> (f64, bool) {
    let (at, end) = &r.ends[i];
    match r.limits[i] {
        Some(l) if if i == 0 { l >= *at } else { l <= *at } => (l, true),
        _ => (*at, *end != End::Open),
    }
}

fn next(r: &Range, value: f64, by: f64, down: bool) -> Next {
    let i = usize::from(!down);
    let (at, known) = reach(r, i);
    let to = if down { (value - by).max(at) } else { (value + by).min(at) };
    let round = r.field == "angle" && r.ends[i].1 == End::Free && r.limits == [None, None];
    match to != at {
        true => Next::Go(super::axis_handles::rounded(to)),
        false if round => Next::Go(if down { at + 360.0 } else { at - 360.0 }),
        false if known => Next::Stop(at, i),
        false if value == at => Next::Wait,
        false => Next::Go(at),
    }
}

impl Viewport {
    pub fn drive_playing(&self) -> bool {
        self.joint.play.task.is_some() && self.drive_frame().is_some()
    }

    /// Plays the drive on from where it stands, back again from the end it is at, or holds it.
    pub fn toggle_drive_play(&mut self, cx: &mut Context<Self>) {
        if self.joint.play.task.take().is_some() {
            return cx.notify();
        }
        let Some(((_, value), r)) = self.drive_value().zip(self.motion_range()) else { return };
        let at_end = |i: usize| {
            let (at, known) = reach(&r, i);
            known && if i == 0 { value <= at } else { value >= at }
        };
        let down = if self.joint.play.down { !at_end(0) } else { at_end(1) };
        self.stops_look(cx);
        let task = cx.spawn(async move |this, cx| {
            let mut last = Instant::now();
            loop {
                cx.background_executor().timer(FRAME).await;
                match this.update(cx, |v, cx| v.play_step(&mut last, cx)) {
                    Ok(true) => {}
                    Ok(false) => break,
                    Err(_) => return,
                }
            }
            let _ = this.update(cx, |v, cx| {
                v.joint.play.task = None;
                cx.notify();
            });
        });
        self.joint.play = Play { down, wrote: value, task: Some(task) };
        cx.notify();
    }

    /// One pose further once the last one is built, false when the play is over.
    fn play_step(&mut self, last: &mut Instant, cx: &mut Context<Self>) -> bool {
        let Some(((field, value), r)) = self.drive_value().zip(self.motion_range()) else { return false };
        // A drag or a typed value takes over.
        if self.joint_held() || value != self.joint.play.wrote || r.failed {
            return false;
        }
        if self.engine_behind() {
            return true;
        }
        let secs = last.elapsed().as_secs_f64().min(LONGEST);
        *last = Instant::now();
        let speed = match field {
            "angle" => TURN,
            _ => self.scene.aabb().map_or(1.0, |(lo, hi)| f64::from(lo.distance(hi))) / SLIDE,
        };
        let (to, end) = match next(&r, value, speed * secs, self.joint.play.down) {
            Next::Wait => return true,
            Next::Go(to) => (to, None),
            Next::Stop(at, i) => (at, Some(&r.ends[i])),
        };
        if to != value {
            self.joint_write(field, to, cx);
            match self.drive_value() {
                Some((_, now)) if now != value => self.joint.play.wrote = now,
                _ => return false,
            }
        }
        match end {
            Some((at, End::Contact(a, b))) if *at == to => {
                self.say(tr!("tool.joint.touch", a = a.as_str(), b = b.as_str()), cx);
            }
            Some((at, End::Locked)) if *at == to => self.say(i18n::t("tool.mechanism.range.locks"), cx),
            _ => {}
        }
        end.is_none()
    }
}
