//! The view's motion, after FundaCAD 1's navigator: whole pose flights eased by smootherstep for the named views, fit
//! and sketch entry. Orbit and pan follow the hand and glide on after a flick, a wheel zoom eases briefly. With the
//! Classic camera smoothing every gesture eases onto its goal by FundaCAD 1's critically damped spring.

use std::f32::consts::PI;
use std::time::{Duration, Instant};

use glam::Vec3;

use super::camera::Camera;

mod reseat;
pub mod selection;
pub mod snap;
pub mod zoom;
#[cfg(test)]
#[path = "motion_zoom_tests.rs"]
mod zoom_tests;

/// A wheel pixel of zoom in log scale units, FundaCAD 1's ln(1.0016): a 100 pixel notch is 1.17x.
const WHEEL_LOG_PER_PX: f32 = 0.001_598_72;
/// Pixels in a wheel line. The WebView hands FundaCAD 1 a default three line notch as 100 pixels, whatever the
/// system's lines per notch setting scales both by.
pub const WHEEL_LINE_PX: f32 = 100.0 / 3.0;
/// FundaCAD 1 holds one wheel event to this many pixels, so a flung wheel does not leap.
const MAX_SWEEP_PX: f32 = 240.0;
const MIN_DISTANCE: f32 = 1e-3;

/// The log zoom of a wheel sweep of `px` pixels, positive is in.
pub fn zoom_log(px: f32) -> f32 {
    let log = px.clamp(-MAX_SWEEP_PX, MAX_SWEEP_PX) * WHEEL_LOG_PER_PX;
    if log.is_finite() {
        log
    } else {
        0.0
    }
}

/// The log zoom of a pinch scaling the view by 1 + `delta`. A browser hands FundaCAD 1 a pinch as a Ctrl wheel of
/// 100 pixels to e, gpui hands it over as its own event, so this is the same rate.
pub fn pinch_log(delta: f32) -> f32 {
    if delta.is_finite() {
        (1.0 + delta).max(1e-3).ln()
    } else {
        0.0
    }
}

/// Scales the view about `anchor` by e^-log, as FundaCAD 1's zoom channel: the anchor stays under the cursor, and as
/// it is the surface there each step covers a share of what is left to it, so the zoom slows on the way in.
#[cfg(test)]
pub fn zoom_about(cam: &mut Camera, anchor: Vec3, log: f32) {
    let f = (-zoom::allowed(cam, anchor, log)).exp();
    zoom::scale_about(cam, anchor, f);
}

/// The smooth time of eased gestures with the Classic smoothing, seconds, FundaCAD 1's default.
pub const SMOOTH_TIME: f32 = 0.125;
/// The smooth time of a wheel zoom while orbit and pan follow the hand, about 80 ms to nine tenths of a notch.
pub const ZOOM_TIME: f32 = 0.04;
/// How fast a glide after a flick dies away, the time constant of its exponential decay.
pub const GLIDE_S: f32 = 0.22;
/// A release slower than this, pixels a second, stops dead.
pub const GLIDE_MIN_SPEED: f32 = 250.0;
/// Screen pixels: a glide stops once what it has left to cover is under this, and an eased gesture settles once the
/// view is this near its goal.
pub const SETTLE_PX: f32 = 0.5;

static SMOOTH_BITS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(SMOOTH_TIME.to_bits());

/// The Navigation preference Smoothing, read by every eased gesture from the next frame on.
pub fn set_smooth_time(s: f32) {
    let s = if s.is_finite() { s.clamp(0.0, 0.5) } else { SMOOTH_TIME };
    SMOOTH_BITS.store(s.to_bits(), std::sync::atomic::Ordering::Relaxed);
}

pub fn smooth_time() -> f32 {
    f32::from_bits(SMOOTH_BITS.load(std::sync::atomic::Ordering::Relaxed))
}

