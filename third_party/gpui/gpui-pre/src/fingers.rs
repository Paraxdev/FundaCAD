// Modified by FundaCAD: new, shared by gpui-pre-android and gpui-pre-windows.
//! Fingers as pointer input. A tap is a click, a still finger the right button, one moving finger a left drag or a
//! scroll, two fingers the pan and pinch of a touchpad, three a scroll with Shift held.

#[cfg(test)]
#[path = "fingers_tests.rs"]
mod tests;

use std::time::Duration;

use crate::{
    point, px, LongPressEvent, Modifiers, MouseButton, MouseDownEvent, MouseExitEvent, MouseMoveEvent, MouseUpEvent,
    PinchEvent, Pixels, PlatformInput, Point, ScrollDelta, ScrollEvent, ScrollSource, TouchDragEvent, TouchEvent,
    TouchId, TouchPhase,
};

/// How far a contact may wander, in logical pixels, before it is a drag.
pub const SLOP: f32 = 8.;
const LONG_PRESS: Duration = Duration::from_millis(450);
const PINCH_SLOP: f32 = 12.;
const MULTI_TAP: Duration = Duration::from_millis(400);
const MULTI_TAP_SLOP: f32 = 24.;
/// How long after a scroll the list may still glide, so the next finger may be there to stop it.
const GLIDE: Duration = Duration::from_secs(4);

/// What GPUI made of an event.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Answer {
    /// It was taken, with `prevent_default`.
    pub claimed: bool,
}

/// Counts presses that follow each other closely in time and place.
#[derive(Default)]
pub struct Clicks {
    last: Option<(Point<Pixels>, Duration, usize)>,
}

impl Clicks {
    /// How many presses in a row the one at `at` makes.
    pub fn next(&mut self, at: Point<Pixels>, now: Duration) -> usize {
        let count = match self.last {
            Some((p, t, n)) if now.saturating_sub(t) <= MULTI_TAP && length(at - p) <= MULTI_TAP_SLOP => n + 1,
            _ => 1,
        };
        self.last = Some((at, now, count));
        count
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Idle,
    /// One finger down that has not moved. `glide` when it stopped a gliding list.
    Waiting {
        id: u64,
        start: Point<Pixels>,
        since: Duration,
        glide: bool,
    },
    /// The left button is held where the finger is.
    Drag {
        id: u64,
        start: Point<Pixels>,
        claimed: bool,
    },
    /// GPUI follows the raw finger and scrolls with it.
    Scroll {
        id: u64,
    },
    /// Something took the long press and follows the finger, such as a text selection.
    Held {
        id: u64,
        start: Point<Pixels>,
    },
    Two {
        a: u64,
        b: u64,
        center: Point<Pixels>,
        spread: f32,
        panning: bool,
        pinching: bool,
    },
    Three {
        /// Where the fingers came down, which the whole turn goes about.
        about: Point<Pixels>,
        center: Point<Pixels>,
        turning: bool,
    },
    /// Nothing more until every finger is up.
    Done,
}

/// The fingers on one window, and the events GPUI gets for them.
pub struct Fingers {
    state: State,
    down: Vec<(u64, Point<Pixels>)>,
    clicks: Clicks,
    scrolled: Option<Duration>,
}

impl Default for Fingers {
    fn default() -> Self {
        Self { state: State::Idle, down: Vec::new(), clicks: Clicks::default(), scrolled: None }
    }
}

/// The length of `d` in logical pixels.
pub fn length(d: Point<Pixels>) -> f32 {
    d.x.as_f32().hypot(d.y.as_f32())
}

fn raw(id: u64, phase: TouchPhase, position: Point<Pixels>) -> PlatformInput {
    PlatformInput::Touch(TouchEvent { id: TouchId(id), phase, position, ..Default::default() })
}

fn hover(position: Point<Pixels>, pressed_button: Option<MouseButton>) -> PlatformInput {
    PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button, modifiers: Modifiers::default() })
}

fn press(button: MouseButton, position: Point<Pixels>, click_count: usize) -> PlatformInput {
    PlatformInput::MouseDown(MouseDownEvent {
        button,
        position,
        modifiers: Modifiers::default(),
        click_count,
        first_mouse: false,
    })
}

fn release(button: MouseButton, position: Point<Pixels>, click_count: usize) -> PlatformInput {
    PlatformInput::MouseUp(MouseUpEvent { button, position, modifiers: Modifiers::default(), click_count })
}

