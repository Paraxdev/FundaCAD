//! The tools that build solids, FundaCAD 1's extrudeTool, revolve, loft, sweep and holeTool starters: what each makes
//! from the selection, and what a click on a sketch area or a face spot stores in them.

#[cfg(test)]
#[path = "build_tools_tests.rs"]
mod tests;

use serde_json::{json, Value};

use super::{entries, feature, Doc, Start, Target};
use crate::i18n::t;
use crate::selection::{Pick, PickKind, Selection};

/// A single click names the sketch and optionally narrows it to the area under the pointer.
pub const EMBOSS_PROFILE: Target = Target { field: "sketch", kind: PickKind::Area, many: false };
pub const EDGES: Target = Target { field: "edges", kind: PickKind::Edge, many: true };
const REGIONS: Target = Target { field: "regions", kind: PickKind::Area, many: true };
/// A datum plane's plane, which a click on a face or on a drawn plane fills.
pub const PLANE: Target = Target { field: "plane", kind: PickKind::Face, many: false };
pub const UP_TO: Target = Target { field: "upTo", kind: PickKind::Face, many: false };

/// The features that make no solid of their own.
const NO_SOLID: &[&str] =
    &["sketch", "datumPlane", "datumAxis", "datumPoint", "curve", "parameter", "group", "fillSurface"];

/// "new" while nothing before the marker makes a solid, else "join", as FundaCAD 1's plannedOperation with no body.
pub fn operation(doc: &Doc) -> &'static str {
    let features = doc.get("features").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    let end = doc.get("rollback").and_then(Value::as_u64).map_or(features.len(), |r| (r as usize).min(features.len()));
    let solid = features[..end].iter().any(|f| {
        let ty = f.get("type").and_then(Value::as_str).unwrap_or("");
        let id = f.get("id").and_then(Value::as_str).unwrap_or("");
        !ty.is_empty() && !NO_SOLID.contains(&ty) && !crate::items::suppressed(doc, id)
    });
    if solid {
        "join"
    } else {
        "new"
    }
}

pub(super) fn picked_sketch(s: &Selection) -> Option<&str> {
    s.picks.iter().find_map(|p| match p {
        Pick::Sketch { feature } => Some(feature.as_str()),
        _ => None,
    })
}

/// The areas picked, all of the first sketch picked.
pub(super) fn picked_areas(s: &Selection) -> Option<(String, Vec<Value>)> {
    let sketch = s.picks.iter().find_map(|p| match p {
        Pick::Area { sketch, .. } => Some(sketch.clone()),
        _ => None,
    })?;
    let points = s
        .picks
        .iter()
        .filter_map(|p| match p {
            Pick::Area { sketch: k, point } if *k == sketch => Some(json!(point)),
            _ => None,
        })
        .collect();
    Some((sketch, points))
}

/// The curves a thin wall can follow, FundaCAD 1's WALL_CURVES.
const WALL_CURVES: &[&str] = &["line", "arc", "circle", "rectangle", "polygon", "slot", "projected"];

/// FundaCAD 1's thinExtrudeOf: a wall 2 mm thick along every curve of a sketch with no closed area.
fn thin_wall(doc: &Doc, sketch: &str) -> Option<Value> {
    let curves: Vec<&str> = feature(doc, sketch)?
        .get("entities")?
        .as_array()?
        .iter()
        .filter(|e| e.get("type").and_then(Value::as_str).is_some_and(|t| WALL_CURVES.contains(&t)))
        .filter(|e| e.get("construction") != Some(&Value::Bool(true)))
        .filter_map(|e| e.get("id").and_then(Value::as_str).filter(|id| !id.is_empty()))
        .collect();
    (!curves.is_empty()).then(|| {
        json!({"type": "extrude", "sketch": sketch, "distance": 10, "operation": "new", "thin": true, "curves": curves,
            "thickness": 2, "side": "center"})
    })
}

/// extrudeTool.ts drawsAsCut: a new extrude that would join cuts while its depth is under zero, until the user picks
/// an operation.
#[derive(Clone, Debug, PartialEq)]
pub struct SignedOp {
    pub feature: String,
}