/// A wheel zoom keeps a short ease when the rest follows the hand.
fn zoom_time(tau: f32) -> f32 {
    if tau < 1e-3 {
        ZOOM_TIME
    } else {
        tau
    }
}
/// Below this a move reads as a cut rather than a motion.
const MIN_FLIGHT_S: f32 = 0.18;
/// A half turn is the worst case, past this the animation becomes a wait.
const MAX_FLIGHT_S: f32 = 0.5;
/// About 1.4 degrees, smaller turns snap rather than fly.
const SNAP_TURN_RAD: f32 = 0.025;
const SETTLE_ANGLE: f32 = 1e-5;
/// Of the distance, for the target and the distance itself.
const SETTLE_SHARE: f32 = 1e-5;
/// A frame longer than this is a stall, easing over it would jump anyway.
const MAX_DT: f32 = 0.05;
/// FundaCAD 1 changes a hover or a selection at once, with no fade. A time of 0 does that.
const HOVER_IN_S: f32 = 0.0;
const HOVER_OUT_S: f32 = 0.0;
const SELECT_S: f32 = 0.0;

/// The share of a fade of `secs` that `dt` covers, all of it for no fade.
fn share(dt: f32, secs: f32) -> f32 {
    if secs > 0.0 {
        dt / secs
    } else {
        1.0
    }
}

/// FUNDA_SLOW_MOTION=<factor> slows every motion of the view down, to watch or capture one mid way.
fn slow() -> f32 {
    static SLOW: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *SLOW.get_or_init(|| {
        let factor = std::env::var("FUNDA_SLOW_MOTION").ok().and_then(|v| v.parse::<f32>().ok());
        factor.filter(|f| f.is_finite() && *f >= 1.0).unwrap_or(1.0)
    })
}

/// Smootherstep: zero velocity at both ends, and unlike a spring it ends at a chosen time.
pub fn ease(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * x * (x * (x * 6.0 - 15.0) + 10.0)
}

/// Into (-pi, pi].
pub fn wrap(a: f32) -> f32 {
    if !a.is_finite() {
        return 0.0;
    }
    let r = a.rem_euclid(2.0 * PI);
    if r > PI {
        r - 2.0 * PI
    } else {
        r
    }
}

/// Proportional to the turn so a small correction is not sluggish. `zoom` is the ratio of the sizes framed, 1 for none.
pub fn flight_seconds(turn: f32, zoom: f32) -> f32 {
    let t = if turn.is_finite() { turn.abs() } else { 0.0 };
    let r = if zoom.is_finite() && zoom > 0.0 { zoom } else { 1.0 };
    // log2 so 2x out and 2x in cost the same.
    let z = r.log2().abs().min(4.0);
    (MIN_FLIGHT_S + t / PI * 0.28 + z * 0.05).min(MAX_FLIGHT_S)
}

pub fn worth_flying(turn: f32, zoom: f32) -> bool {
    turn.is_finite() && zoom.is_finite() && zoom > 0.0 && (turn.abs() > SNAP_TURN_RAD || zoom.log2().abs() > 0.08)
}

/// The camera's right, up and back in the world.
fn basis(c: &Camera) -> [Vec3; 3] {
    let v = c.view();
    [0, 1, 2].map(|i| v.row(i).truncate())
}

fn look(c: &Camera) -> Vec3 {
    (c.target - c.eye()).normalize_or_zero()
}

/// How long a flight between two poses takes, 0 when the view is already there.
pub fn flight_duration(a: &Camera, b: &Camera) -> f32 {
    let turn = look(a).dot(look(b)).clamp(-1.0, 1.0).acos();
    let small = a.distance.min(b.distance).max(1e-9);
    let ratio = (a.distance / b.distance).max(b.distance / a.distance) * (1.0 + a.target.distance(b.target) / small);
    if worth_flying(turn, ratio) {
        flight_seconds(turn, ratio)
    } else {
        0.0
    }
}