/// The pointer goes far off the window, or the next frame would light what the finger was on again.
pub fn exit(modifiers: Modifiers) -> PlatformInput {
    PlatformInput::MouseExited(MouseExitEvent { position: point(px(-1e4), px(-1e4)), pressed_button: None, modifiers })
}

fn gone() -> PlatformInput {
    exit(Modifiers::default())
}

fn drag(phase: TouchPhase, start_position: Point<Pixels>, position: Point<Pixels>) -> PlatformInput {
    PlatformInput::TouchDrag(TouchDragEvent { phase, start_position, position })
}

fn long_press(phase: TouchPhase, start_position: Point<Pixels>, position: Point<Pixels>) -> PlatformInput {
    PlatformInput::LongPress(LongPressEvent { phase, start_position, position })
}

fn scroll(phase: TouchPhase, position: Point<Pixels>, delta: Point<Pixels>) -> PlatformInput {
    PlatformInput::Scroll(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(delta),
        modifiers: Modifiers::default(),
        touch_phase: phase,
        source: ScrollSource::Touch,
    })
}

/// Shift tells it from the scroll of two fingers.
fn turn(phase: TouchPhase, position: Point<Pixels>, delta: Point<Pixels>) -> PlatformInput {
    match scroll(phase, position, delta) {
        PlatformInput::Scroll(e) => PlatformInput::Scroll(ScrollEvent { modifiers: Modifiers::shift(), ..e }),
        other => other,
    }
}

fn pinch(phase: TouchPhase, position: Point<Pixels>, delta: f32) -> PlatformInput {
    PlatformInput::Pinch(PinchEvent { position, delta, modifiers: Modifiers::default(), phase })
}

impl Fingers {
    /// A finger comes down.
    pub fn down(
        &mut self,
        id: u64,
        at: Point<Pixels>,
        now: Duration,
        send: &mut dyn FnMut(PlatformInput) -> Answer,
    ) {
        self.down.retain(|(i, _)| *i != id);
        self.down.push((id, at));
        match self.state {
            State::Idle => {
                let may_glide = self.scrolled.take().is_some_and(|t| now.saturating_sub(t) < GLIDE);
                let glide = may_glide && send(raw(id, TouchPhase::Started, at)).claimed;
                if may_glide && !glide {
                    send(raw(id, TouchPhase::Cancelled, at));
                }
                self.state = State::Waiting { id, start: at, since: now, glide };
            }
            // What a finger drags stays its own under a second one, unless it says the view has it.
            State::Drag { id, start, claimed } if !(claimed && self.gives_up(id, start, send)) => {}
            State::Waiting { .. } | State::Drag { .. } | State::Scroll { .. } => {
                self.finish(false, now, send);
                if let [(a, pa), (b, pb)] = self.down[..] {
                    self.state = State::Two {
                        a,
                        b,
                        center: middle(pa, pb),
                        spread: length(pb - pa),
                        panning: false,
                        pinching: false,
                    };
                }
            }
            State::Two { .. } if self.down.len() == 3 => {
                self.finish(false, now, send);
                let center = self.centroid();
                self.state = State::Three { about: center, center, turning: false };
            }
            State::Held { .. } | State::Two { .. } | State::Three { .. } => {
                self.finish(false, now, send);
                self.state = State::Done;
            }
            State::Done => {}
        }
    }

    /// Whether finger `id` is part of what runs.
    pub fn tracks(&self, id: u64) -> bool {
        self.down.iter().any(|(i, _)| *i == id)
    }

    /// Whether any finger is down.
    pub fn touching(&self) -> bool {
        !self.down.is_empty()
    }

    fn centroid(&self) -> Point<Pixels> {
        let sum = self.down.iter().fold(Point::default(), |s: Point<Pixels>, (_, p)| s + *p);
        sum / self.down.len().max(1) as f32
    }

    fn gives_up(&self, id: u64, start: Point<Pixels>, send: &mut dyn FnMut(PlatformInput) -> Answer) -> bool {
        let at = self.down.iter().find(|(i, _)| *i == id).map_or(start, |(_, p)| *p);
        send(drag(TouchPhase::Moved, start, at)).claimed
    }

