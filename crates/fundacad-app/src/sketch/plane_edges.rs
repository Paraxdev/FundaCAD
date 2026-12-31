//! FundaCAD 1's sketch/faceFootprint.ts planeEdges and sketch/planeEdgePick.ts: the model edges lying in the sketch
//! plane, drawn as the host face's outline and picked by Offset like sketch curves, which projects them first.

use glam::{DVec2, Vec3};
use serde_json::{json, Map, Value};

use super::snap::{Cand, Kind, Name};
use super::Plane;

#[cfg(test)]
#[path = "plane_edges_tests.rs"]
mod tests;

/// Off-plane tolerance relative to the model's size: tessellation error scales with the geometry, and the face 2 mm
/// below must never qualify.
pub const PLANE_TOL_FRACTION: f64 = 1e-4;
/// Model edge ends closer than this (mm) are one vertex.
pub const EDGE_JOIN_TOL: f64 = 1e-3;

/// The scene bodies' edge buffers, the plane's origin and normal and the scene revision the edges were found from.
pub type EdgesKey = (Vec<usize>, [f64; 6], u64);

static EDGE_REQUESTS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

const MESH_FORMATS: [&str; 13] =
    ["stl", "3mf", "obj", "glb", "gltf", "ply", "off", "amf", "vrml", "x3d", "fbx", "3ds", "blend"];

/// A model edge in the sketch plane: its body, the point that re-finds it in the engine and its plane polyline.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaneEdge {
    pub body: String,
    pub probe: [f64; 3],
    pub poly: Vec<DVec2>,
}

impl PlaneEdge {
    /// The Project source that names this edge to the engine.
    pub fn source(&self) -> Value {
        json!({"kind": "edge", "body": self.body, "sel": {"kind": "edge", "by": "nearest", "point": self.probe}})
    }
}

pub fn plane_tolerance(model_scale: f64) -> f64 {
    let s = if model_scale.is_finite() && model_scale > 0.0 { model_scale } else { 0.0 };
    (s * PLANE_TOL_FRACTION).max(1e-5)
}

/// The middle segment's midpoint, which re-finds exactly this edge; the middle vertex of a two point edge is a corner
/// shared with its neighbours.
pub fn probe_point(points: &[Vec3]) -> Option<[f64; 3]> {
    let k = (points.len().div_ceil(2)).max(1) - 1;
    let a = points.get(k)?.as_dvec3();
    let b = points[(k + 1).min(points.len() - 1)].as_dvec3();
    let m = (a + b) / 2.0;
    Some([m.x, m.y, m.z])
}

/// One body's edges as the scene holds them, and whether to skip straight facet sides.
pub struct BodyEdges<'a> {
    pub id: &'a str,
    pub lines: &'a [Vec<Vec3>],
    pub mesh: bool,
}

/// Every edge whose every sample lies within the tolerance of `plane`: an edge crossing the plane passes a single
/// point test at the crossing, so a datum plane cutting through a body takes none. Curved edges survive even
/// when straight facets would overwhelm the sketch.
pub fn plane_edges<'a>(
    bodies: impl IntoIterator<Item = BodyEdges<'a>>,
    plane: &Plane,
    model_scale: f64,
) -> Vec<PlaneEdge> {
    let tol = plane_tolerance(model_scale);
    let mut out = Vec::new();
    for b in bodies {
        for line in b.lines {
            if line.len() < 2 || (b.mesh && line.len() <= 2) {
                continue;
            }
            if line.iter().any(|q| !q.is_finite() || (q.as_dvec3() - plane.origin).dot(plane.n).abs() > tol) {
                continue;
            }
            let Some(probe) = probe_point(line) else { continue };
            let poly = line.iter().map(|q| plane.to_2d(q.as_dvec3())).collect();
            out.push(PlaneEdge { body: b.id.to_string(), probe, poly });
        }
    }
    out
}

#[derive(Default)]
pub struct MeshImports {
    solid_by_feature: std::collections::HashMap<String, bool>,
}

impl MeshImports {
    pub fn skip_facets(&self, owner: &str, edges: usize) -> bool {
        // A planar reconstruction has at most 2,048 corners shared by pairs of faces.
        self.solid_by_feature.get(owner).is_some_and(|solid| !solid || edges > 1024)
    }
}

