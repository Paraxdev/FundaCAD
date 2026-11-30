//! FundaCAD 1's gizmo feel: the move tool's handle sizes and colours (moveTool.ts, slimRing.ts), the pattern tool's
//! shorter arrows (patternTool.ts), and the step a drag snaps to (gizmoStep.ts, dragStep.ts). Sizes are in screen
//! pixels.

use gpui::{rgb, Hsla};

use super::{Handle, Kind};

#[cfg(test)]
#[path = "gizmo_feel_tests.rs"]
mod tests;

/// The move gizmo's hovered or grabbed handle, and its held ring.
pub const HOT: u32 = 0xffe9a8;
/// The move and pattern gizmos' own axis colours, the same in every theme.
pub const AXIS: [u32; 3] = [0xff5a5a, 0x5ad15a, 0x5a9bff];

/// Root to tip, head included.
pub const MOVE_ARROW: f32 = 68.0;
const MOVE_HEAD: f32 = 16.0;
const MOVE_HEAD_R: f32 = 4.6;
const MOVE_SHAFT_R: f32 = 1.6;
/// A pattern's arrows and the push handle of Split, Draft and Offset Face (manipulator.ts HANDLE_LENGTH).
pub const SHORT_ARROW: f32 = 45.0;
const SHORT_HEAD: f32 = 11.0;
const SHORT_HEAD_R: f32 = 3.6;
const SHORT_SHAFT_R: f32 = 1.1;
pub const RING: f32 = 46.0;
pub const ARROW_GRAB: f32 = 6.5;
pub const RING_GRAB: f32 = 8.0;
const RING_THIN: f32 = 1.1;
const RING_THICK: f32 = 2.4;
const RING_IDLE_OPACITY: f32 = 0.75;
const RING_BACK_OPACITY: f32 = 0.22;
const RING_DRAG_BACK_OPACITY: f32 = 0.1;

/// Move steps per minor grid cell, the grid cell is 64 pixels: a 5 mm grid slides in 0.5 mm.
const MOVE_STEPS_PER_CELL: f64 = 10.0;
const GRID_CELL_PX: f64 = 64.0;
const FINE_DIVISOR: f64 = 10.0;
const MIN_STEP: f64 = 0.001;

pub fn hot() -> Hsla {
    rgb(HOT).into()
}

pub fn axis(k: usize) -> Hsla {
    rgb(AXIS[k % 3]).into()
}

/// An arrow's look: its length, its head's length and half width, and its shaft's stroke width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arrow {
    pub length: f32,
    pub head: f32,
    pub head_r: f32,
    pub shaft: f32,
}

pub fn arrow(kind: Kind) -> Arrow {
    match kind {
        Kind::Move => Arrow { length: MOVE_ARROW, head: MOVE_HEAD, head_r: MOVE_HEAD_R, shaft: 2.0 * MOVE_SHAFT_R },
        _ => Arrow { length: SHORT_ARROW, head: SHORT_HEAD, head_r: SHORT_HEAD_R, shaft: 2.0 * SHORT_SHAFT_R },
    }
}

pub fn grab(h: Handle) -> f32 {
    match h {
        Handle::Arrow(_) => ARROW_GRAB,
        Handle::Ring(_) => RING_GRAB,
    }
}

/// slimRing's ringLook: the ring under the hand thick, the others faint, the held one in the hot colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RingLook {
    pub width: f32,
    pub opacity: f32,
    pub held: bool,
}

pub fn ring_look(me: Handle, hover: Option<Handle>, grab: Option<Handle>) -> RingLook {
    let ring = |h: &Handle| matches!(h, Handle::Ring(_));
    let held = grab.filter(ring);
    let on = if grab.is_some() { held } else { hover.filter(ring) };
    let thin = 2.0 * RING_THIN;
    match on {
        None => RingLook { width: thin, opacity: RING_IDLE_OPACITY, held: false },
        Some(h) if h == me => RingLook { width: 2.0 * RING_THICK, opacity: 1.0, held: held.is_some() },
        Some(_) => RingLook {
            width: thin,
            opacity: if held.is_some() { RING_DRAG_BACK_OPACITY } else { RING_BACK_OPACITY },
            held: false,
        },
    }
}

/// units.ts niceStep: 1, 2, 5 or 10 times a power of ten, rounded to the nearest.
pub fn nice_step(rough: f64) -> f64 {
    if !(rough > 0.0 && rough.is_finite()) {
        return 1.0;
    }
    let tens = 10f64.powf(rough.log10().floor());
    let base = rough / tens;
    let nice = if base < 1.5 {
        1.0
    } else if base < 3.5 {
        2.0
    } else if base < 7.5 {
        5.0
    } else {
        10.0
    };
    nice * tens
}

fn finer(step: f64, fine: bool) -> f64 {
    (step / if fine { FINE_DIVISOR } else { 1.0 }).max(MIN_STEP)
}

/// gizmoMoveStep: a tenth of the grid cell drawn at this zoom, a tenth of that with Shift.
pub fn move_step(world_per_px: f32, fine: bool) -> f64 {
    let wpp = f64::from(world_per_px);
    if !(wpp > 0.0 && wpp.is_finite()) {
        return MIN_STEP;
    }
    finer(nice_step(wpp * GRID_CELL_PX) / MOVE_STEPS_PER_CELL, fine)
}

/// dragStep, what every other handle snaps to: one screen pixel niced, a tenth of it with Shift.
pub fn drag_step(world_per_px: f32, fine: bool) -> f64 {
    let wpp = f64::from(world_per_px);
    if !(wpp > 0.0 && wpp.is_finite()) {
        return MIN_STEP;
    }
    finer(nice_step(wpp), fine)
}

pub fn step(kind: Kind, world_per_px: f32, fine: bool) -> f64 {
    match kind {
        Kind::Move => move_step(world_per_px, fine),
        _ => drag_step(world_per_px, fine),
    }
}
