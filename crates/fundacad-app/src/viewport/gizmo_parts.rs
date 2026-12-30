//! The rest of FundaCAD 1's move gizmo (moveTool.ts): squares that slide in a plane, cubes that resize along an axis
//! through a scale feature written just before the move (moveTarget.ts scaleFeature), and the origin dot that moves
//! the pivot and snaps to the model's corners, edge middles and face centres (pointSnap.ts).

use glam::{DVec3, Vec2, Vec3};
use serde_json::{json, Value};

use super::{clean, decompose, feel, snap, Kind, AXES};
use crate::tools::{self, Doc};

#[cfg(test)]
#[path = "gizmo_parts_tests.rs"]
mod tests;

/// transformGizmo.ts MIN_SCALE, a cube never flattens a body to nothing.
pub const MIN_SCALE: f64 = 0.01;
const FACTORS: [&str; 3] = ["sx", "sy", "sz"];

pub fn plane_axes(n: usize) -> (usize, usize) {
    ((n + 1) % 3, (n + 2) % 3)
}

/// The square for the plane square to axis `n`, at its grab size and closed. It draws at PLANE_SIZE of PLANE_HIT.
pub fn plane_quad(at: Vec3, n: usize, world_per_px: f32) -> Vec<Vec3> {
    let (u, v) = plane_axes(n);
    let (u, v) = (AXES[u] * world_per_px, AXES[v] * world_per_px);
    let c = at + (u + v) * feel::PLANE_AT;
    let h = feel::PLANE_HIT / 2.0;
    [(-h, -h), (h, -h), (h, h), (-h, h), (-h, -h)].iter().map(|(a, b)| c + u * *a + v * *b).collect()
}

/// The corners of the resize cube on axis `k`.
pub fn cube_corners(at: Vec3, k: usize, world_per_px: f32) -> Vec<Vec3> {
    let c = at + AXES[k] * feel::SCALE_AT * world_per_px;
    let h = feel::SCALE_BOX / 2.0 * world_per_px;
    let side = |bit: usize| if bit == 0 { -h } else { h };
    (0..8).map(|i| c + Vec3::new(side(i & 1), side(i & 2), side(i & 4))).collect()
}

/// The convex hull, closed, which is how a flat lit cube reads on screen.
pub fn hull(pts: &[Vec2]) -> Vec<Vec2> {
    let mut p: Vec<Vec2> = pts.to_vec();
    p.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    p.dedup();
    if p.len() < 3 {
        return p;
    }
    let cross = |o: Vec2, a: Vec2, b: Vec2| (a - o).perp_dot(b - o);
    let mut out: Vec<Vec2> = Vec::new();
    for pass in [false, true] {
        let start = out.len();
        let it: Box<dyn Iterator<Item = &Vec2>> = if pass { Box::new(p.iter().rev()) } else { Box::new(p.iter()) };
        for &q in it {
            while out.len() >= start + 2 && cross(out[out.len() - 2], out[out.len() - 1], q) <= 0.0 {
                out.pop();
            }
            out.push(q);
        }
        out.pop();
    }
    if let Some(first) = out.first().copied() {
        out.push(first);
    }
    out
}

/// How far `p` is outside manipulator.ts's grab proxies for the push handle from `root` to `tip` at `scale`: a
/// stem of radius PUSH_GRAB over 4 to 34 of the profile's 45 and a head of radius PUSH_GRAB_HEAD at 38, both
/// shrinking with the handle. At most 0 is a hit.
pub fn push_reach(root: Vec2, tip: Vec2, p: Vec2, scale: f32) -> f32 {
    let at = |y: f32| root + (tip - root) * (y / feel::SHORT_ARROW);
    let stem = super::to_segment(p, at(4.0), at(34.0)) - feel::PUSH_GRAB * scale;
    let finger = if gpui::last_pointer() == gpui::PointerKind::Touch { feel::FINGER_GRAB } else { 0.0 };
    let head = p.distance(at(38.0)) - feel::PUSH_GRAB_HEAD * scale - finger;
    stem.min(head)
}

