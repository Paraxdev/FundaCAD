//! What each tool makes, featureStarters.ts with FundaCAD 1's defaults. A tool whose references are several kinds at
//! once (a midplane's two planes, an angled plane's edge and face) reads them from the selection.

pub(super) mod face_text;
mod modify;
pub mod thread;
pub mod whole;

pub use modify::fit::{fit, sources_extent, Fitted};
pub use modify::keys::{press, replace};
pub use modify::place::{offer, place, places, MIRROR_BODIES, PLANE as PLANE_PICK};
pub use modify::pull_axis;

use serde_json::{json, Value};

use super::{bodies, build, Doc, Start, Target, Tool};
use crate::i18n;
use crate::selection::{Pick, PickKind, Selection};

const fn t(id: &'static str, label: &'static str, start: fn(&Doc, &Selection) -> Result<Start, String>) -> Tool {
    Tool { id, label, start }
}

/// A point a datum goes through, and the model reference it follows, None for a baked place.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub at: glam::Vec3,
    pub by: Option<Value>,
}

/// An edge end or middle as a PointAt, `point` telling the end again should the edge come back reversed.
pub fn edge_at(edge: Value, end: &str, point: [f32; 3]) -> Value {
    json!({"edge": edge, "end": end, "point": round(point)})
}

/// The plane through three points, None when they are in a line.
pub fn points_plane([a, b, c]: [glam::Vec3; 3]) -> Option<Value> {
    let (u, v) = (b - a, c - a);
    let n = u.cross(v);
    if n.length() <= 1e-5 * u.length() * v.length() {
        return None;
    }
    let n = n.normalize();
    Some(plane_def((n * n.dot(a)).to_array(), n.to_array()))
}

/// How many points `id` asks for with this selection, None when the selection already gives them.
pub fn points_needed(id: &str, s: &Selection) -> Option<usize> {
    let edges = s.of(PickKind::Edge).len();
    match id {
        "plane-points" => (edges < 3).then_some(3),
        "datum-axis" => (edges < 2).then_some(2),
        "datum-point" => s.picks.is_empty().then_some(1),
        _ => None,
    }
}

/// The Plane Through Points, Datum Axis or Datum Point on `spots`, a reference written only when each point has one.
pub fn from_points(id: &str, spots: &[Spot]) -> Result<Start, String> {
    let by: Option<Vec<Value>> = spots.iter().map(|s| s.by.clone()).collect();
    let feature = match (id, spots) {
        ("plane-points", [a, b, c]) => {
            let plane = points_plane([a.at, b.at, c.at]).ok_or_else(|| i18n::t("tool.datum.need.pointsInLine"))?;
            let mut f = json!({"type": "datumPlane", "plane": plane, "name": "Plane"});
            if let Some(points) = by {
                f["through"] = json!({"kind": "points", "points": points});
            }
            f
        }
        ("datum-axis", [a, b]) => {
            let (pa, pb) = (a.at.to_array(), b.at.to_array());
            let dir = [pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]];
            if dir.iter().all(|c| c.abs() < 1e-6) {
                return Err(i18n::t("tool.datum.need.differentSpots"));
            }
            let mut f = json!({"type": "datumAxis", "origin": round(pa), "dir": round(dir), "name": "Axis"});
            if let Some([a, b]) = by.as_deref() {
                f["through"] = json!({"kind": "points", "a": a, "b": b});
            }
            f
        }
        ("datum-point", [p]) => {
            let mut f = json!({"type": "datumPoint", "point": round(p.at.to_array()), "name": "Point"});
            if let Some(at) = &p.by {
                f["at"] = at.clone();
            }
            f
        }
        _ => return Err(format!("{id} takes no points")),
    };
    Ok(Start { feature, need: Vec::new() })
}

fn picked_spots(picks: &[&Pick]) -> Vec<Spot> {
    let spot_of = |p: &&Pick| Spot { at: spot(p).into(), by: point_refs(&[p]).pop() };
    picks.iter().map(spot_of).collect()
}