impl SignedOp {
    /// For a run that added `id`, a join extrude, to `before`.
    pub fn for_run(before: &Doc, after: &Doc, id: &str) -> Option<Self> {
        let f = feature(after, id)?;
        let s = |k: &str| f.get(k).and_then(Value::as_str);
        let fresh = feature(before, id).is_none();
        (fresh && s("type") == Some("extrude") && s("operation") == Some("join"))
            .then(|| SignedOp { feature: id.to_owned() })
    }

    pub fn apply(&self, doc: &mut Doc) {
        let Ok(f) = super::feature_mut(doc, &self.feature) else { return };
        let Some(d) = f.get("distance").and_then(Value::as_f64) else { return };
        f.insert("operation".into(), json!(if d < 0.0 { "cut" } else { "join" }));
    }
}

/// Extrude on a sketch or its areas, a thin wall on a sketch with no closed area, Press/Pull on a face, else an
/// extrude that waits for areas, refused when no sketch has one.
pub fn extrude(doc: &Doc, s: &Selection) -> Result<Start, String> {
    if !s.of(PickKind::Face).is_empty() {
        return press_pull(doc, s);
    }
    let mut f = json!({"type": "extrude", "distance": 0, "operation": operation(doc), "regions": []});
    if let Some((sketch, regions)) = picked_areas(s) {
        f["sketch"] = json!(sketch);
        f["regions"] = json!(regions);
    } else if let Some(sketch) = picked_sketch(s) {
        if crate::sketch::Editor::open(doc, sketch).is_some_and(|e| e.regions().is_empty()) {
            let wall = thin_wall(doc, sketch).ok_or_else(|| t("tool.build.noCurve"))?;
            return Ok(Start { feature: wall, need: Vec::new() });
        }
        f["sketch"] = json!(sketch);
        f.as_object_mut().expect("an object").remove("regions");
        return Ok(Start { feature: f, need: Vec::new() });
    } else if crate::sketch::areas::shown(doc, true, None).iter().all(|k| k.areas.is_empty()) {
        return Err(t("tool.build.needProfile"));
    }
    Ok(Start { feature: f, need: vec![REGIONS] })
}

pub fn press_pull(_: &Doc, s: &Selection) -> Result<Start, String> {
    let need = vec![Target { field: "face", kind: PickKind::Face, many: false }];
    let mut f = json!({"type": "press-pull", "distance": 0, "mode": "auto"});
    let faces = s.of(PickKind::Face);
    if let Some(first) = faces.first() {
        let mut pushed: Vec<Value> =
            faces.iter().filter(|p| p.body() == first.body()).filter_map(|p| p.selector()).collect();
        f["face"] = if pushed.len() == 1 { pushed.remove(0) } else { json!(pushed) };
        f["body"] = json!(first.body());
    }
    Ok(Start { feature: f, need })
}

/// Whether a Press/Pull started on `s` leaves faces out, one push moving faces of one body.
pub fn leaves_faces_out(s: &Selection) -> bool {
    let faces = s.of(PickKind::Face);
    faces.iter().any(|p| p.body() != faces[0].body())
}

/// The sketch's first construction line as a revolve axis in world mm, else the sketch's own Y axis, as Finish &
/// Revolve turns.
pub fn sketch_axis(doc: &Doc, sketch: &str) -> Option<Value> {
    let e = crate::sketch::Editor::open(doc, sketch)?;
    let line = e.solved.entities.iter().filter(|x| e.is_construction(x.id())).find_map(|x| x.as_line_seg());
    let line = line.map(|(a, b)| (glam::DVec2::new(a.x, a.y), glam::DVec2::new(b.x, b.y)));
    let (a, b) = line.filter(|(a, b)| a.distance(*b) > 1e-9).unwrap_or((glam::DVec2::ZERO, glam::DVec2::Y));
    let (o, t) = (e.plane.to_3d(a), e.plane.to_3d(b));
    let r = |v: glam::DVec3| [v.x, v.y, v.z].map(|c| (c * 1e4).round() / 1e4 + 0.0);
    Some(json!({"origin": r(o), "dir": r(t - o)}))
}