/// FundaCAD 1's zoomSnap: the log `ch` may drop at once, 0 while anything else moves the view, as it goes by what is
/// in view now. No rays are spent until the zoom is near enough its goal for a look spread over frames to finish.
fn zoom_snap(
    ch: &mut zoom::Channel,
    cam: &Camera,
    tau: f32,
    dt: f32,
    look: Option<&snap::Look>,
    ray_pace: &mut f32,
    ray_pace_here: &mut bool,
) -> f32 {
    let Some(look) = look else {
        ch.sweep = None;
        return 0.0;
    };
    let ortho = cam.ortho_now();
    let most = snap::zoom_snap_log(cam, look.size, ch.anchor, None, ortho);
    let reach = snap::SWEEP_FROM * most;
    if !ch.near(reach, tau) {
        ch.sweep = None;
        return 0.0;
    }
    if ortho {
        return most;
    }
    if ch.sweep.as_ref().is_some_and(|s| (ch.goal() - s.goal).abs() > reach) {
        ch.sweep = None;
    }
    let mut sweep = ch.sweep.take().unwrap_or_else(|| snap::NearestSweep::new(ch.goal(), *ray_pace, *ray_pace_here));
    let done = sweep.advance(cam, look, || ch.frames_left(tau, dt));
    let pace = sweep.pace();
    if pace > 0.0 {
        *ray_pace = pace;
        *ray_pace_here = true;
    }
    if !done {
        ch.sweep = Some(sweep);
        return 0.0;
    }
    let aspect = look.size.x / look.size.y.max(1.0);
    let (floor, inside) = *sweep.boxes.get_or_insert_with(|| snap::parts_floor(cam, aspect, &super::clip::parts()));
    let nearest = snap::nearest_bound(sweep.nearest(), floor, inside, cam.depth(ch.anchor));
    ch.sweep = Some(sweep);
    snap::zoom_snap_log(cam, look.size, ch.anchor, nearest, false)
}

/// Critically damped and integrated exactly, so the path does not depend on frame slicing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Spring {
    v: f32,
}

impl Spring {
    /// `step`, but a smooth time of 0 follows the hand exactly, since the spring divides by it, and drops any speed
    /// left from a smoothing changed mid gesture so the goal still settles.
    fn follow(&mut self, x: f32, goal: f32, tau: f32, dt: f32) -> f32 {
        if tau < 1e-3 {
            self.v = 0.0;
            return goal;
        }
        self.step(x, goal, tau, dt)
    }

    fn step(&mut self, x: f32, goal: f32, tau: f32, dt: f32) -> f32 {
        let w = 2.0 / tau;
        let y = x - goal;
        let k = self.v + w * y;
        let e = (-w * dt).exp();
        self.v = (self.v - w * k * dt) * e;
        goal + (y + k * dt) * e
    }
}

#[derive(Clone, Debug)]
struct Flight {
    from: Camera,
    to: Camera,
    t: f32,
    dur: f32,
    hard: bool,
}

impl Flight {
    fn pose(&self, u: f32) -> Camera {
        let (a, b) = (&self.from, &self.to);
        if u >= 1.0 {
            return b.clone();
        }
        Camera {
            target: a.target.lerp(b.target, u),
            yaw: a.yaw + (b.yaw - a.yaw) * u,
            pitch: a.pitch + (b.pitch - a.pitch) * u,
            distance: (a.distance.ln() + (b.distance.ln() - a.distance.ln()) * u).exp(),
        }
    }
}

/// What a flick released goes on doing, in screen pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Glide {
    Orbit { pivot: Vec3, height: f32 },
    Pan { grab: Vec3, cursor: glam::Vec2, size: glam::Vec2 },
}

/// Moves the camera on screen toward the one input asked for.
#[derive(Debug, Default)]
pub struct Motion {
    goal: Option<Camera>,
    /// What the last step showed, so a camera written directly is taken as the new pose rather than eased away from.
    shown: Option<Camera>,
    flight: Option<Flight>,
    springs: [Spring; 6],
    zooms: Vec<zoom::Channel>,
    /// A flicked orbit or pan going on, with its speed in pixels a second.
    glide: Option<(Glide, glam::Vec2)>,
    /// A smooth time of its own over the preference's, seconds.
    pub smooth: Option<f32>,
    /// While an orbit eases, the pivot and how far the target still is off the arc about it.
    pivot: Option<(glam::Vec3, glam::Vec3)>,
    /// The pose a held orbit's next frame turns from, set when a view step turned the view under it.
    resume: Option<Camera>,
    /// A drag pan's grabbed point, the cursor pixel it is pulled to and the view's size.
    pan: Option<(Vec3, glam::Vec2, glam::Vec2)>,
    /// The pan is a two-finger scroll's, which its next scroll pulls on.
    scrolling: bool,
    /// A wheel, orbit or pan moved the view since it last came to rest, FundaCAD 1's unsettled.
    rest_due: bool,
    /// Rays a frame the last zoom landing's look managed, and whether that was on the model shown now.
    ray_pace: f32,
    ray_pace_here: bool,
    /// The most zooms running at once since the last time none ran, which share a landing's skip.
    zooms_together: usize,
    last: Option<Instant>,
    /// Frames drawn in the current motion and their intervals, for the frame time log.
    frames: Vec<f32>,
    /// How long the view took to paint each of those frames.
    costs: Vec<f32>,
}

