//! The Revolve tool's handles on the model, FundaCAD 1's revolvePitchTool.ts: an arrow at the sweep's end along the
//! axis that drags the climb per turn, and an arc on round from there that drags the angle, counting turns.

#[cfg(test)]
#[path = "gizmo_revolve_tests.rs"]
mod tests;

use glam::{DVec2, DVec3, Vec2};
use gpui::{rgb, Bounds, Context, CursorStyle, Hsla, Pixels, Point, Window};
use serde_json::{json, Value};

use super::axis_handles::{self as ax, rounded, write, Held, Ink, Part, ANGLE_STEP};
use super::gizmo::feel;
use super::screw::{self, clamp_drag_angle, clamp_drag_pitch, pitch_from_rise, rise_of, screw_path};
use super::Viewport;
use crate::edgedrag as ed;
use crate::sketch::{regions, Editor};
use crate::tools::{self, Doc};

const ARC_PX: f64 = 72.0;
const ARC_SEGMENTS: usize = 20;
const FINE_ANGLE: f64 = 1.0;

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
    /// The angle and pitch at the press.
    angle: f64,
    pitch: f64,
    held: Held,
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

/// Pitch 0 removes the key, so a revolve dragged back flat reads as one never given a pitch.
pub(super) fn with_pitch(f: &Value, pitch: f64) -> Value {
    ax::with_value(f, "pitch", pitch)
}

pub(super) fn with_angle(f: &Value, deg: f64) -> Value {
    let mut f = f.clone();
    if let Some(o) = f.as_object_mut() {
        o.insert("angle".into(), json!(rounded(deg)));
    }
    f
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

    /// A fixed screen length on round from the sweep's end, the way the sweep turns.
    pub(super) fn revolve_arc(&self, f: &Frame) -> Option<Vec<Vec2>> {
        let span = screw::arc_span_deg(f.zero().length(), self.mm_per_px(f.end.as_vec3()), ARC_PX);
        let span = if f.angle < 0.0 { -span } else { span };
        let pts = screw::sweep_arc(f.at, (f.origin, f.dir), f.angle, f.pitch, span, ARC_SEGMENTS);
        self.axis_screen(pts.iter().map(|p| p.as_vec3()))
    }

    fn revolve_part(&self, f: &Frame, position: Point<Pixels>) -> Option<Part> {
        self.axis_part(Some((f.end.as_vec3(), f.arrow.as_vec3())), self.revolve_arc(f).as_deref(), position)
    }

    fn revolve_grab(&self, f: &Frame, part: Part, position: Point<Pixels>) -> Option<Held> {
        match part {
            Part::Arrow => self.arrow_grab(f.end.as_vec3(), f.dir.as_vec3(), position),
            Part::Arc => self.arc_grab(f.base(), f.dir, f.zero(), position),
        }
    }

    pub(super) fn revolve_press(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some(f) = self.revolve_frame() else { return false };
        let Some(part) = self.revolve_part(&f, position) else { return false };
        let Some(held) = self.revolve_grab(&f, part, position) else { return false };
        let Some(tool) = self.tool.as_ref() else { return false };
        let id = tool.feature.clone();
        let armed = tool.arm.is_some();
        let min_pitch = self.doc().and_then(|d| Some(min_pitch(d, tools::feature(d, &id)?, f.dir))).unwrap_or(0.0);
        if armed {
            self.set_arm(None, cx);
        }
        let last = if part == Part::Arrow { f.pitch } else { f.angle };
        let grab = Grab { min_pitch, last, angle: f.angle, pitch: f.pitch, held };
        self.revolve = Handles { feature: id, grab: Some(grab), hot: Some(part) };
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
        let Grab { min_pitch, angle, pitch, held, .. } = *g;
        let Some((delta, now)) = self.axis_delta(held, position) else { return true };
        if let Some(g) = self.revolve.grab.as_mut() {
            g.held = now;
        }
        let value = match held {
            Held::Arrow { root, .. } => {
                let Some(to) = pitch_from_rise(rise_of(angle, pitch) + delta, angle) else { return true };
                let per_px = self.mm_per_px(root) * pitch_from_rise(1.0, angle).map_or(1.0, f64::abs);
                let pitch = ed::follow::follow(to, pitch, per_px, fine);
                clamp_drag_pitch(pitch, min_pitch, angle)
            }
            Held::Arc { .. } => {
                let step = if fine { FINE_ANGLE } else { ANGLE_STEP };
                clamp_drag_angle(ed::snap(angle + delta, step), pitch, min_pitch)
            }
        };
        let Some(g) = self.revolve.grab.as_mut().filter(|g| g.last != value) else { return true };
        g.last = value;
        let written = self.run_edit(
            |r, d| match held.part() {
                Part::Arrow => write(d, &r.feature, |f| with_pitch(f, value)),
                Part::Arc => write(d, &r.feature, |f| with_angle(f, value)),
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
            Some(g) => Some(g.held.part()),
            None => self.revolve.hot,
        }
    }

    pub(super) fn revolve_cursor(&self) -> Option<CursorStyle> {
        ax::cursor(self.revolve_held(), self.revolve.hot.is_some() && self.revolve_frame().is_some())
    }

    /// The arrow and the arc, lit while hovered or held and in `cut` while the build refuses the revolve. A held
    /// handle dashes a climbing sweep's helix, so the coil reads before a slow build lands.
    pub(super) fn paint_revolve(&self, bounds: Bounds<Pixels>, [idle, hot, cut, bg]: [Hsla; 4], window: &mut Window) {
        let Some(f) = self.revolve_frame() else { return };
        if self.revolve_held() && f.pitch != 0.0 {
            let path = screw_path(f.at, (f.origin, f.dir), f.angle, f.pitch, screw::helix_segments(f.angle));
            if let Some(line) = self.axis_screen(path.iter().map(|p| p.as_vec3())) {
                let white = Hsla::from(rgb(0xffffff)).opacity(feel::TAPER_GUIDE_OPACITY);
                super::gizmo::shape(window, &line, Some((1.0, feel::TAPER_GUIDE_DASH)), white);
            }
        }
        let ink = Ink { idle, hot, cut, bg, lit: self.revolve_lit(), refused: self.tool_refused() };
        let arrow = Some((f.end.as_vec3(), f.arrow.as_vec3()));
        self.paint_axis_handles(bounds, arrow, self.revolve_arc(&f).as_deref(), ink, window);
    }
}