/// The stop face target T arms on a running Press/Pull, as pressPullTool.ts beginStopPick. A push along a hole's
/// axis or a round face being resized has no face to stop at.
pub fn stop_pick(f: &Value, key: &str, round: bool) -> Option<Target> {
    let pushing = f.get("face").is_some_and(|v| !v.is_null() && v.as_array().is_none_or(|a| !a.is_empty()));
    let along_axis = f.get("direction").and_then(Value::as_str) == Some("axis");
    (key == "t" && !round && f.get("type").and_then(Value::as_str) == Some("press-pull") && pushing && !along_axis)
        .then_some(UP_TO)
}

/// Revolve about the sketch's construction line or its Y axis, or the straight edge picked with it.
pub fn revolve(doc: &Doc, s: &Selection) -> Result<Start, String> {
    let mut f = json!({"type": "revolve", "axis": "Z", "angle": 360, "operation": operation(doc), "regions": []});
    let mut need = vec![REGIONS];
    if let Some((sketch, regions)) = picked_areas(s) {
        f["sketch"] = json!(sketch);
        f["regions"] = json!(regions);
    } else if let Some(sketch) = picked_sketch(s) {
        f["sketch"] = json!(sketch);
        f.as_object_mut().expect("an object").remove("regions");
        need.clear();
    }
    if let Some(axis) = f.get("sketch").and_then(Value::as_str).and_then(|k| sketch_axis(doc, k)) {
        f["axis"] = axis;
    }
    if let Some(p) = s.of(PickKind::Edge).first().copied() {
        f["axis"] = edge_axis(p).ok_or_else(|| t(STRAIGHT))?;
        f["axisEdge"] = p.selector().unwrap_or_default();
    }
    Ok(Start { feature: f, need })
}

pub const STRAIGHT: &str = "tool.build.straightAxis";

/// A straight edge as an `{origin, dir}` line, which the engine keeps as the axis an `axisEdge` caches.
pub fn edge_axis(p: &Pick) -> Option<Value> {
    match p {
        Pick::Edge { mid, dir: Some(dir), .. } => Some(json!({"origin": round(*mid), "dir": round(*dir)})),
        _ => None,
    }
}

pub fn loft(_: &Doc, s: &Selection) -> Result<Start, String> {
    let mut profiles: Vec<Value> = Vec::new();
    for p in &s.picks {
        if let Pick::Area { sketch, point } = p {
            if !profiles.iter().any(|q| q["sketch"] == json!(sketch)) {
                profiles.push(json!({"sketch": sketch, "region": point}));
            }
        }
    }
    let need = vec![PROFILES];
    Ok(Start { feature: json!({"type": "loft", "profiles": profiles, "operation": "new"}), need })
}

pub const PROFILES: Target = Target { field: "profiles", kind: PickKind::Area, many: true };
pub const PROFILE: Target = Target { field: "profile", kind: PickKind::Area, many: false };
pub const PATH: Target = Target { field: "path", kind: PickKind::Sketch, many: false };

/// The sketches and curves a feature could follow, as FC1 sweepFrom: every one before the marker but `profile`, the
/// hidden ones too when `all`.
pub fn path_candidates(doc: &Doc, all: bool, profile: Option<&str>) -> Vec<String> {
    let curves = crate::items::reached(doc).iter().filter(|f| super::curve::is(f)).filter_map(|f| f["id"].as_str());
    let curves = curves
        .filter(|id| !crate::items::suppressed(doc, id) && (all || crate::items::plane_visible(doc, id)))
        .map(str::to_string);
    crate::sketch::areas::shown_editors(doc, all, profile).map(|e| e.feature).chain(curves).collect()
}

/// FC1 sweepFrom: no other sketch refuses the profile, a lone one is the path, several leave the path to pick.
fn sweep_path(doc: &Doc, profile: &str) -> Result<Option<String>, String> {
    match path_candidates(doc, true, Some(profile)).as_slice() {
        [] => Err(t("tool.sweep.needPath")),
        [only] => Ok(Some(only.clone())),
        _ => Ok(None),
    }
}