pub const TOOLS: &[Tool] = &[
    t("primitive", "feature.box", |_, _| plain(json!({"type": "box", "length": 20, "width": 20, "height": 20}))),
    t("primitive-box", "feature.box", |_, _| plain(json!({"type": "box", "length": 20, "width": 20, "height": 20}))),
    t("primitive-cylinder", "feature.cylinder", |_, _| plain(json!({"type": "cylinder", "radius": 10, "height": 20}))),
    t("primitive-sphere", "feature.sphere", |_, _| plain(json!({"type": "sphere", "radius": 10}))),
    t("primitive-cone", "feature.cone", |_, _| {
        plain(json!({"type": "cone", "bottomRadius": 10, "topRadius": 0, "height": 20}))
    }),
    t("primitive-torus", "feature.torus", |_, _| plain(json!({"type": "torus", "majorRadius": 15, "minorRadius": 5}))),
    t("boolean-union", "tool.union", |_, s| boolean("union", s)),
    t("boolean-subtract", "tool.subtract", |_, s| boolean("subtract", s)),
    t("boolean-intersect", "tool.intersect", |_, s| boolean("intersect", s)),
    t("fillet", "tool.fillet", |_, s| edged(json!({"type": "fillet", "radius": 2}), s)),
    t("chamfer", "tool.chamfer", |_, s| edged(json!({"type": "chamfer", "distance": 1}), s)),
    t("shell", "tool.shell", |_, s| {
        let faces = selectors(s, PickKind::Face);
        let need = vec![Target { field: "faces", kind: PickKind::Face, many: true }];
        Ok(Start { feature: json!({"type": "shell", "thickness": 2, "faces": faces}), need })
    }),
    t("draft", "tool.draft", modify::draft),
    t("thread", "tool.thread", thread::start),
    t("text-on-face", "tool.textOnFace", face_text::start),
    t("emboss", "tool.emboss", face_text::emboss),
    t("simplify-mesh", "tool.simplifyMesh", whole::simplify_mesh),
    t("clean-up", "tool.cleanUp", whole::clean_up),
    t("offset-face", "tool.offsetFace", modify::offset_face),
    t("fill-surface", "tool.fillSurface", |_, s| {
        let edges = s.of(PickKind::Edge);
        if edges.windows(2).any(|pair| pair[0].body() != pair[1].body()) {
            return Err(i18n::t("tool.fillSurface.oneBody"));
        }
        edged(json!({"type": "fillSurface"}), s)
    }),
    t("thicken", "tool.thicken", modify::thicken),
    t("split", "tool.splitBody", modify::split),
    t("separate", "tool.separate", modify::separate),
    t("pattern-linear", "tool.linearPattern", modify::pattern_linear),
    t("pattern-circular", "tool.circularPattern", modify::pattern_circular),
    t("pattern-path", "tool.pathPattern", crate::tools::along::start),
    t("pattern-rect", "tool.rectPattern", modify::pattern_rect),
    t("mirror", "tool.mirror", modify::mirror),
    t("move", "tool.move", modify::move_bodies),
    t("joint", "tool.joint", crate::tools::joint::start),
    t("mechanism", "tool.mechanism", crate::tools::mechanism::start),
    t("freeform", "tool.freeform", crate::tools::freeform::start),
    t("scale", "tool.scale", modify::scale),
    t("extrude", "tool.extrude", build::extrude),
    t("presspull", "tool.pressPull", build::press_pull),
    t("revolve", "tool.revolve", build::revolve),
    t("loft", "tool.loft", build::loft),
    t("sweep", "tool.sweep", build::sweep),
    t("pipe", "tool.pipe", super::pipe::start),
    t("curve", "tool.curve", super::curve::start),
    t("curve-cross", "tool.curveCross", super::curve::cross),
    t("curve-bridge", "tool.curveBridge", super::curve::bridge),
    t("rib", "tool.rib", super::rib::rib),
    t("web", "tool.web", super::rib::web),
    t("hole", "tool.hole", build::hole),
    t("offset-plane", "tool.offsetPlane", |_, s| datum_plane(s, 10.0, "Offset plane")),
    t("datum-plane", "tool.datumPlane", |_, s| datum_plane(s, 0.0, "Plane")),
    t("midplane", "tool.midplane", |_, s| {
        let [a, b] = two(plane_refs(s), &i18n::t("tool.datum.need.midplane"))?;
        let at = mid_cache(&plane_picks(s));
        Ok(Start {
            feature: json!({"type": "datumPlane", "plane": at, "name": "Midplane", "through": {"kind": "mid", "a": a, "b": b}}),
            need: Vec::new(),
        })
    }),
    t("plane-normal-edge", "tool.normalToEdge", |_, s| {
        let [edge] = one(selectors(s, PickKind::Edge), &i18n::t("tool.datum.need.normalToEdge"))?;
        Ok(Start {
            feature: json!({"type": "datumPlane", "plane": "XY", "name": "Normal plane", "t": 0.5,
                "through": {"kind": "normalToEdge", "edge": edge}}),
            need: Vec::new(),
        })
    }),
    t("plane-two-edges", "tool.planeTwoEdges", |_, s| {
        let [a, b] = two(selectors(s, PickKind::Edge), &i18n::t("tool.datum.need.twoEdges"))?;
        Ok(Start {
            feature: json!({"type": "datumPlane", "plane": "XY", "name": "Plane", "through": {"kind": "twoEdges", "a": a, "b": b}}),
            need: Vec::new(),
        })
    }),
    t("plane-angle", "tool.planeAtAngle", |_, s| {
        let words = &i18n::t("tool.datum.need.angle");
        let [edge] = one(selectors(s, PickKind::Edge), words)?;
        let [from] = one(plane_refs(s), words)?;
        Ok(Start {
            feature: json!({"type": "datumPlane", "plane": "XY", "name": "Angled plane", "angle": 45,
                "through": {"kind": "angle", "edge": edge, "from": from}}),
            need: Vec::new(),
        })
    }),
    t("plane-points", "tool.planePoints", |_, s| {
        // The engine takes a face's centre, not the spot clicked, so only edge middles can be checked for a line.
        let edges: Vec<&Pick> = s.of(PickKind::Edge).into_iter().take(3).collect();
        if edges.len() < 3 {
            return Err(i18n::t("tool.datum.need.pointEdges"));
        }
        from_points("plane-points", &picked_spots(&edges))
    }),
    t("datum-point", "tool.datumPoint", |_, s| {
        let spot = match s.picks.first() {
            Some(p @ Pick::Face { point, .. }) => Spot { at: (*point).into(), by: Some(json!({"face": p.selector()})) },
            Some(p @ Pick::Edge { mid, .. }) => {
                Spot { at: (*mid).into(), by: Some(json!({"edge": p.selector(), "t": 0.5})) }
            }
            _ => Spot { at: glam::Vec3::ZERO, by: None },
        };
        from_points("datum-point", &[spot])
    }),
    t("datum-axis", "tool.datumAxis", |_, s| {
        // The engine takes a face's centre, not the spot clicked, as for Plane Through Points.
        let on: Vec<&Pick> = s.of(PickKind::Edge).into_iter().take(2).collect();
        if on.len() < 2 {
            return Err(i18n::t("tool.datum.need.axisEdges"));
        }
        from_points("datum-axis", &picked_spots(&on))
    }),
    t("datum-axis-edge", "tool.axisOnEdge", |_, s| {
        let words = &i18n::t("tool.datum.need.axisEdge");
        let [edge] = one(selectors(s, PickKind::Edge), words)?;
        let line = s.of(PickKind::Edge).first().and_then(|p| build::edge_axis(p)).ok_or(words)?;
        Ok(Start {
            feature: json!({"type": "datumAxis", "origin": line["origin"], "dir": line["dir"], "axisEdge": edge, "name": "Axis"}),
            need: Vec::new(),
        })
    }),
    t("axis-cylinder", "tool.axisOfCylinder", |_, s| {
        let [face] = one(selectors(s, PickKind::Face), &i18n::t("tool.datum.need.cylinder"))?;
        let at = s.of(PickKind::Face).first().map_or([0.0; 3], |p| spot(p));
        Ok(Start {
            feature: json!({"type": "datumAxis", "origin": round(at), "dir": [0, 0, 1], "name": "Axis",
                "through": {"kind": "cylinder", "face": face}}),
            need: Vec::new(),
        })
    }),
    t("axis-planes", "tool.axisTwoPlanes", |_, s| {
        let [a, b] = two(plane_refs(s), &i18n::t("tool.datum.need.planes"))?;
        Ok(Start {
            feature: json!({"type": "datumAxis", "origin": [0, 0, 0], "dir": [0, 0, 1], "name": "Axis",
                "through": {"kind": "planes", "a": a, "b": b}}),
            need: Vec::new(),
        })
    }),
];