/// A converted STL or OBJ can have ordinary model edges, including the straight outline of a sketch face.
pub fn mesh_imports(doc: &Map<String, Value>) -> MeshImports {
    let mut imports = MeshImports::default();
    let Some(fs) = doc.get("features").and_then(Value::as_array) else { return imports };
    for f in fs.iter().filter(|f| f["type"] == "import") {
        let (Some(format), Some(id)) = (f["format"].as_str(), f["id"].as_str()) else { continue };
        let format = format.to_ascii_lowercase();
        if MESH_FORMATS.contains(&format.as_str()) {
            let solid = matches!(format.as_str(), "stl" | "obj") && f["solid"] == true && f["scan"] != true;
            imports.solid_by_feature.insert(id.to_owned(), solid);
        }
    }
    imports
}

fn seg_dist(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let d = b - a;
    let t = ((p - a).dot(d) / d.length_squared().max(1e-18)).clamp(0.0, 1.0);
    (a + d * t).distance(p)
}

/// The edge nearest `p` within `tol`.
pub fn pick_plane_edge(edges: &[PlaneEdge], p: DVec2, tol: f64) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (i, e) in edges.iter().enumerate() {
        for w in e.poly.windows(2) {
            let d = seg_dist(p, w[0], w[1]);
            if d < tol && best.is_none_or(|(_, b)| d < b) {
                best = Some((i, d));
            }
        }
    }
    best.map(|(i, _)| i)
}

fn is_closed(poly: &[DVec2], tol: f64) -> bool {
    poly.len() > 2 && poly[0].distance(poly[poly.len() - 1]) <= tol
}

/// A curved edge's midpoint is halfway along the sampled path.
fn edge_midpoint(poly: &[DVec2]) -> Option<DVec2> {
    let mut left = poly.windows(2).map(|w| w[0].distance(w[1])).sum::<f64>() * 0.5;
    for w in poly.windows(2) {
        let length = w[0].distance(w[1]);
        if length > 0.0 && left <= length {
            return Some(w[0].lerp(w[1], left / length));
        }
        left -= length;
    }
    None
}

/// An area centroid stays put when one side has many more samples than another.
fn loop_center(poly: &[DVec2]) -> Option<DVec2> {
    let origin = *poly.first()?;
    let (mut lo, mut hi) = (origin, origin);
    let mut twice_area = 0.0;
    let mut moment = DVec2::ZERO;
    for pair in poly.windows(2) {
        lo = lo.min(pair[1]);
        hi = hi.max(pair[1]);
        let (a, b) = (pair[0] - origin, pair[1] - origin);
        let weight = a.perp_dot(b);
        twice_area += weight;
        moment += (a + b) * weight;
    }
    let size = hi - lo;
    if twice_area.abs() <= 2e-6 * size.x * size.y {
        return None;
    }
    let center = origin + moment / (3.0 * twice_area);
    center.is_finite().then_some(center)
}

/// The model's anchors rank below drawn geometry and above projected curve samples.
/// Plane edges arrive grouped by body, so touching bodies keep their own loops.
pub fn face_anchors(edges: &[PlaneEdge]) -> Vec<Cand> {
    let mut anchors = Vec::new();
    let mut corners = std::collections::HashSet::new();
    let mut add = |p, kind, priority, label| {
        anchors.push(Cand { p, kind, priority, label: Some(label), ..Default::default() });
    };
    for body in edges.chunk_by(|a, b| a.body == b.body) {
        let mut paths = Vec::new();
        for edge in body {
            let poly = &edge.poly;
            if poly.len() < 2 {
                continue;
            }
            if is_closed(poly, EDGE_JOIN_TOL) {
                // A whole circle or closed spline has a seam where sampling starts.
                if let Some(p) = loop_center(poly) {
                    add(p, Kind::Center, 70, Name::FaceCenter);
                }
                continue;
            }
            let Some(mid) = edge_midpoint(poly) else { continue };
            for p in [poly[0], poly[poly.len() - 1]] {
                if corners.insert(fundacad_sketch::geom::coinc_key(p.x, p.y)) {
                    add(p, Kind::Endpoint, 76, Name::FaceCorner);
                }
            }
            add(mid, Kind::Midpoint, 72, Name::EdgeMidpoint);
            paths.push(poly.clone());
        }
        for ring in super::regions::path_loops(&paths) {
            if let Some(p) = loop_center(&ring) {
                add(p, Kind::Center, 70, Name::FaceCenter);
            }
        }
    }
    anchors
}