/// FC1 startSweep: the picked profile, else the only one shown, else a pick in the view, then the path.
pub fn sweep(doc: &Doc, s: &Selection) -> Result<Start, String> {
    let mut f = json!({"type": "sweep", "operation": "new"});
    let mut sketches = s.picks.iter().filter_map(|p| match p {
        Pick::Sketch { feature } => Some((feature.as_str(), None)),
        Pick::Area { sketch, point } => Some((sketch.as_str(), Some(*point))),
        _ => None,
    });
    let profile = match sketches.next() {
        Some((id, region)) => Some((id.to_string(), region)),
        None => {
            let shown = crate::sketch::areas::shown(doc, false, None);
            let mut areas = shown.iter().flat_map(|k| &k.areas);
            match (areas.next(), areas.next()) {
                (None, _) => return Err(t("tool.sweep.needProfile")),
                (Some(a), None) => Some((a.sketch.clone(), Some(a.point))),
                _ => None,
            }
        }
    };
    if let Some((profile, region)) = profile {
        let path = match sketches.find(|(k, _)| *k != profile) {
            Some((k, _)) => Some(k.to_string()),
            None => sweep_path(doc, &profile)?,
        };
        f["profile"] = json!(profile);
        if let Some(point) = region {
            f["region"] = json!(point);
        }
        if let Some(path) = path {
            f["path"] = json!(path);
        }
    }
    Ok(Start { feature: f, need: vec![PROFILE, PATH] })
}

/// Guidance for the target currently being picked.
pub fn pick_prompt(f: &Value, arm: &Target) -> Option<String> {
    match (f.get("type").and_then(Value::as_str), arm.field) {
        (Some("fillSurface"), "edges") => {
            let n = match &f["edges"] {
                Value::Array(edges) => edges.len(),
                Value::Null => 0,
                _ => 1,
            };
            Some(crate::i18n::tr!("tool.fillSurface.pick", n = n))
        }
        (Some("fillSurface"), "touch" | "tangent" | "curvature") => Some(t("tool.fillSurface.pickOwn")),
        (Some("sweep"), "profile") => Some(t("tool.sweep.pickProfile")),
        (Some("sweep"), "path") => Some(t("tool.sweep.pickPath")),
        (Some("rib"), "sketch") => Some(t("tool.rib.pick")),
        (Some("hole"), "points") => Some(t("tool.hole.points")),
        (Some("curve"), "points") => {
            let touch = if crate::ui::touch_prompt() { "yes" } else { "no" };
            Some(crate::i18n::tr!("tool.curve.points", touch = touch))
        }
        (Some("curve"), "first") => Some(t("tool.curve.pickFirst")),
        (Some("curve"), "second") => Some(t("tool.curve.pickSecond")),
        (Some("curve"), "from") => Some(t("tool.curve.pickFrom")),
        (Some("curve"), "to") => Some(t("tool.curve.pickTo")),
        _ => None,
    }
}

/// FundaCAD 1's hole defaults: an M3 clearance hole through, one at each spot clicked on the face.
pub fn hole(_: &Doc, s: &Selection) -> Result<Start, String> {
    let mut f = json!({"type": "hole", "holeType": "simple", "standard": "clearance", "size": "M3", "fit": "normal",
        "extent": "through", "depth": 10, "points": []});
    if let Some(p @ Pick::Face { point, .. }) = s.of(PickKind::Face).first().copied() {
        f["face"] = p.selector().unwrap_or_default();
        f["points"] = json!([round(*point)]);
    }
    Ok(Start { feature: f, need: vec![HOLE_FACE, HOLE_POINTS] })
}

/// A point alone can resolve to a round wall after a flat cap moves.
pub fn track_hole_face(f: &mut Value, pick: &Pick) {
    let Pick::Face { normal, .. } = pick else { return };
    if f["type"] == "hole" && f["face"].is_object() {
        f["face"]["by"] = json!("tracked");
        f["face"]["normal"] = json!(round(*normal));
    }
}

const HOLE_FACE: Target = Target { field: "face", kind: PickKind::Face, many: false };
pub const HOLE_POINTS: Target = Target { field: "points", kind: PickKind::Point, many: true };