    /// Every finger that moved in one report of the screen, so two fingers count as one step.
    pub fn moved(
        &mut self,
        moves: &[(u64, Point<Pixels>)],
        now: Duration,
        send: &mut dyn FnMut(PlatformInput) -> Answer,
    ) {
        for (id, at) in moves {
            if let Some(f) = self.down.iter_mut().find(|(i, _)| i == id) {
                f.1 = *at;
            }
        }
        let place = |id: u64| self.down.iter().find(|(i, _)| *i == id).map(|(_, p)| *p);
        match self.state {
            State::Waiting { id, start, glide, .. } => {
                let Some(at) = place(id).filter(|at| length(*at - start) > SLOP + 0.01) else { return };
                if glide {
                    send(raw(id, TouchPhase::Cancelled, start));
                }
                self.begin_move(id, start, at, now, send);
            }
            State::Drag { id, start, claimed } => {
                let Some(at) = place(id) else { return };
                if claimed {
                    send(drag(TouchPhase::Moved, start, at));
                }
                send(hover(at, Some(MouseButton::Left)));
            }
            State::Scroll { id } => {
                if let Some(at) = place(id) {
                    send(raw(id, TouchPhase::Moved, at));
                }
            }
            State::Held { id, start } => {
                if let Some(at) = place(id) {
                    send(long_press(TouchPhase::Moved, start, at));
                }
            }
            State::Two { a, b, center, spread, panning, pinching } => {
                let (Some(pa), Some(pb)) = (place(a), place(b)) else { return };
                self.two(a, b, (center, spread), (middle(pa, pb), length(pb - pa)), (panning, pinching), send);
            }
            State::Three { about, center, turning } => {
                let now = self.centroid();
                if turning || length(now - center) > SLOP {
                    if !turning {
                        send(turn(TouchPhase::Started, about, Point::default()));
                    }
                    if now != center {
                        send(turn(TouchPhase::Moved, about, now - center));
                    }
                    self.state = State::Three { about, center: now, turning: true };
                }
            }
            State::Idle | State::Done => {}
        }
    }

    /// A finger lifts.
    pub fn up(
        &mut self,
        id: u64,
        at: Point<Pixels>,
        now: Duration,
        send: &mut dyn FnMut(PlatformInput) -> Answer,
    ) {
        if !self.tracks(id) {
            return;
        }
        self.moved(&[(id, at)], now, send);
        match self.state {
            State::Waiting { id: own, start, since, glide } if own == id => {
                if glide {
                    send(raw(id, TouchPhase::Ended, at));
                    send(gone());
                } else if now.saturating_sub(since) >= LONG_PRESS {
                    self.long_press(id, start, send);
                    self.finish(true, now, send);
                } else {
                    let count = self.clicks.next(start, now);
                    // GPUI tells a tap from a mouse by the drag offered before it, a field asks for the keyboard then.
                    send(drag(TouchPhase::Started, start, start));
                    send(drag(TouchPhase::Cancelled, start, start));
                    send(hover(start, None));
                    send(press(MouseButton::Left, start, count));
                    send(release(MouseButton::Left, start, count));
                    send(gone());
                }
            }
            State::Drag { id: own, .. } if own != id => {
                self.down.retain(|(i, _)| *i != id);
                return;
            }
            State::Idle | State::Done => {}
            _ => self.finish(true, now, send),
        }
        self.down.retain(|(i, _)| *i != id);
        self.state = if self.down.is_empty() { State::Idle } else { State::Done };
    }

    /// The system took the fingers away, for a gesture of its own or because the window went.
    pub fn cancel(&mut self, now: Duration, send: &mut dyn FnMut(PlatformInput) -> Answer) {
        self.finish(false, now, send);
        self.down.clear();
        self.state = State::Idle;
    }

    /// How long until a still finger is a long press.
    pub fn due(&self, now: Duration) -> Option<Duration> {
        match self.state {
            State::Waiting { since, .. } => Some((since + LONG_PRESS).saturating_sub(now)),
            _ => None,
        }
    }

    /// Makes a finger that rested long enough a long press.
    pub fn tick(&mut self, now: Duration, send: &mut dyn FnMut(PlatformInput) -> Answer) {
        if let State::Waiting { id, start, since, glide } = self.state {
            if now.saturating_sub(since) >= LONG_PRESS {
                if glide {
                    send(raw(id, TouchPhase::Cancelled, start));
                }
                self.long_press(id, start, send);
            }
        }
    }

