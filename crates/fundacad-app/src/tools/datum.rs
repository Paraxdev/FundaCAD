//! The faces, planes and edges a datum follows, asked for one after another: what each tool needs, what it asks with
//! and where the datum lies, worked out as datum_refs.rs in the engine does.

#[cfg(test)]
#[path = "datum_tests.rs"]
mod tests;

use glam::{DQuat, DVec3};
use serde_json::{json, Value};

use super::starters::{mid_cache, plane_def};
use super::{build, empty, put, Doc, Start, Target};
use crate::selection::{Pick, PickKind, Selection};

const fn one(field: &'static str, kind: PickKind) -> Target {
    Target { field, kind, many: false }
}

const PLANES: [Target; 2] = [one("through.a", PickKind::Plane), one("through.b", PickKind::Plane)];
const EDGES: [Target; 2] = [one("through.a", PickKind::Edge), one("through.b", PickKind::Edge)];
const EDGE: Target = one("through.edge", PickKind::Edge);
const FROM: Target = one("through.from", PickKind::Plane);
const ROUND: Target = one("through.face", PickKind::Face);
const AXIS_EDGE: Target = one("axisEdge", PickKind::Edge);

/// The tool with what the selection gives it, the rest left to be asked for.
pub fn start(tool: &str, s: &Selection) -> Result<Start, String> {
    let plane =
        |name: &str, kind: &str| json!({"type": "datumPlane", "plane": "XY", "name": name, "through": {"kind": kind}});
    let axis = json!({"type": "datumAxis", "origin": [0, 0, 0], "dir": [0, 0, 1], "name": "Axis"});
    let (mut f, need) = match tool {
        "midplane" => (plane("Midplane", "mid"), PLANES.to_vec()),
        "plane-two-edges" => (plane("Plane", "twoEdges"), EDGES.to_vec()),
        "plane-normal-edge" => (plane("Normal plane", "normalToEdge"), vec![EDGE]),
        "plane-angle" => (plane("Angled plane", "angle"), vec![EDGE, FROM]),
        "datum-axis-edge" => (axis, vec![AXIS_EDGE]),
        "axis-cylinder" => (axis, vec![ROUND]),
        "axis-planes" => (axis, PLANES.to_vec()),
        _ => return Err(format!("{tool} follows nothing")),
    };
    match tool {
        "plane-normal-edge" => f["t"] = json!(0.5),
        "plane-angle" => f["angle"] = json!(45),
        "axis-cylinder" => f["through"] = json!({"kind": "cylinder"}),
        "axis-planes" => f["through"] = json!({"kind": "planes"}),
        _ => {}
    }
    let mut left: Vec<&Pick> = s.picks.iter().collect();
    let mut taken = Vec::new();
    for t in &need {
        let Some(i) = left.iter().position(|p| takes(&f, t, p).is_ok()) else { continue };
        let pick = left.remove(i);
        put(&mut f, t.field, entry(t, pick));
        cache(&mut f, t, pick);
        taken.push(pick);
    }
    if tool == "midplane" && taken.len() == 2 {
        f["plane"] = mid_cache(&taken);
    }
    Ok(Start { feature: f, need })
}

/// Has the datum plane `f` on a curved face touch it where it was clicked.
pub fn touch(f: &mut Value, curved: bool) {
    if curved && f["type"] == "datumPlane" && f["face"].is_object() {
        f["tangent"] = json!(true);
    }
}

/// Whether `field` of `f` is a reference its datum follows.
pub fn follows(f: &Value, field: &str) -> bool {
    match f.get("type").and_then(Value::as_str) {
        Some("datumPlane") => field.starts_with("through."),
        Some("datumAxis") => field.starts_with("through.") || field == AXIS_EDGE.field,
        _ => false,
    }
}

fn kind(f: &Value) -> &str {
    f["through"]["kind"].as_str().unwrap_or("axisEdge")
}

/// Why `pick` cannot fill `t`, going by the pick alone.
pub fn takes(f: &Value, t: &Target, pick: &Pick) -> Result<(), &'static str> {
    let fits = match t.kind {
        PickKind::Plane => matches!(pick, Pick::Face { .. } | Pick::Plane { .. }),
        kind => pick.kind() == kind,
    };
    let bent = matches!(pick, Pick::Edge { dir: None, .. });
    match kind(f) {
        _ if !fits => Err(ask(f, t).unwrap_or("tool.place.cannotPick")),
        "angle" if bent => Err("tool.datum.angleHingeStraight"),
        "axisEdge" if bent => Err("tool.datum.axisNotStraight"),
        "twoEdges" if bent => Err("tool.datum.edgesStraight"),
        _ => Ok(()),
    }
}

pub fn entry(t: &Target, pick: &Pick) -> Value {
    match (t.kind, pick) {
        (_, Pick::Plane { id }) => json!({"plane": id}),
        (PickKind::Plane, _) => json!({"face": pick.selector()}),
        _ => pick.selector().unwrap_or_default(),
    }
}

/// Where the datum lies until the engine placed it.
pub fn cache(f: &mut Value, t: &Target, pick: &Pick) {
    match pick {
        _ if *t == AXIS_EDGE => {
            if let Some(line) = build::edge_axis(pick) {
                f["origin"] = line["origin"].clone();
                f["dir"] = line["dir"].clone();
            }
        }
        Pick::Face { point, .. } if *t == ROUND => f["origin"] = json!(super::starters::round(*point)),
        _ => {}
    }
}

