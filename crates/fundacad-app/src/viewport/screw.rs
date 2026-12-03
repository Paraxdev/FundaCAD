//! The helix a climbing revolve's profile travels, FundaCAD 1's screwMath.ts. The engine sweeps along the same
//! curve. The angle's sign sets which way it turns and the pitch's which way it climbs, independently.

#[cfg(test)]
#[path = "screw_tests.rs"]
mod tests;

use glam::{DQuat, DVec3};
use serde_json::Value;

fn vec3(v: Option<&Value>) -> Option<DVec3> {
    let a = v?.as_array()?;
    Some(DVec3::new(a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?))
}

/// The revolve's axis line as (origin, unit dir). A zero or missing direction falls back to Z, as the engine does.
pub fn revolve_axis(f: &Value) -> Option<(DVec3, DVec3)> {
    match f.get("axis")? {
        Value::String(s) => {
            let dir = match s.as_str() {
                "X" => DVec3::X,
                "Y" => DVec3::Y,
                _ => DVec3::Z,
            };
            Some((DVec3::ZERO, dir))
        }
        spec @ Value::Object(_) => {
            let origin = vec3(spec.get("origin")).unwrap_or(DVec3::ZERO);
            let dir = vec3(spec.get("dir")).and_then(DVec3::try_normalize).unwrap_or(DVec3::Z);
            Some((origin, dir))
        }
        _ => None,
    }
}

pub fn turns_of(angle_deg: f64) -> f64 {
    angle_deg / 360.0
}

pub fn rise_of(angle_deg: f64, pitch: f64) -> f64 {
    turns_of(angle_deg) * pitch
}

/// None for zero turns rather than an infinity for the engine.
pub fn pitch_from_rise(rise: f64, angle_deg: f64) -> Option<f64> {
    let turns = turns_of(angle_deg);
    (turns != 0.0).then(|| rise / turns)
}

/// Past a full turn a climb shorter than the profile collides with the last turn and the engine returns a self
/// intersecting solid, so the drag stops there. 0 stays reachable, a `min` of 0 means not measured.
pub fn clamp_drag_pitch(pitch: f64, min: f64, angle_deg: f64) -> f64 {
    if !(min > 0.0) || turns_of(angle_deg).abs() <= 1.0 {
        return pitch;
    }
    if pitch.abs() < 1e-9 {
        return 0.0;
    }
    if pitch.abs() < min {
        min.copysign(pitch)
    } else {
        pitch
    }
}

pub const MAX_DRAG_TURNS: f64 = 20.0;
/// Zero is not a revolve, and a snap step can land exactly on it.
pub const MIN_DRAG_ANGLE: f64 = 1.0;
/// Any wider and a small radius wraps the arc round into a ring.
pub const MAX_ARC_DEG: f64 = 70.0;

/// The multiple of a turn nearest `prev`, right for a hand moving under half a turn per frame.
pub fn unwrap_turn(prev: f64, raw: f64) -> f64 {
    if !raw.is_finite() {
        return prev;
    }
    if !prev.is_finite() {
        return raw;
    }
    raw + 360.0 * ((prev - raw) / 360.0).round()
}

/// A flat revolve stops at one turn, since the second re-sweeps the first, and so does a pitch that collides;
/// a clear climb stops at MAX_DRAG_TURNS.
pub fn clamp_drag_angle(deg: f64, pitch: f64, min_pitch: f64) -> f64 {
    if !deg.is_finite() {
        return MIN_DRAG_ANGLE;
    }
    let flat = pitch.abs() < 1e-9;
    let collides = min_pitch > 0.0 && pitch.abs() < min_pitch;
    let cap = 360.0 * if flat || collides { 1.0 } else { MAX_DRAG_TURNS };
    let sign = if deg < 0.0 { -1.0 } else { 1.0 };
    sign * deg.abs().clamp(MIN_DRAG_ANGLE, cap)
}

/// The degrees `px` screen pixels cover on a circle of `radius`, so the arc stays grabbable on a flange and a
/// thread alike.
pub fn arc_span_deg(radius: f64, mm_per_px: f64, px: f64) -> f64 {
    if !(radius > 1e-9) || !(mm_per_px > 0.0) || !px.is_finite() {
        return MAX_ARC_DEG;
    }
    MAX_ARC_DEG.min((px * mm_per_px).abs() / radius * 180.0 / std::f64::consts::PI)
}

/// On the sweep's own circle and climb, from the sweep's end on by the signed `span_deg`.
pub fn sweep_arc(
    at: DVec3,
    (origin, dir): (DVec3, DVec3),
    angle_deg: f64,
    pitch: f64,
    span_deg: f64,
    n: usize,
) -> Vec<DVec3> {
    let Some(dir) = dir.try_normalize() else { return Vec::new() };
    let rel = at - origin;
    let axial = rel.dot(dir);
    let radial = rel - dir * axial;
    if radial.length() < 1e-9 {
        return Vec::new();
    }
    let base = origin + dir * axial;
    let n = n.max(2);
    (0..=n)
        .map(|i| {
            let deg = angle_deg + span_deg * i as f64 / n as f64;
            base + dir * (pitch / 360.0 * deg) + DQuat::from_axis_angle(dir, deg.to_radians()) * radial
        })
        .collect()
}

/// Capped so a hundred turn spring cannot push thousands of vertices through a per frame rebuild.
pub fn helix_segments(angle_deg: f64) -> usize {
    let n = (turns_of(angle_deg).abs() * 16.0).ceil();
    if n.is_finite() {
        (n as usize).clamp(2, 2000)
    } else {
        2
    }
}

/// From `at`, any point of the profile, to the sweep's end. A point on the axis gives nothing, as the engine
/// refuses it.
pub fn screw_path(at: DVec3, (origin, dir): (DVec3, DVec3), angle_deg: f64, pitch: f64, n: usize) -> Vec<DVec3> {
    let Some(dir) = dir.try_normalize() else { return Vec::new() };
    let rel = at - origin;
    let axial = rel.dot(dir);
    let radial = rel - dir * axial;
    if radial.length() < 1e-9 {
        return Vec::new();
    }
    let base = origin + dir * axial;
    let rise = rise_of(angle_deg, pitch);
    let rad = angle_deg.to_radians();
    let n = n.max(2);
    (0..=n)
        .map(|i| {
            let t = i as f64 / n as f64;
            base + dir * (rise * t) + DQuat::from_axis_angle(dir, rad * t) * radial
        })
        .collect()
}

/// How far the profile reaches along the axis, the shortest climb per turn that clears the last turn.
pub fn axial_extent(loops: &[Vec<DVec3>], dir: DVec3) -> f64 {
    let Some(dir) = dir.try_normalize() else { return 0.0 };
    let along = loops.iter().flatten().map(|p| p.dot(dir));
    let (lo, hi) = along.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), t| (lo.min(t), hi.max(t)));
    if hi >= lo {
        hi - lo
    } else {
        0.0
    }
}
