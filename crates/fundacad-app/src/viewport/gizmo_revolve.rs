//! The Revolve tool's handles on the model, FundaCAD 1's revolvePitchTool.ts: an arrow at the sweep's end along the
//! axis that drags the climb per turn, and an arc on round from there that drags the angle, counting turns.

#[cfg(test)]
#[path = "gizmo_revolve_tests.rs"]
mod tests;

use glam::{DVec2, DVec3, Vec2, Vec3};
use gpui::{rgb, Bounds, Context, CursorStyle, Hsla, Pixels, Point, Window};
use serde_json::{json, Value};

use super::drag::axis_travel;
use super::gizmo::feel;
use super::screw::{self, clamp_drag_angle, clamp_drag_pitch, pitch_from_rise, rise_of, screw_path, unwrap_turn};
use super::Viewport;
use crate::edgedrag as ed;
use crate::sketch::{regions, Editor};
use crate::tools::{self, Doc};

const ARC_PX: f64 = 72.0;
const ARC_GRAB_PX: f32 = 9.0;
const ARC_SEGMENTS: usize = 20;
const ANGLE_STEP: f64 = 15.0;
const FINE_ANGLE: f64 = 1.0;
/// Under this a ray runs too close along the arc's plane to read a turn, the move rings' rule.
const EDGE_ON: f64 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    Pitch,
    Angle,
}

#[derive(Default)]
pub(super) struct Handles {
    /// The run the state below belongs to.
    feature: String,
    grab: Option<Grab>,
    hot: Option<Part>,
}

struct Grab {
    min_pitch: f64,
    /// The value last written, pitch or angle.
    last: f64,
    drag: Drag,
}

enum Drag {
    /// Measured along the line through the sweep end, held still while the arrow is held.
    Pitch { rise: f64, proj: f64, end: Vec3, dir: Vec3, angle: f64 },
    /// Read on the plane square to the axis through `base`, from the turn at the press.
    Angle { base: DVec3, dir: DVec3, zero: DVec3, from: f64, turn: f64, angle: f64, pitch: f64 },
}

