//! datumPoseTool.ts's rings: a datum plane turns about its reference x (Tilt X), about the y that leaves (Tilt Y) and
//! about its own normal (Spin), each ring driving one field as document/datumPose.ts does.

#[cfg(test)]
#[path = "gizmo_datum_rings_tests.rs"]
mod tests;

use glam::{DQuat, DVec3, Vec3};
use serde_json::{json, Value};

/// datumRings.ts RING_PX.
pub const RING_PX: f32 = 62.0;
/// The faint outline round the three, so they read as one ball.
pub const RIM_PX: f32 = RING_PX + 0.5;
pub const RIM_OPACITY: f32 = 0.16;
pub const TURNS: [&str; 3] = ["tiltX", "tiltY", "spin"];
const STEP: f64 = 5.0;
const FINE: f64 = 1.0;
const RING_STEPS: usize = 64;

fn num(f: &Value, key: &str) -> f64 {
    f.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

/// datumPoseTool.ts tiltStep: 5 degrees, 1 with Shift, free with Alt.
pub fn step(shift: bool, alt: bool) -> f64 {
    if alt {
        0.0
    } else if shift {
        FINE
    } else {
        STEP
    }
}

/// Into (-180, 180], so a tilt dragged past half a turn reads the short way round.
pub fn fold(deg: f64) -> f64 {
    let mut d = deg % 360.0;
    if d > 180.0 {
        d -= 360.0;
    }
    if d <= -180.0 {
        d += 360.0;
    }
    d + 0.0
}

fn snap(deg: f64, step: f64) -> f64 {
    if step > 0.0 && deg.is_finite() {
        (deg / step).round() * step
    } else {
        deg
    }
}

/// A turn field written with a parameter keeps its ring away, a drag would write a number over the name.
pub fn locked(f: &Value, k: usize) -> bool {
    f.get(TURNS[k]).is_some_and(|v| !v.is_null() && !v.is_number())
}

fn reference(f: &Value) -> Option<crate::sketch::Plane> {
    crate::sketch::Plane::from_spec(f.get("plane")?)
}

/// datumPose.ts pivotOf without the offset: the reference origin moved by Shift X and Y.
pub fn base(f: &Value) -> Option<DVec3> {
    let p = reference(f)?;
    Some(p.origin + p.u * num(f, "shiftX") + p.v * num(f, "shiftY"))
}

/// datumPose.ts turnAxes: Tilt X about the reference u, Tilt Y about u's y turned by Tilt X, Spin about the normal both
/// tilts leave.
pub fn turn_axes(f: &Value) -> Option<[Vec3; 3]> {
    let p = reference(f)?;
    let qx = DQuat::from_axis_angle(DVec3::X, num(f, "tiltX").to_radians());
    let qxy = qx * DQuat::from_axis_angle(DVec3::Y, num(f, "tiltY").to_radians());
    let world = |l: DVec3| (p.u * l.x + p.v * l.y + p.n * l.z).normalize_or_zero().as_vec3();
    Some([p.u.normalize_or_zero().as_vec3(), world(qx * DVec3::Y), world(qxy * DVec3::Z)])
}

/// The datum after its ring `k` is dragged `travel` degrees from `start`, and the snapped turn the dial shows. A turn
/// of 0 is left out, as datumPose.ts poseFields writes it.
pub fn turned(start: &Value, k: usize, travel: f64, step: f64) -> (Value, f64) {
    let from = num(start, TURNS[k]);
    let raw = snap(from + travel, step);
    let v = (fold(raw) * 1e4).round() / 1e4 + 0.0;
    let mut f = start.clone();
    match f.as_object_mut() {
        Some(o) if v == 0.0 => {
            o.remove(TURNS[k]);
        }
        _ => f[TURNS[k]] = json!(v),
    }
    (f, raw - from)
}

/// Ring `axis`'s circle about `at`, starting where the dial's frame starts so the two agree.
pub fn ring(at: Vec3, axis: Vec3, radius: f32) -> Vec<Vec3> {
    let r = if axis.x.abs() < 0.9 { Vec3::X } else { Vec3::Z };
    let u = (r - axis * r.dot(axis)).normalize_or_zero();
    let v = axis.cross(u);
    (0..=RING_STEPS)
        .map(|i| {
            let a = i as f32 / RING_STEPS as f32 * std::f32::consts::TAU;
            at + (u * a.cos() + v * a.sin()) * radius
        })
        .collect()
}