pub fn tool(id: &str) -> Option<&'static Tool> {
    TOOLS.iter().find(|t| t.id == id)
}

fn plain(feature: Value) -> Result<Start, String> {
    Ok(Start { feature, need: Vec::new() })
}

fn round(v: [f32; 3]) -> [f64; 3] {
    v.map(|c| ((c as f64) * 1e4).round() / 1e4 + 0.0)
}

fn spot(p: &Pick) -> [f32; 3] {
    match p {
        Pick::Face { point, .. } => *point,
        Pick::Edge { mid, .. } => *mid,
        _ => [0.0; 3],
    }
}

fn selectors(s: &Selection, kind: PickKind) -> Vec<Value> {
    s.of(kind).into_iter().filter_map(Pick::selector).collect()
}

/// The selection as planes a datum is built from: faces by selector, world and datum planes by name.
fn plane_picks(s: &Selection) -> Vec<&Pick> {
    s.picks.iter().filter(|p| matches!(p, Pick::Face { .. } | Pick::Plane { .. })).collect()
}

fn plane_refs(s: &Selection) -> Vec<Value> {
    plane_picks(s)
        .into_iter()
        .filter_map(|p| match p {
            Pick::Face { .. } => Some(json!({"face": p.selector()})),
            Pick::Plane { id } => Some(json!({"plane": id})),
            _ => None,
        })
        .collect()
}