impl Motion {
    /// An orbit is still turning, held or easing.
    pub fn orbiting(&self) -> bool {
        self.pivot.is_some() || matches!(self.glide, Some((Glide::Orbit { .. }, _)))
    }

    pub fn moving(&self) -> bool {
        self.flight.is_some() || self.goal.is_some() || !self.zooms.is_empty() || self.glide.is_some()
    }

    #[cfg(test)]
    pub fn gliding(&self) -> bool {
        self.glide.is_some()
    }

    /// A released flick of `speed` pixels a second glides on from `cam`, decaying, true when it does. A slow release
    /// or reduced motion stops dead.
    pub fn glide(&mut self, cam: &Camera, kind: Glide, speed: glam::Vec2, reduce: bool) -> bool {
        self.adopt(cam);
        if reduce || !speed.is_finite() || speed.length() < GLIDE_MIN_SPEED || self.flight.is_some() {
            return false;
        }
        self.glide = Some((kind, speed));
        self.shown = Some(cam.clone());
        true
    }

    fn step_glide(&mut self, cam: &Camera, dt: f32) {
        let Some((mut kind, v)) = self.glide.take() else { return };
        let k = (-dt / GLIDE_S).exp();
        let d = v * GLIDE_S * (1.0 - k);
        match &mut kind {
            Glide::Orbit { pivot, height } => self.orbit_about(cam, *pivot, d, *height),
            Glide::Pan { grab, cursor, size } => {
                *cursor += d;
                self.pan_to(cam, *grab, *cursor, *size);
            }
        }
        let v = v * k;
        if v.length() * GLIDE_S >= SETTLE_PX {
            self.glide = Some((kind, v));
        }
    }

    /// Where the view is heading, a flight's landing or a gesture's goal, None at rest.
    pub fn heading(&self) -> Option<&Camera> {
        self.flight.as_ref().map(|f| &f.to).or(self.goal.as_ref())
    }

    fn adopt(&mut self, cam: &Camera) {
        if self.shown.as_ref() != Some(cam) {
            self.goal = None;
            self.flight = None;
            self.springs = Default::default();
            self.pivot = None;
            self.zooms.clear();
            self.resume = None;
            self.pan = None;
            self.glide = None;
        }
    }

    /// A wheel or pinch zoom of `log` about `anchor`, added to the last zoom while `same` takes its anchor as this one.
    pub fn zoom(&mut self, cam: &Camera, anchor: Vec3, log: f32, same: impl Fn(Vec3) -> bool) {
        self.adopt(cam);
        self.flight = None;
        self.shown = Some(cam.clone());
        match self.zooms.last_mut().filter(|c| same(c.anchor)) {
            Some(c) => c.add(log),
            None => {
                let mut c = zoom::Channel::new(anchor);
                c.add(log);
                self.zooms.push(c);
            }
        }
    }

    fn step_zooms(&mut self, cam: &mut Camera, tau: f32, dt: f32, reduce: bool, look: Option<&snap::Look>) {
        let px_log = look.map_or(0.0, |l| SETTLE_PX / l.size.length().max(1.0));
        self.zooms_together = self.zooms_together.max(self.zooms.len());
        let busy = self.goal.is_some() || self.pivot.is_some() || self.pan.is_some();
        for ch in &mut self.zooms {
            let want = if reduce {
                ch.rest()
            } else {
                let look = look.filter(|_| !busy && tau >= 1e-3);
                let snap = zoom_snap(ch, cam, tau, dt, look, &mut self.ray_pace, &mut self.ray_pace_here);
                ch.step(tau, dt, (snap / self.zooms_together as f32).max(px_log))
            };
            if want == 0.0 {
                continue;
            }
            let got = zoom::allowed(cam, ch.anchor, want);
            if got != 0.0 {
                let f = (-got).exp();
                zoom::scale_about(cam, ch.anchor, f);
                if let Some(goal) = &mut self.goal {
                    zoom::scale_about(goal, ch.anchor, f);
                }
                if let Some((pivot, off)) = &mut self.pivot {
                    *pivot = ch.anchor + (*pivot - ch.anchor) * f;
                    *off *= f;
                }
                if let Some(r) = &mut self.resume {
                    zoom::scale_about(r, ch.anchor, f);
                }
            }
            if got != want {
                ch.stop_at(got, want);
            }
        }
        self.zooms.retain(|c| !c.settled());
        if self.zooms.is_empty() {
            self.zooms_together = 0;
        }
    }