/// The tool a History step opens again: its title, what OK waits for and the pick it arms. None for a step without
/// one, or one the tool cannot hold, as FundaCAD 1's startEdit refuses them.
pub fn reopen(f: &Value) -> Option<(&'static str, Vec<Target>, Option<Target>)> {
    let has = |k: &str| f.get(k).is_some_and(|v| !v.is_null());
    let areas = || if has("regions") { vec![REGIONS] } else { Vec::new() };
    Some(match f.get("type").and_then(Value::as_str)? {
        "extrude" if f.get("distance").is_some_and(Value::is_number) => ("tool.extrude", areas(), None),
        "revolve" => ("tool.revolve", areas(), None),
        "emboss" => ("tool.emboss", vec![EMBOSS_PROFILE, super::starters::face_text::FACE], None),
        "fillSurface" => ("tool.fillSurface", vec![EDGES], Some(EDGES)),
        "hole" if has("face") && !has("sketch") => ("tool.hole", vec![HOLE_FACE, HOLE_POINTS], Some(HOLE_POINTS)),
        "pipe" => ("tool.pipe", Vec::new(), None),
        "curve" => match super::curve::kind(f) {
            "cross" => ("tool.curveCross", super::curve::needs(f), None),
            "bridge" => ("tool.curveBridge", super::curve::needs(f), None),
            _ => ("tool.curve", super::curve::needs(f), Some(super::curve::POINTS)),
        },
        "sweep" => ("tool.sweep", vec![PROFILE, PATH], None),
        // The whole sketch form of older documents has no areas to pick again, its value rows take it.
        "loft" if has("profiles") => ("tool.loft", vec![PROFILES], None),
        "split" => ("tool.splitBody", Vec::new(), None),
        "datumPlane" => ("tool.datumPlane", if has("through") { Vec::new() } else { vec![PLANE] }, None),
        _ => return None,
    })
}

/// The point of `held` nearest `at` within `reach`, which a click there drops, as FundaCAD 1's hole pointNear.
pub fn point_near(held: &[Value], at: [f32; 3], reach: f64) -> Option<Value> {
    let d = |e: &Value| {
        let p: Vec<f64> = e.as_array()?.iter().filter_map(Value::as_f64).collect();
        let [x, y, z] = <[f64; 3]>::try_from(p).ok()?;
        Some(((x - at[0] as f64).powi(2) + (y - at[1] as f64).powi(2) + (z - at[2] as f64).powi(2)).sqrt())
    };
    held.iter()
        .filter_map(|e| Some((d(e)?, e)))
        .filter(|(d, _)| *d <= reach)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, e)| e.clone())
}

pub fn round(v: [f32; 3]) -> [f64; 3] {
    v.map(|c| ((c as f64) * 1e4).round() / 1e4 + 0.0)
}

fn ty<'a>(doc: &'a Doc, id: &str) -> &'a str {
    feature(doc, id).and_then(|f| f.get("type")).and_then(Value::as_str).unwrap_or("")
}

fn set(doc: &mut Doc, id: &str, field: &str, value: Value) {
    if let Some(f) = doc
        .get_mut("features")
        .and_then(Value::as_array_mut)
        .and_then(|fs| fs.iter_mut().find(|f| f.get("id").and_then(Value::as_str) == Some(id)))
    {
        f[field] = value;
    }
}

