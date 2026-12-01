//! Move's popup values, as moveTool.ts types them: MOVE runs along the arrow last grabbed, ANGLE turns about the ring
//! last grabbed, SCALE stretches along the cube last grabbed, or every way while no cube was.

#[cfg(test)]
#[path = "gizmo_typed_tests.rs"]
mod tests;

use glam::{DQuat, DVec3, EulerRot};
use gpui::Context;
use serde_json::{json, Value};

use super::{compose, decompose, num, parts, Handle, Kind};
use crate::viewport::Viewport;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Typed {
    Move,
    Turn,
    Size,
}

/// What MOVE, ANGLE and SCALE show: the slide along the last arrow, the turn about the last ring, the factor along the
/// last cube, 0, 0 and the X factor while none was grabbed.
pub fn shown(f: &Value, pivot: DVec3, factors: [f64; 3], last: Option<Handle>) -> [f64; 3] {
    let (rot, t) = decompose(f, pivot);
    let slide = match last {
        Some(Handle::Arrow(k)) => t[k],
        _ => 0.0,
    };
    let turn = match last {
        Some(Handle::Ring(k)) => euler(rot)[k].to_degrees(),
        _ => 0.0,
    };
    let size = match last {
        Some(Handle::Cube(k)) => factors[k],
        _ => factors[0],
    };
    [super::clean(slide), super::clean(turn), size]
}

fn euler(rot: DQuat) -> [f64; 3] {
    let (x, y, z) = rot.to_euler(EulerRot::XYZ);
    [x, y, z]
}

/// The move with MOVE or ANGLE typed as `v`, or why it means nothing yet: a value only runs along a handle.
pub fn typed(f: &Value, pivot: DVec3, last: Option<Handle>, which: Typed, v: f64) -> Result<Value, String> {
    let mut out = f.clone();
    let (rot, t) = decompose(f, pivot);
    match (which, last) {
        (Typed::Move, Some(Handle::Arrow(k))) => {
            let key = ["dx", "dy", "dz"][k];
            out[key] = json!(super::clean(num(f, key) + v - t[k]));
        }
        (Typed::Move, Some(Handle::Cube(_))) => return Err(crate::i18n::t("tool.move.needScale")),
        (Typed::Move, _) => return Err(crate::i18n::t("tool.move.needArrow")),
        (Typed::Turn, Some(Handle::Ring(k))) => {
            let mut e = euler(rot);
            e[k] = v.to_radians();
            compose(&mut out, pivot, DQuat::from_euler(EulerRot::XYZ, e[0], e[1], e[2]), t);
        }
        (Typed::Turn, _) => return Err(crate::i18n::t("tool.move.needRing")),
        (Typed::Size, _) => {}
    }
    Ok(out)
}

/// The factors after SCALE is typed as `v`: along the last cube, or all three, so Scale's popup resizes evenly.
pub fn sized(factors: [f64; 3], last: Option<Handle>, v: f64) -> [f64; 3] {
    let v = v.max(parts::MIN_SCALE);
    match last {
        Some(Handle::Cube(k)) => {
            let mut s = factors;
            s[k] = v;
            s
        }
        _ => [v; 3],
    }
}

impl Viewport {
    /// MOVE, ANGLE and SCALE for the running body move, None for any other tool.
    pub fn move_typed(&self) -> Option<[f64; 3]> {
        let tool = self.tool.as_ref().filter(|t| t.arm.is_none())?;
        let f = crate::tools::feature(self.doc()?, &tool.feature)?;
        (super::kind(f)? == Kind::Move).then_some(())?;
        let factors = self.move_factors().unwrap_or([1.0; 3]);
        Some(shown(f, self.gizmo.pivot.as_dvec3(), factors, self.gizmo.last))
    }

    /// A value typed into the move's popup, written as the handle it runs along would write it.
    pub fn set_move_typed(&mut self, which: Typed, v: f64, cx: &mut Context<Self>) -> Result<(), String> {
        self.gizmo_target().ok_or("no body move is running")?;
        let last = self.gizmo.last;
        if which == Typed::Size {
            let from = self.move_factors().ok_or("a copy takes no scale")?;
            return self.set_move_factors(sized(from, last, v), cx);
        }
        let tool = self.tool.as_ref().ok_or("no tool is running")?;
        let f = crate::tools::feature(self.doc().ok_or("no document is open")?, &tool.feature)
            .ok_or("the move is gone")?
            .clone();
        let next = typed(&f, self.gizmo.pivot.as_dvec3(), last, which, v)?;
        if next != f {
            self.gizmo_apply(&next, cx);
        }
        Ok(())
    }
}