    /// The model changed, so an earlier look's pace may no longer hold.
    pub fn new_content(&mut self) {
        self.ray_pace_here = false;
        self.forget_nearest();
    }

    /// The view's size changed, which every look went by.
    pub fn forget_nearest(&mut self) {
        for ch in &mut self.zooms {
            ch.sweep = None;
        }
    }

    /// The pose input changes, eased onto by the following frames. A flight in the air stops where it is.
    pub fn goal(&mut self, cam: &Camera) -> &mut Camera {
        self.adopt(cam);
        self.flight = None;
        self.glide = None;
        self.pivot = None;
        self.resume = None;
        self.pan = None;
        self.shown = Some(cam.clone());
        self.goal.get_or_insert_with(|| cam.clone())
    }

    /// An orbit about `pivot`, eased in angle with the target on the arc about the pivot, so the pivot holds its
    /// pixel on every frame and not only at the end.
    pub fn orbit_about(&mut self, cam: &Camera, pivot: glam::Vec3, delta: glam::Vec2, height: f32) {
        self.adopt(cam);
        let resume = self.resume.take();
        if let Some(r) = &resume {
            self.goal.get_or_insert_with(|| r.clone());
        }
        let base = resume.clone().unwrap_or_else(|| cam.clone());
        let goal = self.goal(cam);
        goal.orbit_about(pivot, delta, height);
        let off = base.target - goal.target_turned(pivot, base.yaw, base.pitch);
        self.pivot = Some((pivot, off));
        self.resume = resume;
    }

    /// A drag pan pulling `grab` onto the `cursor` pixel of a view `size` big, eased.
    pub fn pan_to(&mut self, cam: &Camera, grab: Vec3, cursor: glam::Vec2, size: glam::Vec2) {
        self.goal(cam).pan_to(grab, cursor, size);
        self.pan = Some((grab, cursor, size));
        self.scrolling = false;
    }

    /// Whether a two-finger scroll pan is still pulling on its grabbed point, so the next scroll needs none.
    pub fn scroll_held(&self, cam: &Camera) -> bool {
        self.scrolling && self.pan.is_some() && self.shown.as_ref() == Some(cam)
    }

    /// A two-finger scroll pan of `delta` pixels, FundaCAD 1's scrollPan: a swipe's first scroll grabs `fresh`, the
    /// point under `at`, and each one after pulls that point on by its delta, so it stays under the fingers whatever
    /// its depth, as a drag pan's does.
    pub fn scroll_pan(
        &mut self,
        cam: &Camera,
        at: glam::Vec2,
        delta: glam::Vec2,
        size: glam::Vec2,
        fresh: Option<Vec3>,
    ) {
        self.adopt(cam);
        let held = self.pan.filter(|_| self.scrolling).map(|(g, c, _)| (g, c));
        let Some((grab, cursor)) = held.or(fresh.map(|g| (g, at))) else { return };
        self.pan_to(cam, grab, cursor + delta, size);
        self.scrolling = true;
    }

    /// The orbit drag was let go: a step's turn under it stays unless the orbit eases or coasts on, as FundaCAD 1
    /// drops a settled orbit channel once nothing holds it.
    pub fn let_go(&mut self) {
        if self.pivot.is_none() {
            self.resume = None;
        }
    }