/// Even odd, over a closed outline.
pub fn inside(poly: &[Vec2], p: Vec2) -> bool {
    let mut on = false;
    for w in poly.windows(2) {
        let (a, b) = (w[0], w[1]);
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            on = !on;
        }
    }
    on
}

/// A move after the square for plane `n` slid `delta`: both axes it spans land on `step`, the third stays put.
pub fn slid(start: &Value, pivot: Vec3, n: usize, delta: DVec3, step: f64) -> Value {
    let mut f = start.clone();
    let (_, t) = decompose(start, pivot.as_dvec3());
    let (u, v) = plane_axes(n);
    // Each d moves by just its own axis's travel, so the turn and the third axis keep their numbers exactly: a
    // recompose rounds them and can swap the Euler angles for an equal turn.
    for j in [u, v] {
        let key = ["dx", "dy", "dz"][j];
        let d = start.get(key).and_then(Value::as_f64).unwrap_or(0.0);
        f[key] = json!(clean(d + snap(t[j] + delta[j], step) - t[j]));
    }
    f
}

/// Whether the push handle turns to point the way a value under zero runs, and whether it takes the cut colour: a face
/// offset and a draft both (faceOffsetTool.ts, draftTool.ts), a split's plane offset only turns (planeOffsetTool.ts).
pub fn push_tone(kind: Kind, f: &Value) -> (bool, bool) {
    let key = match kind {
        Kind::Split | Kind::Datum => "offset",
        Kind::OffsetFace | Kind::Extrude => super::push_key(f),
        Kind::Draft => "angle",
        _ => return (false, false),
    };
    let flip = super::engraved(f) || f.get(key).and_then(Value::as_f64).is_some_and(|v| v < 0.0);
    // extrudeTool.ts drawsAsCut: a cut chosen outright is red whichever way it points.
    let chosen = kind == Kind::Extrude && f.get("operation").and_then(Value::as_str) == Some("cut");
    (flip, (flip || chosen) && !matches!(kind, Kind::Split | Kind::Datum))
}

/// gizmoStep.ts snapScaleFactor: the dragged extent lands on whole slide steps, never under one.
pub fn snap_scale_factor(factor: f64, extent: f64, step: f64) -> f64 {
    if !(extent > 0.0 && step > 0.0 && factor.is_finite()) {
        return factor;
    }
    snap(factor * extent, step).max(step) / extent
}

/// The scale feature a move's cubes wrote: the one just before it, which the tool added.
pub fn companion<'a>(doc: &'a Doc, before: &Doc, id: &str) -> Option<&'a Value> {
    let at = tools::index_of(doc, id)?.checked_sub(1)?;
    let f = doc.get("features")?.as_array()?.get(at)?;
    let fid = f.get("id")?.as_str()?;
    let ours = f.get("type")?.as_str()? == "scale" && f.get("about").is_some();
    (ours && tools::feature(before, fid).is_none()).then_some(f)
}

pub fn factors(c: Option<&Value>) -> [f64; 3] {
    c.map_or([1.0; 3], |c| FACTORS.map(|k| c.get(k).and_then(Value::as_f64).unwrap_or(1.0)))
}

fn r6(v: f64) -> f64 {
    (v * 1e6).round() / 1e6 + 0.0
}

/// moveTarget.ts scaleFeature, on the move's bodies.
pub fn scale_feature(id: &str, mv: &Value, s: [f64; 3], about: Vec3) -> Value {
    let a = about.as_dvec3();
    let mut f = json!({
        "id": id, "type": "scale", "factor": 1,
        "sx": r6(s[0]), "sy": r6(s[1]), "sz": r6(s[2]),
        "about": [r6(a.x), r6(a.y), r6(a.z)],
    });
    if let Some(b) = mv.get("bodies").filter(|b| b.as_array().is_some_and(|a| !a.is_empty())) {
        f["bodies"] = b.clone();
    }
    f
}