/// What a click stores in `target` of feature `id`, from the value the pick gave: an area `{sketch, point}` becomes a
/// region point and names the sketch, a loft profile or a sweep's sketch; a spot on a face becomes its point. Writes
/// what the feature needs beside it, and says why a pick does not fit.
pub fn placed(doc: &mut Doc, id: &str, target: Target, value: Value) -> Result<Value, String> {
    if target == EMBOSS_PROFILE {
        if let Some(sketch) = value.as_str() {
            super::starters::face_text::closed(doc, sketch)?;
            let f = super::feature_mut(doc, id)?;
            f.remove("regions");
            f.remove("region");
            return Ok(value);
        }
        let sketch = value.get("sketch").and_then(Value::as_str).ok_or_else(|| t("tool.build.clickArea"))?;
        let point = value.get("point").ok_or_else(|| t("tool.build.clickArea"))?;
        let f = super::feature_mut(doc, id)?;
        f.remove("region");
        f.insert("regions".into(), json!([point]));
        return Ok(json!(sketch));
    }
    if ty(doc, id) == "datumPlane" && target.field == PLANE.field {
        return Ok(plane_placed(doc, id, value));
    }
    if ty(doc, id) == "joint" {
        return super::joint::side(doc, id, target.field, value);
    }
    if let Some(k) = crate::plugins::features::kind(ty(doc, id)) {
        k.placed(super::feature_mut(doc, id)?, target.field, &value).map_err(t)?;
    }
    match target.kind {
        PickKind::Point => return value.get("point").cloned().ok_or_else(|| t("tool.build.clickFace")),
        PickKind::Area => {}
        _ => {
            if ty(doc, id) == "hole" && target.field == "face" && entries(doc, id, "points").is_empty() {
                if let Some(p) = value.get("point").cloned() {
                    set(doc, id, "points", json!([p]));
                }
            }
            return Ok(value);
        }
    }
    let sketch = value.get("sketch").and_then(Value::as_str).ok_or_else(|| t("tool.build.clickArea"))?.to_string();
    let point = value.get("point").cloned().unwrap_or_default();
    match ty(doc, id).to_string().as_str() {
        "loft" => {
            if entries(doc, id, "profiles").iter().any(|p| p["sketch"] == json!(sketch)) {
                return Err(t("tool.build.oneProfileEach"));
            }
            Ok(json!({"sketch": sketch, "region": point}))
        }
        "sweep" => {
            if point.is_null() {
                return Err(t("tool.build.clickArea"));
            }
            let path = feature(doc, id).and_then(|f| f.get("path")).and_then(Value::as_str).map(str::to_string);
            if path.as_deref().is_none_or(|p| p == sketch) {
                let path = sweep_path(doc, &sketch)?;
                set(doc, id, "path", path.map_or(Value::Null, Value::from));
            }
            set(doc, id, "region", point);
            Ok(json!(sketch))
        }
        kind => {
            let had = feature(doc, id).and_then(|f| f.get("sketch")).and_then(Value::as_str).map(str::to_string);
            if had.as_deref().is_some_and(|h| h != sketch) && !entries(doc, id, target.field).is_empty() {
                return Err(t("tool.build.oneSketch"));
            }
            if had.as_deref() != Some(sketch.as_str()) {
                set(doc, id, "sketch", json!(sketch));
                let on_edge = !entries(doc, id, "axisEdge").is_empty();
                if let Some(axis) = (kind == "revolve" && !on_edge).then(|| sketch_axis(doc, &sketch)).flatten() {
                    set(doc, id, "axis", axis);
                }
            }
            Ok(point)
        }
    }
}

/// Whether a click on a drawn plane fills `field`.
pub fn takes_plane(doc: &Doc, id: &str, field: &str) -> bool {
    match ty(doc, id) {
        "datumPlane" => field == PLANE.field,
        "split" => field == "cutters",
        "curve" => super::curve::crosses(field),
        _ => false,
    }
}

/// A face keeps its selector beside the plane, which after_pick writes from the face. A world plane is the plane, a
/// datum plane is named by planeId, as the starter writes for a plane picked first.
fn plane_placed(doc: &mut Doc, id: &str, value: Value) -> Value {
    for k in ["face", "at", "tangent", "planeId"] {
        if let Some(f) = doc.get_mut("features").and_then(Value::as_array_mut).and_then(|fs| {
            fs.iter_mut().find(|f| f.get("id").and_then(Value::as_str) == Some(id)).and_then(Value::as_object_mut)
        }) {
            f.remove(k);
        }
    }
    match value.get("plane").and_then(Value::as_str) {
        Some(world @ ("XY" | "XZ" | "YZ")) => json!(world),
        Some(datum) => {
            set(doc, id, "planeId", json!(datum));
            json!("XY")
        }
        None => {
            set(doc, id, "face", value);
            json!("XY")
        }
    }
}