fn point_refs(picks: &[&Pick]) -> Vec<Value> {
    picks
        .iter()
        .copied()
        .filter_map(|p| match p {
            Pick::Face { .. } => Some(json!({"face": p.selector()})),
            Pick::Edge { .. } => Some(json!({"edge": p.selector(), "t": 0.5})),
            _ => None,
        })
        .collect()
}

fn one(v: Vec<Value>, words: &str) -> Result<[Value; 1], String> {
    <[Value; 1]>::try_from(v).map_err(|_| words.to_string())
}

fn two(mut v: Vec<Value>, words: &str) -> Result<[Value; 2], String> {
    if v.len() < 2 {
        return Err(words.to_string());
    }
    v.truncate(2);
    <[Value; 2]>::try_from(v).map_err(|_| words.to_string())
}

/// The plane halfway between the two picks the feature refers to, the cache the engine replaces with the real one.
/// "XY" while one of them is a datum plane, whose place is not known here.
fn mid_cache(refs: &[&Pick]) -> Value {
    let planes: Option<Vec<_>> = refs.iter().take(2).map(|p| ref_plane(p)).collect();
    match planes.as_deref() {
        Some([(a, n), (b, _)]) => plane_def([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0], *n),
        _ => json!("XY"),
    }
}

fn ref_plane(p: &Pick) -> Option<([f32; 3], [f32; 3])> {
    match p {
        Pick::Face { point, normal, .. } => Some((*point, *normal)),
        Pick::Plane { id } => match id.as_str() {
            "XY" => Some(([0.; 3], [0., 0., 1.])),
            "XZ" => Some(([0.; 3], [0., -1., 0.])),
            "YZ" => Some(([0.; 3], [1., 0., 0.])),
            _ => None,
        },
        _ => None,
    }
}

/// The x direction of a face or plane with the unit normal `n`: level, or world X on a level face.
pub fn face_x(n: glam::DVec3) -> glam::DVec3 {
    if n.z.abs() < 0.9 { glam::DVec3::Z.cross(n) } else { glam::DVec3::X - n * n.x }.normalize()
}

/// `{origin, normal, xdir}` with an x direction square to the normal.
pub(super) fn plane_def(origin: [f32; 3], normal: [f32; 3]) -> Value {
    let n = glam::Vec3::from(normal).normalize_or(glam::Vec3::Z);
    let x = face_x(n.as_dvec3()).as_vec3();
    json!({"origin": round(origin), "normal": round(n.to_array()), "xdir": round(x.to_array())})
}

fn datum_plane(s: &Selection, offset: f64, name: &str) -> Result<Start, String> {
    let mut f = json!({"type": "datumPlane", "plane": "XY", "offset": offset, "name": name});
    match s.picks.first() {
        Some(p @ Pick::Face { point, normal, .. }) => {
            f["plane"] = plane_def(*point, *normal);
            f["face"] = p.selector().unwrap_or_default();
            f["at"] = json!(round(*point));
        }
        Some(Pick::Plane { id }) if ["XY", "XZ", "YZ"].contains(&id.as_str()) => f["plane"] = json!(id),
        Some(Pick::Plane { id }) => f["planeId"] = json!(id),
        _ => {
            f.as_object_mut().expect("an object").remove("plane");
            return Ok(Start { feature: f, need: vec![build::PLANE] });
        }
    }
    Ok(Start { feature: f, need: Vec::new() })
}

fn edged(mut f: Value, s: &Selection) -> Result<Start, String> {
    let edges = selectors(s, PickKind::Edge);
    f["edges"] = Value::Array(edges);
    Ok(Start { feature: f, need: vec![build::EDGES] })
}

/// The first body picked is kept, the rest are used, as FundaCAD 1's boolean starters.
fn boolean(op: &str, s: &Selection) -> Result<Start, String> {
    let picked = bodies(s);
    let mut f = json!({"type": "boolean", "operation": op, "tools": []});
    if let Some((target, rest)) = picked.split_first() {
        f["target"] = json!(target);
        f["tools"] = json!(rest);
    }
    let need = vec![
        Target { field: "target", kind: PickKind::Body, many: false },
        Target { field: "tools", kind: PickKind::Body, many: true },
    ];
    Ok(Start { feature: f, need })
}