/// Writes the resize as scale feature `sid` just before move `id`, or takes it out once every factor is back to 1.
pub fn set_companion(doc: &mut Doc, id: &str, sid: &str, s: [f64; 3], about: Vec3) -> Result<(), String> {
    let mv = tools::feature(doc, id).cloned().ok_or_else(|| format!("the document has no feature {id}"))?;
    let had = tools::index_of(doc, sid);
    let unit = s.iter().all(|v| (v - 1.0).abs() < 1e-9);
    let about = had
        .and_then(|i| doc["features"][i].get("about"))
        .and_then(|a| a.as_array().filter(|a| a.len() == 3).map(|a| a.iter().map(|v| v.as_f64().unwrap_or(0.0) as f32)))
        .map(|mut a| Vec3::new(a.next().unwrap_or(0.0), a.next().unwrap_or(0.0), a.next().unwrap_or(0.0)))
        .unwrap_or(about);
    let rollback = doc.get("rollback").and_then(Value::as_u64).map(|r| r as usize);
    let list = doc.get_mut("features").and_then(Value::as_array_mut).ok_or("the document's features are not a list")?;
    let shift = |by: isize, from: usize| rollback.filter(|r| *r > from).map(|r| (r as isize + by) as usize);
    let moved = match (had, unit) {
        (Some(i), true) => {
            list.remove(i);
            shift(-1, i)
        }
        (Some(i), false) => {
            list[i] = scale_feature(sid, &mv, s, about);
            None
        }
        (None, true) => None,
        (None, false) => {
            let at = list.iter().position(|f| f.get("id").and_then(Value::as_str) == Some(id)).unwrap_or(list.len());
            list.insert(at, scale_feature(sid, &mv, s, about));
            shift(1, at)
        }
    };
    if let Some(r) = moved {
        doc.insert("rollback".into(), json!(r));
    }
    Ok(())
}

/// What a point under the cursor is, weakest first: pointSnap.ts ranks a corner over a middle over a centre, and a
/// bare surface point is no snap at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PointKind {
    Surface,
    Centre,
    Middle,
    Corner,
}

/// pointSnap.ts pickPoint: the strongest kind within `reach` pixels, the nearest of those.
pub fn pick_point(
    cands: &[(Vec3, PointKind)],
    to_screen: impl Fn(Vec3) -> Option<Vec2>,
    at: Vec2,
    reach: f32,
) -> Option<(Vec3, PointKind)> {
    let mut best: Option<(PointKind, f32, Vec3)> = None;
    for &(p, kind) in cands {
        let Some(s) = to_screen(p) else { continue };
        let d = s.distance(at);
        if d > reach || !d.is_finite() {
            continue;
        }
        if best.is_none_or(|(k, bd, _)| kind > k || (kind == k && d < bd)) {
            best = Some((kind, d, p));
        }
    }
    best.map(|(k, _, p)| (p, k))
}

/// The ends and middles of `lines`, what a snap may land on.
pub fn edge_points(lines: &[Vec<Vec3>]) -> Vec<(Vec3, PointKind)> {
    let mut out = Vec::new();
    for line in lines {
        if let (Some(a), Some(b)) = (line.first(), line.last()) {
            out.push((*a, PointKind::Corner));
            out.push((*b, PointKind::Corner));
        }
        if line.len() >= 2 {
            if let Some(m) = super::super::edges::midpoint(line) {
                out.push((m, PointKind::Middle));
            }
        }
    }
    out
}

/// The area weighted centre of the triangles in `tris`.
pub fn centre(tris: &[[Vec3; 3]]) -> Option<Vec3> {
    let area = |t: &[Vec3; 3]| (t[1] - t[0]).cross(t[2] - t[0]).length();
    let total: f32 = tris.iter().map(area).sum();
    (total > 0.0).then(|| tris.iter().map(|t| (t[0] + t[1] + t[2]) / 3.0 * area(t)).sum::<Vec3>() / total)
}

/// Whether pattern arrow `k` is the axis in use, None for a gizmo whose arrows do not fade (patternTool.ts tick).
pub fn chosen(kind: super::Kind, f: &Value, k: usize) -> Option<bool> {
    match kind {
        super::Kind::Linear => Some(f.get("axis").and_then(Value::as_str).unwrap_or("X") == super::NAMES[k]),
        super::Kind::Circular => Some(super::turn_line(f).is_some_and(|(_, d)| d.dot(AXES[k]).abs() > 0.9999)),
        _ => None,
    }
}