    /// A view step turned the camera from `from` to `to` at once, as FundaCAD 1's orbitBy after its takeInput: a
    /// flight stops, a wheel zoom eases on and an orbit easing after its release stops where it is. An orbit drag
    /// still held, `held` its pivot, is left alone, so its next frame turns the view back to the drag's angles about
    /// that pivot as FundaCAD 1's absolute orbit channel does. A drag pan goes on pulling its grabbed point onto the
    /// cursor pixel from the turned view, its speed kept in pixels.
    pub fn turned(&mut self, from: &Camera, to: &Camera, held: Option<Vec3>) {
        self.adopt(from);
        self.flight = None;
        self.glide = None;
        if let Some(pivot) = held {
            let was = self.resume.take().unwrap_or_else(|| from.clone());
            let base = Camera { target: to.target_turned(pivot, was.yaw, was.pitch), distance: to.distance, ..was };
            if let (Some(goal), Some(_)) = (&mut self.goal, self.pivot) {
                let moved = Camera { target: base.target - was.target, ..base.clone() };
                goal.target += moved.target_turned(Vec3::ZERO, goal.yaw, goal.pitch);
            }
            self.resume = Some(base);
        } else if self.pivot.take().is_some() {
            self.goal = None;
            self.springs = Default::default();
        }
        if self.pivot.is_none() {
            if let Some(goal) = self.goal.take() {
                let (a, b) = (basis(from), basis(to));
                let s = self.springs;
                let v = Vec3::new(s[3].v, s[4].v, s[5].v);
                let mut next = to.clone();
                next.distance = to.distance * goal.distance / from.distance.max(MIN_DISTANCE);
                let v = match self.pan {
                    Some((grab, cursor, size)) => {
                        next.pan_to(grab, cursor, size);
                        let k = to.pan_depth(grab) / from.pan_depth(grab);
                        let k = if k.is_finite() && k > 0.0 { k } else { 0.0 };
                        (b[0] * v.dot(a[0]) + b[1] * v.dot(a[1])) * k
                    }
                    // A touchpad pan holds no grabbed point, what it had left to travel carries across the screen.
                    None => {
                        let carry = |v: Vec3| b[0] * v.dot(a[0]) + b[1] * v.dot(a[1]) + b[2] * v.dot(a[2]);
                        next.target = to.target + carry(goal.target - from.target);
                        carry(v)
                    }
                };
                let mut springs = [Spring::default(); 6];
                springs[2] = s[2];
                (springs[3].v, springs[4].v, springs[5].v) = (v.x, v.y, v.z);
                self.goal = Some(next);
                self.springs = springs;
            }
        }
        self.shown = Some(to.clone());
    }

    /// Stops an orbit still easing or coasting where the view is now, as FundaCAD 1's beginOrbit drops the last
    /// orbit channel.
    pub fn halt_orbit(&mut self, cam: &Camera) {
        self.adopt(cam);
        self.resume = None;
        self.glide = None;
        if self.pivot.take().is_some() {
            self.goal = None;
            self.springs = Default::default();
            self.shown = Some(cam.clone());
        }
    }

    /// Flies from `cam` to `to`, or lands at once when the view is already about there or motion is reduced.
    pub fn fly(&mut self, cam: &mut Camera, to: Camera, reduce: bool) {
        self.launch(cam, to, reduce, false);
    }

    /// A flight that gives way to no input before it lands.
    pub fn fly_hard(&mut self, cam: &mut Camera, to: Camera, reduce: bool) {
        self.launch(cam, to, reduce, true);
    }

    /// Lets a hard flight in the air give way to input.
    pub fn unlock(&mut self) {
        if let Some(f) = self.flight.as_mut() {
            f.hard = false;
        }
    }

    /// A hard flight is in the air.
    pub fn locked(&self) -> bool {
        self.flight.as_ref().is_some_and(|f| f.hard)
    }

    fn launch(&mut self, cam: &mut Camera, mut to: Camera, reduce: bool, hard: bool) {
        self.adopt(cam);
        to.yaw = cam.yaw + wrap(to.yaw - cam.yaw);
        to.distance = super::clip::clamp_distance(to.distance);
        let dur = if reduce { 0.0 } else { flight_duration(cam, &to) };
        self.goal = None;
        self.springs = Default::default();
        self.pivot = None;
        self.zooms.clear();
        self.resume = None;
        self.pan = None;
        self.glide = None;
        if dur > 0.0 {
            self.flight = Some(Flight { from: cam.clone(), to, t: 0.0, dur, hard });
        } else {
            self.flight = None;
            *cam = to;
        }
        self.shown = Some(cam.clone());
    }