/// Check the candidate against the feature and its other picks before writing the field.
pub fn fits(doc: &Doc, id: &str, field: &str, pick: &Pick) -> Result<(), String> {
    match (ty(doc, id), field) {
        ("fillSurface", _) => {
            let held = entries(doc, id, "edges");
            if held.iter().filter_map(|e| e.get("body")?.as_str()).any(|body| Some(body) != pick.body()) {
                return Err(t("tool.fillSurface.oneBody"));
            }
            Ok(())
        }
        ("revolve", "axisEdge") if edge_axis(pick).is_none() => Err(t(STRAIGHT)),
        ("sweep", "path") => match pick {
            Pick::Sketch { feature: k } if feature(doc, id).and_then(|f| f.get("profile")) == Some(&json!(k)) => {
                Err(t("tool.sweep.needPath"))
            }
            _ => Ok(()),
        },
        ("rib", "sketch") => match pick {
            Pick::Sketch { feature: k } => super::rib::refusal(doc, k).map_or(Ok(()), Err),
            _ => Ok(()),
        },
        _ => Ok(()),
    }
}

/// What a click writes beside the field it fills: a datum plane on a face takes the face's plane and the spot, as the
/// starter does for a face picked first, and a revolve's axis edge its line.
pub fn after_pick(doc: &mut Doc, id: &str, field: &str, pick: &Pick) {
    match (pick, ty(doc, id), field) {
        (Pick::Face { point, normal, .. }, "datumPlane", "face" | "plane") => {
            let (plane, at) = (super::starters::plane_def(*point, *normal), json!(round(*point)));
            set(doc, id, "plane", plane);
            set(doc, id, "at", at);
        }
        (Pick::Face { point, .. }, "textOnFace" | "emboss", "face") => {
            set(doc, id, "point", json!(round(*point)));
            if let Ok(f) = super::feature_mut(doc, id) {
                f.remove("at");
                // The new selector names its body. An older explicit body
                // would take precedence over it when the engine rebuilds.
                if f["type"] == "emboss" {
                    f.remove("body");
                }
            }
        }
        (_, "revolve", "axisEdge") => {
            if let Some(axis) = edge_axis(pick) {
                set(doc, id, "axis", axis);
            }
        }
        // A mirror naming bodies keeps its plane as `{name}`, a bare name older builds read as the active body's.
        (_, "mirror", "bodies") => {
            if let Some(Value::String(name)) = feature(doc, id).and_then(|f| f.get("plane")).cloned() {
                set(doc, id, "plane", json!({"name": name}));
            }
        }
        (_, "press-pull", "upTo") => {
            if let Ok(f) = super::feature_mut(doc, id) {
                f.remove("taper");
            }
        }
        (_, "patternPath" | "pipe", "edges") => {
            if let Ok(f) = super::feature_mut(doc, id) {
                f.remove("path");
            }
        }
        _ => {}
    }
}

/// The field a click arms next after `field` was picked, when it is not the next empty one.
pub fn then(doc: &Doc, id: &str, field: &str) -> Option<&'static str> {
    match (ty(doc, id), field) {
        ("hole", "face") => Some("points"),
        // FundaCAD 1's pickLine hands the clicks back to Objects.
        ("mirror", "plane") => Some("bodies"),
        _ => None,
    }
}

/// What OK waits for beyond the needed fields.
pub fn short(doc: &Doc, id: &str) -> Option<String> {
    if let Some(k) = crate::plugins::features::kind(ty(doc, id)) {
        return k.short(feature(doc, id)?.as_object()?);
    }
    match ty(doc, id) {
        "loft" if entries(doc, id, "profiles").len() < 2 => Some(t("tool.build.twoProfiles")),
        "sweep" if super::empty(feature(doc, id)?, "path") => Some(t("tool.build.needPath")),
        "thread" => super::thread::short(feature(doc, id)?),
        "curve" => {
            let f = feature(doc, id).filter(|f| super::curve::kind(f) == "points")?;
            let least = super::curve::least(f);
            (!super::curve::stands(f)).then(|| crate::i18n::tr!("tool.curve.few", n = least))
        }
        "patternPath" | "pipe" if super::along::unset(feature(doc, id)?) => Some(t("tool.pattern.needPath")),
        _ => None,
    }
}