impl Grab {
    fn part(&self) -> Part {
        match self.drag {
            Drag::Pitch { .. } => Part::Pitch,
            Drag::Angle { .. } => Part::Angle,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Frame {
    pub origin: DVec3,
    /// The profile point the sweep starts from.
    pub at: DVec3,
    pub dir: DVec3,
    pub angle: f64,
    pub pitch: f64,
    pub end: DVec3,
    /// The arrow's way, along the axis the way the turn climbs, so it flips with a negative rise.
    pub arrow: DVec3,
}

impl Frame {
    fn base(&self) -> DVec3 {
        self.origin + self.dir * (self.end - self.origin).dot(self.dir)
    }

    /// The profile's way out from the axis, where a turn reading is 0.
    fn zero(&self) -> DVec3 {
        let rel = self.at - self.origin;
        rel - self.dir * rel.dot(self.dir)
    }
}

/// The handles for a revolve whose profile holds `profile`. None while the angle or pitch is bound to a parameter,
/// the angle is 0, or the profile point sits on the axis.
pub(super) fn frame_of(f: &Value, profile: DVec3) -> Option<Frame> {
    let angle = f.get("angle")?.as_f64().filter(|a| a.is_finite() && *a != 0.0)?;
    let pitch = match f.get("pitch") {
        None | Some(Value::Null) => 0.0,
        Some(p) => p.as_f64().filter(|p| p.is_finite())?,
    };
    let (origin, dir) = screw::revolve_axis(f)?;
    let end = *screw_path(profile, (origin, dir), angle, pitch, 2).last()?;
    let arrow = if rise_of(angle, pitch) < 0.0 { -dir } else { dir };
    Some(Frame { origin, at: profile, dir, angle, pitch, end, arrow })
}

fn rounded(v: f64) -> f64 {
    (v * 1e6).round() / 1e6
}

/// Pitch 0 removes the key, so a revolve dragged back flat reads as one never given a pitch.
pub(super) fn with_pitch(f: &Value, pitch: f64) -> Value {
    let mut f = f.clone();
    let Some(o) = f.as_object_mut() else { return f };
    let pitch = rounded(pitch);
    if pitch == 0.0 {
        o.remove("pitch");
    } else {
        o.insert("pitch".into(), json!(pitch));
    }
    f
}

pub(super) fn with_angle(f: &Value, deg: f64) -> Value {
    let mut f = f.clone();
    if let Some(o) = f.as_object_mut() {
        o.insert("angle".into(), json!(rounded(deg)));
    }
    f
}

fn segment_distance(a: Vec2, b: Vec2, p: Vec2) -> f32 {
    let ab = b - a;
    let t = if ab.length_squared() > 0.0 { ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
    p.distance(a + ab * t)
}

/// Whether `at` lies within ARC_GRAB_PX of the arc drawn through `arc`, in screen pixels.
pub(super) fn arc_hit(arc: &[Vec2], at: Vec2) -> bool {
    arc.windows(2).any(|w| segment_distance(w[0], w[1], at) <= ARC_GRAB_PX)
}

/// Degrees round `dir` from `zero` to where the ray from `eye` meets the plane through `base` square to `dir`. None
/// edge on, behind the eye, or on the axis.
pub(super) fn cursor_turn(base: DVec3, dir: DVec3, zero: DVec3, eye: DVec3, ray: DVec3) -> Option<f64> {
    let (dir, ray) = (dir.try_normalize()?, ray.try_normalize()?);
    let across = ray.dot(dir);
    if across.abs() < EDGE_ON {
        return None;
    }
    let t = (base - eye).dot(dir) / across;
    if t <= 0.0 {
        return None;
    }
    let v = eye + ray * t - base;
    let v = v - dir * v.dot(dir);
    if v.length() < 1e-9 {
        return None;
    }
    Some(dir.dot(zero.cross(v)).atan2(zero.dot(v)).to_degrees())
}

fn point(v: &Value) -> Option<DVec3> {
    let a = v.as_array()?;
    Some(DVec3::new(a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?))
}

fn held_regions(f: &Value) -> Vec<DVec3> {
    f.get("regions").and_then(Value::as_array).map(|a| a.iter().filter_map(point).collect()).unwrap_or_default()
}

/// A point of the swept profile: the first held region, else the first area of the whole sketch.
pub(super) fn profile_point(doc: &Doc, f: &Value) -> Option<DVec3> {
    if f.get("regions").is_some() {
        return held_regions(f).first().copied();
    }
    let e = Editor::open(doc, f.get("sketch")?.as_str()?)?;
    e.fill_points().first().map(|p| DVec3::from_array(*p))
}

/// The profile's reach along the axis: the held regions' outlines, every area for a whole sketch revolve, as the
/// engine sweeps the compound. 0 when it cannot be measured, which clamps nothing.
pub(super) fn min_pitch(doc: &Doc, f: &Value, dir: DVec3) -> f64 {
    let Some(e) = f.get("sketch").and_then(Value::as_str).and_then(|s| Editor::open(doc, s)) else { return 0.0 };
    let held: Option<Vec<DVec2>> =
        f.get("regions").map(|_| held_regions(f).iter().map(|p| e.plane.to_2d(*p)).collect());
    let loops: Vec<Vec<DVec3>> = e
        .regions()
        .into_iter()
        .filter(|o| held.as_ref().is_none_or(|h| h.iter().any(|p| regions::contains(o, *p))))
        .map(|o| o.iter().map(|p| e.plane.to_3d(*p)).collect())
        .collect();
    screw::axial_extent(&loops, dir)
}

pub(super) fn write(d: &mut Doc, id: &str, edit: impl FnOnce(&Value) -> Value) -> Result<(), String> {
    let at = tools::index_of(d, id).ok_or("the tool's feature is gone")?;
    let list = d.get_mut("features").and_then(Value::as_array_mut).ok_or("the document has no features")?;
    list[at] = edit(&list[at]);
    Ok(())
}

fn flat(p: Point<Pixels>) -> Vec2 {
    Vec2::new(p.x.as_f32(), p.y.as_f32())
}

impl Viewport {
    fn ours_revolve(&self) -> bool {
        self.tool.as_ref().is_some_and(|t| t.feature == self.revolve.feature)
    }

    /// The running revolve's handles. Shown while its regions pick is armed with regions held, a press ends that
    /// pick first, as a profile click does for Extrude.
    pub(super) fn revolve_frame(&self) -> Option<Frame> {
        let tool = self.tool.as_ref()?;
        if self.sketch.is_some() || tool.arm.is_some_and(|a| a.field != "regions") {
            return None;
        }
        let doc = self.doc()?;
        let f = tools::feature(doc, &tool.feature)?;
        if f.get("type").and_then(Value::as_str) != Some("revolve") {
            return None;
        }
        frame_of(f, profile_point(doc, f)?)
    }

    /// World points to window pixels, None when any of them does not project.
    fn revolve_screen(&self, pts: &[DVec3]) -> Option<Vec<Vec2>> {
        pts.iter().map(|p| self.to_screen(p.as_vec3()).map(flat)).collect()
    }

    /// A fixed screen length on round from the sweep's end, the way the sweep turns.
    fn revolve_arc(&self, f: &Frame) -> Option<Vec<Vec2>> {
        let span = screw::arc_span_deg(f.zero().length(), self.mm_per_px(f.end.as_vec3()), ARC_PX);
        let span = if f.angle < 0.0 { -span } else { span };
        let pts = screw::sweep_arc(f.at, (f.origin, f.dir), f.angle, f.pitch, span, ARC_SEGMENTS);
        self.revolve_screen(&pts).filter(|a| a.len() >= 2)
    }

    fn revolve_part(&self, f: &Frame, position: Point<Pixels>) -> Option<Part> {
        let reach = self.handle_reach(f.end.as_vec3(), f.arrow.as_vec3(), self.local(position));
        if reach.is_some_and(|r| r <= 0.0) {
            return Some(Part::Pitch);
        }
        self.revolve_arc(f).filter(|a| arc_hit(a, flat(position))).map(|_| Part::Angle)
    }

    fn revolve_travel(&self, end: Vec3, dir: Vec3, position: Point<Pixels>) -> Option<f64> {
        let (origin, ray) = self.ray_at(position);
        axis_travel(end, dir, origin, ray).map(f64::from)
    }

    fn revolve_turn(&self, base: DVec3, dir: DVec3, zero: DVec3, position: Point<Pixels>) -> Option<f64> {
        let (eye, ray) = self.ray_at(position);
        cursor_turn(base, dir, zero, eye.as_dvec3(), ray.as_dvec3())
    }

    fn revolve_grab(&self, f: &Frame, part: Part, position: Point<Pixels>) -> Option<Drag> {
        Some(match part {
            Part::Pitch => {
                let (end, dir) = (f.end.as_vec3(), f.dir.as_vec3());
                let proj = self.revolve_travel(end, dir, position)?;
                Drag::Pitch { rise: rise_of(f.angle, f.pitch), proj, end, dir, angle: f.angle }
            }
            Part::Angle => {
                let (base, zero) = (f.base(), f.zero());
                let turn = self.revolve_turn(base, f.dir, zero, position)?;
                Drag::Angle { base, dir: f.dir, zero, from: turn, turn, angle: f.angle, pitch: f.pitch }
            }
        })
    }

    pub(super) fn revolve_press(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some(f) = self.revolve_frame() else { return false };
        let Some(part) = self.revolve_part(&f, position) else { return false };
        // Edge on, the arc reads no turn, so the press is left to the orbit.
        let Some(drag) = self.revolve_grab(&f, part, position) else { return false };
        let Some(tool) = self.tool.as_ref() else { return false };
        let id = tool.feature.clone();
        let armed = tool.arm.is_some();
        let min_pitch = self.doc().and_then(|d| Some(min_pitch(d, tools::feature(d, &id)?, f.dir))).unwrap_or(0.0);
        if armed {
            self.set_arm(None, cx);
        }
        let last = if part == Part::Pitch { f.pitch } else { f.angle };
        self.revolve = Handles { feature: id, grab: Some(Grab { min_pitch, last, drag }), hot: Some(part) };
        self.hover = None;
        cx.notify();
        true
    }

    /// Drags a held handle, else lights the one under the cursor. True when it took the move.
    pub(super) fn revolve_move(&mut self, position: Point<Pixels>, fine: bool, cx: &mut Context<Self>) -> bool {
        let Some(g) = self.revolve.grab.as_ref().filter(|_| self.ours_revolve()) else {
            let hot = self.revolve_frame().and_then(|f| self.revolve_part(&f, position));
            if hot != self.revolve.hot {
                self.revolve.hot = hot;
                cx.notify();
            }
            return false;
        };
        let min_pitch = g.min_pitch;
        let value = match g.drag {
            Drag::Pitch { rise, proj: from, end, dir, angle } => {
                let Some(proj) = self.revolve_travel(end, dir, position) else { return true };
                let Some(pitch) = pitch_from_rise(rise + proj - from, angle) else { return true };
                let pitch = ed::snap(pitch, ed::snap_step(self.mm_per_px(end), fine));
                clamp_drag_pitch(pitch, min_pitch, angle)
            }
            Drag::Angle { base, dir, zero, from, turn, angle, pitch } => {
                let Some(now) = self.revolve_turn(base, dir, zero, position) else { return true };
                let turn = unwrap_turn(turn, now);
                if let Some(Grab { drag: Drag::Angle { turn: held, .. }, .. }) = self.revolve.grab.as_mut() {
                    *held = turn;
                }
                let step = if fine { FINE_ANGLE } else { ANGLE_STEP };
                clamp_drag_angle(ed::snap(angle + turn - from, step), pitch, min_pitch)
            }
        };
        let Some(g) = self.revolve.grab.as_mut().filter(|g| g.last != value) else { return true };
        g.last = value;
        let part = g.part();
        let written = self.run_edit(
            |r, d| match part {
                Part::Pitch => write(d, &r.feature, |f| with_pitch(f, value)),
                Part::Angle => write(d, &r.feature, |f| with_angle(f, value)),
            },
            cx,
        );
        if let Some(Err(why)) = written {
            self.say(why, cx);
        }
        true
    }

    pub(super) fn revolve_release(&mut self, cx: &mut Context<Self>) -> bool {
        if self.revolve.grab.take().is_none() {
            return false;
        }
        cx.notify();
        true
    }

    pub(super) fn revolve_held(&self) -> bool {
        self.revolve.grab.is_some() && self.ours_revolve()
    }

    fn revolve_lit(&self) -> Option<Part> {
        match self.revolve.grab.as_ref().filter(|_| self.ours_revolve()) {
            Some(g) => Some(g.part()),
            None => self.revolve.hot,
        }
    }

    pub(super) fn revolve_cursor(&self) -> Option<CursorStyle> {
        match (self.revolve_held(), self.revolve.hot.is_some() && self.revolve_frame().is_some()) {
            (true, _) => Some(CursorStyle::ClosedHand),
            (false, true) => Some(CursorStyle::OpenHand),
            _ => None,
        }
    }

    /// The arrow and the arc, lit while hovered or held and in `cut` while the build refuses the revolve. A held
    /// handle dashes a climbing sweep's helix, so the coil reads before a slow build lands.
    pub(super) fn paint_revolve(&self, bounds: Bounds<Pixels>, [idle, hot, cut, bg]: [Hsla; 4], window: &mut Window) {
        let Some(f) = self.revolve_frame() else { return };
        let id = self.tool.as_ref().map(|t| t.feature.as_str()).unwrap_or_default();
        let refused = self.issues.iter().any(|i| i.feature_id == id && !i.warning);
        let lit = self.revolve_lit();
        let color = |part| match (refused, lit == Some(part)) {
            (true, _) => cut,
            (false, true) => hot,
            (false, false) => idle,
        };
        if self.revolve_held() && f.pitch != 0.0 {
            let path = screw_path(f.at, (f.origin, f.dir), f.angle, f.pitch, screw::helix_segments(f.angle));
            if let Some(line) = self.revolve_screen(&path) {
                let white = Hsla::from(rgb(0xffffff)).opacity(feel::TAPER_GUIDE_OPACITY);
                super::gizmo::shape(window, &line, Some((1.0, feel::TAPER_GUIDE_DASH)), white);
            }
        }
        if let Some(arc) = self.revolve_arc(&f) {
            super::gizmo::paint_taper_arc(window, &arc, color(Part::Angle));
        }
        let end = f.end.as_vec3();
        let Some((a, k)) = self.handle_px(end, f.arrow.as_vec3()) else { return };
        let o = Vec2::new(bounds.origin.x.as_f32(), bounds.origin.y.as_f32());
        super::gizmo::drag_handle(window, a + o, k + o, self.handle_scale(end), color(Part::Pitch), bg);
    }
}