/// What the tool asks for while `t` waits.
pub fn ask(f: &Value, t: &Target) -> Option<&'static str> {
    Some(match (kind(f), t.field) {
        ("mid", "through.a") => "tool.datum.midFirst",
        ("mid", _) => "tool.datum.midSecond",
        ("twoEdges", "through.a") => "tool.datum.edgeFirst",
        ("twoEdges", _) => "tool.datum.edgeSecond",
        ("normalToEdge", _) => "tool.datum.normalEdge",
        ("angle", "through.edge") => "tool.datum.angleHinge",
        ("angle", _) => "tool.datum.angleFrom",
        ("cylinder", _) => "tool.datum.cylinder",
        ("planes", "through.a") => "tool.datum.planesFirst",
        ("planes", _) => "tool.datum.planesSecond",
        ("axisEdge", _) => "tool.datum.axisEdge",
        _ => return None,
    })
}

/// What to say when the same plane or edge is picked a second time.
pub fn twice(f: &Value) -> &'static str {
    match kind(f) {
        "twoEdges" => "tool.datum.edgesInLine",
        "planes" => "tool.datum.planesRefused",
        _ => "tool.datum.midNone",
    }
}

/// The reference taken last before `armed`, which Esc gives back.
pub fn before(doc: &Doc, id: &str, need: &[Target], armed: &Target) -> Option<Target> {
    let f = super::feature(doc, id).filter(|f| follows(f, armed.field))?;
    let at = need.iter().position(|t| t.field == armed.field)?;
    need[..at].iter().rev().find(|t| !empty(f, t.field)).copied()
}

/// A reference as it lies in the model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lies {
    /// A point on a plane and its unit normal.
    Plane(DVec3, DVec3),
    /// An edge's middle and its direction there, also the axis of a round face.
    Line(DVec3, DVec3),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Made {
    Plane(DVec3, DVec3),
    Axis(DVec3, DVec3),
}

const LEVEL: f64 = 1e-6;
/// From here on the engine's `mid` in features/datum_refs.rs takes two planes as parallel.
const PARALLEL: f64 = 0.999_999_6;
/// How far apart two edges of one plane may measure, as a share of their distance, and how far one may lean out of it.
/// The view keeps them as f32.
const APART: f64 = 1e-4;

/// Where the datum `f` lies on its references, or why they give none.
pub fn made(f: &Value, on: &[Lies]) -> Result<Made, &'static str> {
    match (kind(f), on) {
        ("mid", [Lies::Plane(oa, na), Lies::Plane(ob, nb)]) => mid((*oa, *na), (*ob, *nb)).ok_or("tool.datum.midNone"),
        ("twoEdges", [Lies::Line(a, da), Lies::Line(b, db)]) => {
            let (n, gap) = (da.cross(*db), *b - *a);
            let parallel = n.length() < LEVEL.sqrt();
            let n = if parallel { da.cross(gap).normalize_or_zero() } else { n.normalize() };
            if n == DVec3::ZERO || parallel && da.cross(gap).length() <= APART * (1.0 + gap.length()) {
                return Err("tool.datum.edgesInLine");
            }
            match gap.dot(n).abs() > APART * (1.0 + gap.length()) || db.dot(n).abs() > APART {
                true => Err("tool.datum.edgesApart"),
                false => Ok(Made::Plane(*a, n)),
            }
        }
        ("normalToEdge", [Lies::Line(at, dir)]) => Ok(Made::Plane(*at, *dir)),
        ("angle", [Lies::Line(at, dir), Lies::Plane(_, n)]) => {
            let square = (*n - *dir * dir.dot(*n)).try_normalize().filter(|_| dir.dot(*n).abs() < 1.0 - LEVEL);
            let angle = f["angle"].as_f64().unwrap_or(0.0).to_radians();
            let turned = square.map(|s| DQuat::from_axis_angle(*dir, angle) * s);
            turned.map(|n| Made::Plane(*at, n)).ok_or("tool.datum.angleSquare")
        }
        ("cylinder" | "axisEdge", [Lies::Line(at, dir)]) => Ok(Made::Axis(*at, *dir)),
        ("planes", [Lies::Plane(oa, na), Lies::Plane(ob, nb)]) => {
            let u = na.cross(*nb);
            if u.length() < LEVEL.sqrt() {
                return Err("tool.datum.planesRefused");
            }
            let at = (nb.cross(u) * na.dot(*oa) + u.cross(*na) * nb.dot(*ob)) / u.length_squared();
            Ok(Made::Axis(at, u.normalize()))
        }
        _ => Err("tool.place.cannotPick"),
    }
}

fn mid((oa, na): (DVec3, DVec3), (ob, nb): (DVec3, DVec3)) -> Option<Made> {
    if na.dot(nb).abs() >= PARALLEL {
        return Some(Made::Plane(oa + na * (na.dot(ob - oa) / 2.0), na));
    }
    let n = (na - nb).try_normalize()?;
    let in_a = (nb - na * nb.dot(na)).try_normalize()?;
    Some(Made::Plane(oa + in_a * (nb.dot(ob - oa) / nb.dot(in_a)), n))
}

/// Writes where the datum lies, which it keeps should a reference be lost.
pub fn keep(f: &mut Value, made: Made) {
    match made {
        Made::Plane(at, n) => f["plane"] = spec(at, n),
        Made::Axis(at, dir) => {
            f["origin"] = json!(super::starters::round(at.as_vec3().to_array()));
            f["dir"] = json!(super::starters::round(dir.as_vec3().to_array()));
        }
    }
}

pub fn spec(at: DVec3, n: DVec3) -> Value {
    plane_def(at.as_vec3().to_array(), n.as_vec3().to_array())
}