    /// Advances one frame, true while there is more to show. Reduced motion takes a gesture's goal at once.
    pub fn step(&mut self, cam: &mut Camera, now: Instant, reduce: bool) -> bool {
        self.step_looking(cam, now, reduce, None)
    }

    /// `step`, with a look over the view that lands a zoom early once the rest of it would move nothing on screen.
    pub fn step_looking(&mut self, cam: &mut Camera, now: Instant, reduce: bool, look: Option<&snap::Look>) -> bool {
        self.adopt(cam);
        if reduce {
            self.glide = None;
        }
        if self.glide.is_some() {
            let dt = self.last.map_or(1.0 / 60.0, |l| now.saturating_duration_since(l).as_secs_f32());
            self.step_glide(cam, dt.clamp(1e-4, MAX_DT) / slow());
        }
        if self.goal.is_some() && self.pivot.is_some() {
            if let Some(r) = self.resume.take() {
                *cam = r;
            }
        }
        if reduce && self.flight.is_none() {
            if let Some(goal) = self.goal.take() {
                *cam = goal;
                self.rest_due = true;
                self.springs = Default::default();
                self.pivot = None;
                self.pan = None;
                self.shown = Some(cam.clone());
            }
        }
        if !self.moving() {
            self.finish();
            return false;
        }
        let dt = self.last.map_or(1.0 / 60.0, |l| now.saturating_duration_since(l).as_secs_f32());
        if self.last.is_some() && self.frames.len() < 100_000 {
            self.frames.push(dt);
        }
        self.last = Some(now);
        let dt = dt.clamp(1e-4, MAX_DT) / slow();
        let tau = self.smooth.unwrap_or_else(smooth_time);
        self.rest_due |= self.flight.is_none();
        if let Some(f) = &mut self.flight {
            f.t += dt;
            let done = f.t >= f.dur;
            *cam = f.pose(if done { 1.0 } else { ease(f.t / f.dur) });
            cam.distance = super::clip::clamp_distance(cam.distance);
            if done {
                self.flight = None;
            }
        } else if let Some(goal) = &self.goal {
            let s = &mut self.springs;
            let d = goal.distance.max(1e-6);
            let mut settled = true;
            // In view pixels a turn, a zoom or a shift of the target moves the picture by at most about this much.
            let (turn_eps, share_eps, shift_eps, slack) = match look.map(|l| l.size) {
                Some(size) => {
                    let diag = size.length().max(1.0);
                    let px = SETTLE_PX / diag;
                    (px, px, SETTLE_PX * goal.per_pixel(size.y), 2.0 / tau.max(1e-3))
                }
                None => (SETTLE_ANGLE, SETTLE_SHARE, d * SETTLE_SHARE, 100.0),
            };
            let mut settle = |spring: &mut Spring, x: &mut f32, to: f32, eps: f32| {
                // Far from the origin f32 rounds the last step back to a few ulps short of the goal for good.
                let eps = eps.max(to.abs() * 8.0 * f32::EPSILON);
                *x = spring.follow(*x, to, tau, dt);
                if (*x - to).abs() < eps && spring.v.abs() < eps * slack {
                    *x = to;
                    spring.v = 0.0;
                } else {
                    settled = false;
                }
            };
            settle(&mut s[0], &mut cam.yaw, goal.yaw, turn_eps);
            settle(&mut s[1], &mut cam.pitch, goal.pitch, turn_eps);
            settle(&mut s[2], &mut cam.distance, goal.distance, d * share_eps);
            // A fast zoom stopped hard at the clamp can carry the spring past it.
            cam.distance = cam.distance.max(1e-3);
            match &mut self.pivot {
                Some((pivot, off)) => {
                    settle(&mut s[3], &mut off.x, 0.0, shift_eps);
                    settle(&mut s[4], &mut off.y, 0.0, shift_eps);
                    settle(&mut s[5], &mut off.z, 0.0, shift_eps);
                    cam.target = goal.target_turned(*pivot, cam.yaw, cam.pitch) + *off;
                }
                None => {
                    settle(&mut s[3], &mut cam.target.x, goal.target.x, shift_eps);
                    settle(&mut s[4], &mut cam.target.y, goal.target.y, shift_eps);
                    settle(&mut s[5], &mut cam.target.z, goal.target.z, shift_eps);
                }
            }
            if settled {
                *cam = goal.clone();
                self.goal = None;
                self.pivot = None;
                self.pan = None;
            }
        }
        if self.flight.is_none() && !self.zooms.is_empty() {
            self.step_zooms(cam, zoom_time(tau), dt, reduce, look);
        }
        self.shown = Some(cam.clone());
        true
    }