/// `index` first. A closed edge is its own chain, and a vertex shared by three or more edges answers with the clicked
/// edge alone, the rule the sketch's own offset chain uses.
pub fn plane_edge_chain(edges: &[PlaneEdge], index: usize, tol: f64) -> Vec<usize> {
    let Some(start) = edges.get(index).filter(|e| e.poly.len() >= 2) else { return Vec::new() };
    if is_closed(&start.poly, tol) {
        return vec![index];
    }
    let ends = |i: usize| {
        let q = &edges[i].poly;
        [q[0], q[q.len() - 1]]
    };
    let open: Vec<usize> =
        (0..edges.len()).filter(|&i| edges[i].poly.len() >= 2 && !is_closed(&edges[i].poly, tol)).collect();
    let touching = |at: DVec2| -> Vec<usize> {
        open.iter().copied().filter(|&j| ends(j).iter().any(|e| e.distance(at) <= tol)).collect()
    };
    let mut chain = Vec::new();
    let mut stack = vec![index];
    while let Some(i) = stack.pop() {
        if chain.contains(&i) {
            continue;
        }
        chain.push(i);
        for end in ends(i) {
            let at = touching(end);
            if at.len() > 2 {
                return vec![index];
            }
            stack.extend(at.into_iter().filter(|j| !chain.contains(j)));
        }
    }
    chain
}

impl super::Editor {
    /// The plane edges an Offset click at `p` would take: the edge under it, with its whole loop under Chain
    /// Selection. Empty when a sketch curve is nearer, an offset is being placed or a projection is out.
    pub fn plane_edge_pick(&self, p: DVec2, tol: f64) -> Vec<usize> {
        if self.tool != super::Tool::Offset || self.offset.is_some() || self.edge_wait.is_some() || self.hot.is_some() {
            return Vec::new();
        }
        let Some(k) = pick_plane_edge(&self.plane_edges, p, tol) else { return Vec::new() };
        if self.offset_chain {
            plane_edge_chain(&self.plane_edges, k, EDGE_JOIN_TOL)
        } else {
            vec![k]
        }
    }

    fn projected_id_with_fp(&self, fp: &Value) -> Option<String> {
        self.entities
            .iter()
            .find(|e| {
                e["type"] == "projected"
                    && e["source"]["sel"]["by"] == "match"
                    && super::project::fp_close(&e["source"]["sel"]["fp"], fp)
            })
            .and_then(|e| e["id"].as_str().map(str::to_string))
    }

    /// Marks a plane edge projection as out and returns its id, unique across editors so a reply meant for an
    /// earlier editor or click is dropped.
    pub fn begin_edge_request(&mut self) -> u64 {
        let id = EDGE_REQUESTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.edge_wait = Some(id);
        id
    }

    /// The projection `req` failed: plane edges pick again if it was the one out.
    pub fn edge_request_failed(&mut self, req: u64) {
        if self.edge_wait == Some(req) {
            self.edge_wait = None;
        }
    }

    /// FundaCAD 1's offsetModelEdges once the projection answers: each edge's curves land as projected shapes, an
    /// edge already projected reusing its shape, and the offset starts on the clicked edge's, `found[0]`. The shapes
    /// it added go again if the offset is cancelled. False when `req` is not the projection out, the tool moved on or
    /// nothing landed.
    pub fn offset_from_edges(&mut self, req: u64, found: &[(Value, Vec<Value>)]) -> bool {
        if self.edge_wait != Some(req) {
            return false;
        }
        self.edge_wait = None;
        if self.tool != super::Tool::Offset || self.offset.is_some() {
            return false;
        }
        let mut first: Option<String> = None;
        let mut added = Vec::new();
        for (source, curves) in found {
            for c in curves {
                let fp = c.get("fp").filter(|fp| !fp.is_null());
                let id = match fp.and_then(|fp| self.projected_id_with_fp(fp)) {
                    Some(id) => id,
                    None => {
                        let id = super::fresh_id("projected", &self.taken());
                        let mut src = source.clone();
                        if let Some(fp) = fp {
                            src["sel"] = json!({"kind": "edge", "by": "match", "fp": fp});
                        }
                        self.entities.push(json!({"type": "projected", "id": id, "source": src, "curve": c["curve"]}));
                        added.push(id.clone());
                        id
                    }
                };
                first.get_or_insert(id);
            }
        }
        self.edge_hot.clear();
        let Some(id) = first else {
            self.notice = Some(crate::i18n::t("sketch.offset.edgeEmpty"));
            return false;
        };
        self.resolve(false);
        self.offset = Some(super::tools::OffsetPick { id, side: 1.0, mag: 0.0, added });
        self.entry = Some(String::new());
        if let Some(p) = self.cursor.as_ref().map(|c| c.p) {
            self.offset_follow(p);
        }
        true
    }
}