    fn long_press(&mut self, id: u64, start: Point<Pixels>, send: &mut dyn FnMut(PlatformInput) -> Answer) {
        if send(long_press(TouchPhase::Started, start, start)).claimed {
            self.state = State::Held { id, start };
            return;
        }
        send(hover(start, None));
        send(press(MouseButton::Right, start, 1));
        send(release(MouseButton::Right, start, 1));
        send(gone());
        self.state = State::Done;
    }

    /// The finger left its place: whatever is under its start takes it as a drag, or scrolls along with it.
    fn begin_move(
        &mut self,
        id: u64,
        start: Point<Pixels>,
        at: Point<Pixels>,
        now: Duration,
        send: &mut dyn FnMut(PlatformInput) -> Answer,
    ) {
        let claimed = send(drag(TouchPhase::Started, start, start)).claimed;
        if !claimed {
            let d = at - start;
            let step = if d.x.abs() > d.y.abs() {
                point(px(d.x.as_f32().signum()), px(0.))
            } else {
                point(px(0.), px(d.y.as_f32().signum()))
            };
            let answer = send(scroll(TouchPhase::Started, start, step));
            send(scroll(TouchPhase::Ended, start, point(px(0.), px(0.))));
            if answer.claimed {
                send(raw(id, TouchPhase::Started, start));
                send(raw(id, TouchPhase::Moved, at));
                self.state = State::Scroll { id };
                return;
            }
        }
        let count = self.clicks.next(start, now);
        send(hover(start, None));
        send(press(MouseButton::Left, start, count));
        send(hover(at, Some(MouseButton::Left)));
        self.state = State::Drag { id, start, claimed };
    }

    fn two(
        &mut self,
        a: u64,
        b: u64,
        (center, spread): (Point<Pixels>, f32),
        (center_now, spread_now): (Point<Pixels>, f32),
        (mut panning, mut pinching): (bool, bool),
        send: &mut dyn FnMut(PlatformInput) -> Answer,
    ) {
        let (mut from, mut from_spread) = (center, spread);
        if panning || length(center_now - center) > SLOP {
            if !panning {
                panning = true;
                send(scroll(TouchPhase::Started, center_now, point(px(0.), px(0.))));
            }
            if center_now != center {
                send(scroll(TouchPhase::Moved, center_now, center_now - center));
            }
            from = center_now;
        }
        if pinching || (spread_now - spread).abs() > PINCH_SLOP {
            if !pinching {
                pinching = true;
                send(pinch(TouchPhase::Started, center_now, 0.));
            }
            if spread_now > 1. && spread > 1. && spread_now != spread {
                send(pinch(TouchPhase::Moved, center_now, spread_now / spread - 1.));
            }
            from_spread = spread_now;
        }
        self.state = State::Two { a, b, center: from, spread: from_spread, panning, pinching };
    }

    /// Ends the gesture that runs. `lifted` when its finger went up, else it was cut short.
    fn finish(&mut self, lifted: bool, now: Duration, send: &mut dyn FnMut(PlatformInput) -> Answer) {
        let phase = if lifted { TouchPhase::Ended } else { TouchPhase::Cancelled };
        let place = |id: u64| self.down.iter().find(|(i, _)| *i == id).map(|(_, p)| *p).unwrap_or_default();
        let ran = !matches!(self.state, State::Idle | State::Waiting { .. } | State::Done);
        match self.state {
            State::Waiting { id, start, glide: true, .. } => {
                send(raw(id, TouchPhase::Cancelled, start));
            }
            State::Drag { id, start, claimed } => {
                let at = place(id);
                if !lifted {
                    send(raw(id, phase, at));
                }
                send(release(MouseButton::Left, at, 1));
                if claimed {
                    send(drag(phase, start, at));
                }
            }
            State::Scroll { id } => {
                send(raw(id, phase, place(id)));
                self.scrolled = Some(now);
            }
            State::Held { id, start } => {
                send(long_press(phase, start, place(id)));
            }
            State::Two { center, panning, pinching, .. } => {
                if panning {
                    send(scroll(TouchPhase::Ended, center, point(px(0.), px(0.))));
                }
                if pinching {
                    send(pinch(TouchPhase::Ended, center, 0.));
                }
            }
            State::Three { about, turning: true, .. } => {
                send(turn(TouchPhase::Ended, about, Point::default()));
            }
            _ => {}
        }
        if ran {
            send(gone());
        }
        self.state = State::Done;
    }
}

fn middle(a: Point<Pixels>, b: Point<Pixels>) -> Point<Pixels> {
    point((a.x + b.x) / 2., (a.y + b.y) / 2.)
}
