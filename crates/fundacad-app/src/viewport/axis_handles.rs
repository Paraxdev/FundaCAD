//! An arrow along an axis and an arc about it, each usable alone: hit test, the reading of a drag, and the paint. What
//! the numbers mean stays with the tool that shows them.

#[cfg(test)]
#[path = "axis_handles_tests.rs"]
mod tests;

use glam::{DVec3, Vec2, Vec3};
use gpui::{Bounds, CursorStyle, Hsla, Pixels, Point, Window};
use serde_json::{json, Value};

use super::drag::axis_travel;
use super::screw::unwrap_turn;
use super::Viewport;
use crate::tools::{self, Doc};

pub(super) const ARC_GRAB_PX: f32 = 9.0;
pub(super) const ANGLE_STEP: f64 = 15.0;
/// Under this a ray runs too close along the arc's plane to read a turn, the move rings' rule.
const EDGE_ON: f64 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    Arrow,
    Arc,
}

/// A held handle, measured on the line or plane it had at the press.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Held {
    Arrow { root: Vec3, dir: Vec3, from: f64 },
    Arc { base: DVec3, dir: DVec3, zero: DVec3, from: f64, turn: f64 },
}

impl Held {
    pub(super) fn part(&self) -> Part {
        match self {
            Held::Arrow { .. } => Part::Arrow,
            Held::Arc { .. } => Part::Arc,
        }
    }
}

/// Where the arrow stands and points.
pub(super) type Arrow = (Vec3, Vec3);

/// The handles' colors: idle, hovered or held, and while the build refuses the step.
#[derive(Clone, Copy)]
pub(super) struct Ink {
    pub idle: Hsla,
    pub hot: Hsla,
    pub cut: Hsla,
    pub bg: Hsla,
    pub lit: Option<Part>,
    pub refused: bool,
}

impl Ink {
    fn of(&self, part: Part) -> Hsla {
        match (self.refused, self.lit == Some(part)) {
            (true, _) => self.cut,
            (false, true) => self.hot,
            (false, false) => self.idle,
        }
    }
}

pub(super) fn cursor(held: bool, over: bool) -> Option<CursorStyle> {
    match (held, over) {
        (true, _) => Some(CursorStyle::ClosedHand),
        (false, true) => Some(CursorStyle::OpenHand),
        _ => None,
    }
}

pub(super) fn rounded(v: f64) -> f64 {
    (v * 1e6).round() / 1e6
}

/// 0 removes the key, so a step dragged back reads as one never given the value.
pub(super) fn with_value(f: &Value, field: &str, value: f64) -> Value {
    let mut f = f.clone();
    let Some(o) = f.as_object_mut() else { return f };
    let value = rounded(value);
    if value == 0.0 {
        o.remove(field);
    } else {
        o.insert(field.into(), json!(value));
    }
    f
}

pub(super) fn write(d: &mut Doc, id: &str, edit: impl FnOnce(&Value) -> Value) -> Result<(), String> {
    let at = tools::index_of(d, id).ok_or("the tool's feature is gone")?;
    let list = d.get_mut("features").and_then(Value::as_array_mut).ok_or("the document has no features")?;
    list[at] = edit(&list[at]);
    Ok(())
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

pub(super) fn flat(p: Point<Pixels>) -> Vec2 {
    Vec2::new(p.x.as_f32(), p.y.as_f32())
}

impl Viewport {
    /// World points to window pixels, None when any of them does not project.
    pub(super) fn axis_screen(&self, pts: impl IntoIterator<Item = Vec3>) -> Option<Vec<Vec2>> {
        let pts: Option<Vec<Vec2>> = pts.into_iter().map(|p| self.to_screen(p).map(flat)).collect();
        pts.filter(|a| a.len() >= 2)
    }

    /// The handle under `position`, the arrow over the arc.
    pub(super) fn axis_part(
        &self,
        arrow: Option<Arrow>,
        arc: Option<&[Vec2]>,
        position: Point<Pixels>,
    ) -> Option<Part> {
        let reach = arrow.and_then(|(root, dir)| self.handle_reach(root, dir, self.local(position)));
        if reach.is_some_and(|r| r <= 0.0) {
            return Some(Part::Arrow);
        }
        arc.filter(|a| arc_hit(a, flat(position))).map(|_| Part::Arc)
    }

    fn axis_travel_at(&self, root: Vec3, dir: Vec3, position: Point<Pixels>) -> Option<f64> {
        let (origin, ray) = self.ray_at(position);
        axis_travel(root, dir, origin, ray).map(f64::from)
    }

    fn axis_turn_at(&self, base: DVec3, dir: DVec3, zero: DVec3, position: Point<Pixels>) -> Option<f64> {
        let (eye, ray) = self.ray_at(position);
        cursor_turn(base, dir, zero, eye.as_dvec3(), ray.as_dvec3())
    }

    /// None while the axis points at the eye, which leaves the press to the orbit.
    pub(super) fn arrow_grab(&self, root: Vec3, dir: Vec3, position: Point<Pixels>) -> Option<Held> {
        Some(Held::Arrow { root, dir, from: self.axis_travel_at(root, dir, position)? })
    }

    /// None edge on, where the arc reads no turn and the press is left to the orbit.
    pub(super) fn arc_grab(&self, base: DVec3, dir: DVec3, zero: DVec3, position: Point<Pixels>) -> Option<Held> {
        let from = self.axis_turn_at(base, dir, zero, position)?;
        Some(Held::Arc { base, dir, zero, from, turn: from })
    }

    /// Millimeters or degrees since the press, whole turns counted, and the handle to hold on to for the next move.
    pub(super) fn axis_delta(&self, held: Held, position: Point<Pixels>) -> Option<(f64, Held)> {
        match held {
            Held::Arrow { root, dir, from } => Some((self.axis_travel_at(root, dir, position)? - from, held)),
            Held::Arc { base, dir, zero, from, turn } => {
                let turn = unwrap_turn(turn, self.axis_turn_at(base, dir, zero, position)?);
                Some((turn - from, Held::Arc { base, dir, zero, from, turn }))
            }
        }
    }

    pub(super) fn paint_axis_handles(
        &self,
        bounds: Bounds<Pixels>,
        arrow: Option<Arrow>,
        arc: Option<&[Vec2]>,
        ink: Ink,
        window: &mut Window,
    ) {
        if let Some(arc) = arc {
            super::gizmo::paint_taper_arc(window, arc, ink.of(Part::Arc));
        }
        let Some((root, dir)) = arrow else { return };
        let Some((a, k)) = self.handle_px(root, dir) else { return };
        let o = flat(bounds.origin);
        let ink = [ink.of(Part::Arrow), ink.bg];
        super::gizmo::drag_handle(window, super::gizmo::HandleKind::Pull, [a + o, k + o], self.handle_scale(root), ink);
    }

    /// Whether the build refuses the running tool's step.
    pub(super) fn tool_refused(&self) -> bool {
        let id = self.tool.as_ref().map(|t| t.feature.as_str()).unwrap_or_default();
        self.issues.iter().any(|i| i.feature_id == id && !i.warning)
    }
}
