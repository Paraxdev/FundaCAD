//! Move's popup values, as moveTool.ts types them: MOVE runs along the arrow last grabbed, or the way the centre was
//! last dragged, ANGLE turns about the ring last grabbed, SCALE stretches along the cube last grabbed. MOVE and ANGLE
//! count from the last Enter or drag let go, where moveTool.ts commits and reopens, so the tool stays one undo step
//! and Esc goes back to there.

#[cfg(test)]
#[path = "gizmo_typed_tests.rs"]
mod tests;

use glam::{DQuat, DVec3, EulerRot};
use gpui::Context;
use serde_json::{json, Value};

use super::{compose, decompose, num, parts, Handle, Kind};
use crate::tools::Doc;
use crate::viewport::Viewport;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Typed {
    Move,
    Turn,
    Size,
}

/// The move's turn and pivot travel since `base`, the move as the last Enter left it.
fn since(f: &Value, base: Option<&Value>, pivot: DVec3) -> (DQuat, DVec3, DQuat) {
    let (rot, t) = decompose(f, pivot);
    let (from, at) = base.map_or((DQuat::IDENTITY, DVec3::ZERO), |b| decompose(b, pivot));
    (rot * from.inverse(), t - at, from)
}

/// What MOVE, ANGLE and SCALE show: the slide along the last arrow, or along `free` the way the centre last ran, and
/// the turn about the last ring since `base`, the factor along the last cube, 0, 0 and the X factor while none was
/// grabbed.
pub fn shown(
    f: &Value,
    base: Option<&Value>,
    pivot: DVec3,
    factors: [f64; 3],
    last: Option<Handle>,
    free: Option<DVec3>,
) -> [f64; 3] {
    let (rot, t, _) = since(f, base, pivot);
    let slide = match (last, free) {
        (Some(Handle::Arrow(k)), _) => t[k],
        (Some(Handle::Free), Some(dir)) => t.dot(dir),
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

/// The move with MOVE or ANGLE typed as `v` past `base`, or why it means nothing yet: a value only runs along a
/// handle, or along `free` after a free drag.
pub fn typed(
    f: &Value,
    base: Option<&Value>,
    pivot: DVec3,
    last: Option<Handle>,
    free: Option<DVec3>,
    which: Typed,
    v: f64,
) -> Result<Value, String> {
    let mut out = f.clone();
    let (rot, t, from) = since(f, base, pivot);
    let (_, travel) = decompose(f, pivot);
    match (which, last) {
        (Typed::Move, Some(Handle::Arrow(k))) => {
            let key = ["dx", "dy", "dz"][k];
            out[key] = json!(super::clean(num(f, key) + v - t[k]));
        }
        (Typed::Move, Some(Handle::Free)) => {
            let Some(dir) = free else { return Err(crate::i18n::t("tool.move.needArrow")) };
            let by = dir * v - t;
            for (k, key) in ["dx", "dy", "dz"].iter().enumerate() {
                out[*key] = json!(super::clean(num(f, key) + by[k]));
            }
        }
        (Typed::Move, Some(Handle::Cube(_))) => return Err(crate::i18n::t("tool.move.needScale")),
        (Typed::Move, _) => return Err(crate::i18n::t("tool.move.needArrow")),
        (Typed::Turn, Some(Handle::Ring(k))) => {
            let mut e = euler(rot);
            e[k] = v.to_radians();
            compose(&mut out, pivot, DQuat::from_euler(EulerRot::XYZ, e[0], e[1], e[2]) * from, travel);
        }
        (Typed::Turn, _) => return Err(crate::i18n::t("tool.move.needRing")),
        (Typed::Size, _) => {}
    }
    Ok(out)
}

/// The factors after SCALE is typed as `v` along the last cube, refused while no cube was grabbed, as moveTool.ts
/// typedWithoutHandle.
pub fn sized(factors: [f64; 3], last: Option<Handle>, v: f64) -> Result<[f64; 3], String> {
    let Some(Handle::Cube(k)) = last else { return Err(crate::i18n::t("tool.move.needCube")) };
    let mut s = factors;
    s[k] = v.max(parts::MIN_SCALE);
    Ok(s)
}

/// Whether letting go of a drag of `handle` starts MOVE and ANGLE again, as moveTool.ts commits and reopens only a
/// drag that left the document `now` other than it was `pressed`, so one dragged out and back stays cancellable. The
/// origin only moves the pivot.
pub fn rebases(handle: Handle, pressed: Option<&Doc>, now: Option<&Doc>) -> bool {
    pressed.is_some() && pressed != now && handle != Handle::Origin
}

/// How finish ends a move: OK stays OK, a cancel after an Enter becomes OK with the entered document to put back.
/// A snapshot is dropped unused when no tool runs, it belongs to a run that already ended.
pub fn settle(ok: bool, running: bool, entered: &mut Option<Doc>) -> (bool, Option<Doc>) {
    if ok {
        return (true, None);
    }
    match (running, entered.take()) {
        (true, Some(doc)) => (true, Some(doc)),
        _ => (false, None),
    }
}

impl Viewport {
    /// MOVE, ANGLE and SCALE for the running body move, None for any other tool.
    pub fn move_typed(&self) -> Option<[f64; 3]> {
        let tool = self.tool.as_ref().filter(|t| t.arm.is_none())?;
        let f = &self.live_feature(&tool.feature)?;
        (super::kind(f)? == Kind::Move).then_some(())?;
        let factors = self.move_factors().unwrap_or([1.0; 3]);
        let base = self.move_base(&tool.feature);
        Some(shown(f, base, self.gizmo.pivot.as_dvec3(), factors, self.gizmo.last, self.gizmo.free_dir))
    }

    fn move_base(&self, id: &str) -> Option<&Value> {
        self.gizmo.entered.as_ref().and_then(|d| crate::tools::feature(d, id))
    }

    /// After an Enter: true, and MOVE and ANGLE count from here, when the running body move took a value from it.
    pub fn move_entered(&mut self, before: Option<&Doc>) -> bool {
        if self.move_typed().is_none() || self.doc() == before {
            return false;
        }
        self.take_entered();
        true
    }

    /// A drag let go on the running body move, where moveTool.ts commits and reopens: MOVE and ANGLE count from here
    /// and Esc keeps it.
    pub(in crate::viewport) fn move_released(&mut self) {
        if self.move_typed().is_some() {
            self.take_entered();
        }
    }

    fn take_entered(&mut self) {
        self.gizmo.entered = self.doc().cloned();
        self.gizmo.based += 1;
    }

    /// Changes each time MOVE and ANGLE start counting again.
    pub fn move_based(&self) -> u64 {
        self.gizmo.based
    }

    /// Esc after an Enter puts the move back as that Enter left it and keeps it, as moveTool.ts cancels only the
    /// session it reopened. False when nothing was entered.
    pub(in crate::viewport) fn move_keep_entered(&mut self, ok: bool) -> bool {
        let (ok, back) = settle(ok, self.tool.is_some(), &mut self.gizmo.entered);
        let Some(doc) = back else { return ok };
        let Some(session) = self.session.as_mut() else { return false };
        match session.edit(move |d| {
            d.clone_from(&doc);
            Ok(())
        }) {
            Ok(Some(_)) => self.win.changes += 1,
            Ok(None) => {}
            Err(e) => self.message = Some(e),
        }
        true
    }

    /// The tool is over or undone whole, so the next MOVE and ANGLE count from the start and no Esc restores it.
    pub(in crate::viewport) fn move_forget_entered(&mut self) {
        self.gizmo.entered = None;
    }

    /// A value typed into the move's popup, written as the handle it runs along would write it.
    pub fn set_move_typed(&mut self, which: Typed, v: f64, cx: &mut Context<Self>) -> Result<(), String> {
        self.gizmo_target().ok_or("no body move is running")?;
        let last = self.gizmo.last;
        if which == Typed::Size {
            let from = self.move_factors().ok_or("a copy takes no scale")?;
            return self.set_move_factors(sized(from, last, v)?, cx);
        }
        let tool = self.tool.as_ref().ok_or("no tool is running")?;
        let f = crate::tools::feature(self.doc().ok_or("no document is open")?, &tool.feature)
            .ok_or("the move is gone")?
            .clone();
        let (base, free) = (self.move_base(&tool.feature), self.gizmo.free_dir);
        let next = typed(&f, base, self.gizmo.pivot.as_dvec3(), last, free, which, v)?;
        if next != f {
            self.gizmo_apply(&next, cx);
        }
        Ok(())
    }
}