    /// Notes how long the view took to paint a frame of this motion.
    pub fn painted(&mut self, took: Duration) {
        if self.moving() && self.costs.len() < 100_000 {
            self.costs.push(took.as_secs_f32());
        }
    }

    fn finish(&mut self) {
        self.last = None;
        if self.frames.len() >= 10 {
            let mut f = std::mem::take(&mut self.frames);
            f.sort_by(f32::total_cmp);
            let mean = f.iter().sum::<f32>() / f.len() as f32;
            let p95 = f[(f.len() * 95 / 100).min(f.len() - 1)];
            let cost = self.costs.iter().sum::<f32>() / self.costs.len().max(1) as f32;
            let worst = self.costs.iter().copied().fold(0.0, f32::max);
            log::info!(
                "view motion: {} frames {:.2} ms apart on average, p95 {:.2} ms, worst {:.2} ms; the view painted in {:.2} ms on average, worst {:.2} ms",
                f.len() + 1,
                mean * 1e3,
                p95 * 1e3,
                f[f.len() - 1] * 1e3,
                cost * 1e3,
                worst * 1e3
            );
        }
        self.frames.clear();
        self.costs.clear();
    }
}

/// A highlight easing in on what it marks and out of what it marked.
#[derive(Clone, Debug, Default)]
pub struct Fade<K: PartialEq + Clone> {
    pub on: Option<(K, f32)>,
    pub off: Option<(K, f32)>,
    last: Option<Instant>,
}

impl<K: PartialEq + Clone> Fade<K> {
    pub fn set(&mut self, want: Option<K>, reduce: bool) {
        if self.on.as_ref().map(|(k, _)| k) == want.as_ref() {
            return;
        }
        let old = self.on.take();
        self.on = want.map(|k| match &self.off {
            Some((o, a)) if *o == k => (k, *a),
            _ => (k, if reduce || HOVER_IN_S <= 0.0 { 1.0 } else { 0.0 }),
        });
        self.off = old.filter(|_| !reduce && HOVER_OUT_S > 0.0);
    }

    /// Advances one frame, true while there is more to show.
    pub fn step(&mut self, now: Instant) -> bool {
        let dt = self.last.map_or(Duration::from_millis(16), |l| now.saturating_duration_since(l));
        let dt = dt.as_secs_f32().min(MAX_DT) / slow();
        if let Some((_, a)) = &mut self.on {
            *a = (*a + share(dt, HOVER_IN_S)).min(1.0);
        }
        if let Some((_, a)) = &mut self.off {
            *a -= share(dt, HOVER_OUT_S);
        }
        if self.off.as_ref().is_some_and(|(_, a)| *a <= 0.0) {
            self.off = None;
        }
        let busy = self.off.is_some() || self.on.as_ref().is_some_and(|(_, a)| *a < 1.0);
        self.last = busy.then_some(now);
        busy
    }
}

/// From 0 to 1 each time `key` changes, for what switches over as a whole.
#[derive(Clone, Debug)]
pub struct Ramp {
    key: u64,
    pub t: f32,
    last: Option<Instant>,
}

impl Default for Ramp {
    fn default() -> Self {
        Self { key: 0, t: 1.0, last: None }
    }
}

impl Ramp {
    /// Advances one frame, true while there is more to show.
    pub fn step(&mut self, key: u64, reduce: bool, now: Instant) -> bool {
        if key != self.key {
            self.key = key;
            self.t = if reduce || SELECT_S <= 0.0 { 1.0 } else { 0.0 };
            self.last = None;
        }
        if self.t >= 1.0 {
            return false;
        }
        let dt = self.last.map_or(1.0 / 60.0, |l| now.saturating_duration_since(l).as_secs_f32()).min(MAX_DT) / slow();
        self.last = Some(now);
        self.t = (self.t + share(dt, SELECT_S)).min(1.0);
        true
    }
}

#[cfg(test)]
#[path = "motion_tests.rs"]
mod tests;
