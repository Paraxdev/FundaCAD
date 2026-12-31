//! Exact B-rep measurements and clash checks of the live bodies, the `inspect` and `interference` ops.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};

use fundacad_core::CadDocument;
use fundacad_engine::error_result;
use fundacad_protocol::JobResult;
use opencascade::mesh_access::MeshAccess;
use opencascade::primitives::{Shape, ShapeType};
use opencascade::select_access::{self as sa, ItemKind};
use opencascade_sys::face_query as fq;
use serde_json::{json, Map, Value};

use crate::builder::{self, BuiltBody, FeatureError, Rebuild, Watch};
use crate::kernel::{self, BoolKind};
use crate::mesh::{tessellate, MeshParams};
use crate::select::entity::py_round;
use crate::select::{edge_fingerprints, face_fingerprint};
use crate::soundness::{self, Soundness};
use crate::topo::{face_wraps, FaceAdjacency};

pub const MAX_FACES: usize = 400;
pub const MAX_EDGES: usize = 800;
pub const MAX_INTERFERENCE_OPS: usize = 400;
/// How long the pair sweep beats on its own, after that only a finished pair does.
const SLOW_PAIR_BEATS: std::time::Duration = std::time::Duration::from_secs(300);

pub fn rebuild_request(req: &Map<String, Value>, watch: &dyn Watch) -> Result<(Value, Rebuild), JobResult> {
    request_rebuild(req, watch, false)
}

/// What a cold build gives to the last bit, at the cost of one full replay after a resume from disk.
pub fn exact_rebuild_request(req: &Map<String, Value>, watch: &dyn Watch) -> Result<(Value, Rebuild), JobResult> {
    request_rebuild(req, watch, true)
}

fn request_rebuild(req: &Map<String, Value>, watch: &dyn Watch, exact: bool) -> Result<(Value, Rebuild), JobResult> {
    let Some(doc) = req.get("document") else {
        return Err(error_result("'document'"));
    };
    let typed: CadDocument =
        CadDocument::from_value_lenient(doc).map_err(|e| error_result(&format!("the document does not parse: {e}")))?;
    // The rebuild's own cache: an inspect right after a build replays nothing, where a cold
    // rebuild of an import is most of a minute.
    let mut cache = crate::cache::global().lock().unwrap_or_else(|p| p.into_inner());
    let r = if exact { cache.rebuild_exact(&typed, doc, watch) } else { cache.rebuild(&typed, doc, watch) };
    Ok((doc.clone(), r.map_err(|_| error_result("cancelled"))?))
}

fn r6(x: f64) -> Value {
    json!(py_round(x, 6))
}

fn r3(v: [f64; 3]) -> Value {
    json!(v.map(|x| py_round(x, 6)))
}

fn vec3(v: &Value) -> [f64; 3] {
    std::array::from_fn(|k| v[k].as_f64().unwrap_or(0.0))
}

/// Zeros when the box is void, as build123d's `bounding_box()`.
pub(crate) fn bbox(shape: &Shape) -> [f64; 6] {
    let mut o = [0.0; 6];
    match fq::FQ_bbox(shape.raw(), true, &mut o) {
        Ok(true) => o,
        _ => [0.0; 6],
    }
}

fn mass(shape: &Shape, kind: i32) -> Option<(f64, [f64; 3])> {
    let mut o = [0.0; 4];
    fq::FQ_mass(shape.raw(), kind, &mut o).ok()?;
    Some((o[0], [o[1], o[2], o[3]]))
}

/// The quick integration is up to 3 percent low on lofted spline faces, so the precise one wins
/// where the two differ by more than its own millionth. Where they agree, build123d's quick figure stands.
pub(crate) fn volume(shape: &Shape) -> Option<(f64, [f64; 3])> {
    let (quick, centre) = mass(shape, 3)?;
    let precise = crate::kernel::volume_precise(shape);
    let differs = (precise - quick).abs() > 1e-6 * quick.abs().max(1e-9);
    Some((if differs { precise } else { quick }, centre))
}

/// Of a cylinder, cone, torus or surface of revolution.
fn axis_of(face: &Shape) -> Option<[f64; 3]> {
    let mut o = [0.0; 13];
    let kind = fq::FQ_surface(face.raw(), &mut o).ok()?;
    matches!(kind, 1 | 2 | 4 | 5).then(|| [o[1], o[2], o[3]])
}

fn face_entry(
    i: usize,
    face: &Shape,
    adj: &FaceAdjacency,
    renum: &dyn Fn(usize) -> Option<usize>,
    body_id: &Value,
) -> builder::FResult<Value> {
    let fp = face_fingerprint(face)?;
    let mut neighbors: Vec<usize> = adj.neighbors(adj.index_of(face)).into_iter().filter_map(renum).collect();
    neighbors.sort_unstable();
    let mut e = Map::new();
    e.insert("i".into(), json!(i));
    e.insert("surface".into(), fp["surface"].clone());
    e.insert("area".into(), r6(fp["area"].as_f64().unwrap_or(0.0)));
    e.insert("centroid".into(), r3(vec3(&fp["centroid"])));
    e.insert("normal".into(), r3(vec3(&fp["normal"])));
    e.insert("wraps".into(), json!(face_wraps(face)));
    e.insert("neighbors".into(), json!(neighbors));
    let point = sa::distance_to_point(face, vec3(&fp["centroid"])).map(|(_, p)| p);
    let radius = fp.get("radius").and_then(Value::as_f64);
    e.insert("selector".into(), json!({"kind": "face", "by": "match", "fp": fp, "body": body_id}));
    if let Some(p) = point {
        e.insert("point".into(), r3(p));
    }
    if let Some(r) = radius {
        e.insert("radius".into(), r6(r));
    }
    if let Some(ax) = axis_of(face) {
        e.insert("axis".into(), r3(ax));
    }
    Ok(Value::Object(e))
}

fn edge_entry(
    i: usize,
    edge: &Shape,
    fp: Value,
    adj: &FaceAdjacency,
    renum: &dyn Fn(usize) -> Option<usize>,
    body_id: &Value,
) -> builder::FResult<Value> {
    let faces: Vec<usize> = adj.faces_of_edge(edge).into_iter().filter_map(renum).collect();
    let mut e = Map::new();
    e.insert("i".into(), json!(i));
    e.insert("curve".into(), fp["curve"].clone());
    e.insert("length".into(), r6(fp["length"].as_f64().unwrap_or(0.0)));
    e.insert("mid".into(), r3(vec3(&fp["mid"])));
    e.insert("dir".into(), r3(vec3(&fp["dir"])));
    e.insert("faces".into(), json!(faces));
    let radius = fp.get("radius").and_then(Value::as_f64);
    let center = fp.get("center").map(vec3);
    e.insert("selector".into(), json!({"kind": "edge", "by": "match", "fp": fp, "body": body_id}));
    if faces.len() == 2 && faces[0] == faces[1] {
        e.insert("seam".into(), json!(true));
    } else if faces.len() == 1 && adj.lies_inside(edge) {
        // A line drawn on its face, as an imprint leaves: no gap in the skin.
        e.insert("inFace".into(), json!(true));
    } else if faces.len() < 2 {
        e.insert("openBoundary".into(), json!(true));
    }
    if let Some(r) = radius {
        e.insert("radius".into(), r6(r));
    }
    if let Some(c) = center {
        e.insert("center".into(), r3(c));
    }
    Ok(Value::Object(e))
}

pub struct InspectBody<'a> {
    pub id: Value,
    pub name: Value,
    pub shape: Option<&'a Shape>,
    /// `Body::identity` of a built body. A rebuild resumed from RAM hands out a fresh copy of every shape, so
    /// only this keeps a measurement for the next inspect.
    pub identity: Option<(u64, u64)>,
}

impl<'a> InspectBody<'a> {
    pub fn built(b: &'a BuiltBody) -> Self {
        InspectBody { id: json!(b.id), name: json!(b.name), shape: Some(&b.shape), identity: Some(b.identity) }
    }
}

/// How much `inspect_bodies` reports per body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Sizes, mass properties and counts.
    Plain,
    /// Plain, and the surface census and the seam, wrapping and open lists, measuring no face or edge.
    Summary,
    /// Plain, and every face and edge with its selector.
    Detail,
}

/// What inspect reports of a shape that its placement does not change.
struct Local {
    volume: Option<(f64, [f64; 3])>,
    area: Option<(f64, [f64; 3])>,
    bbox: Option<[f64; 6]>,
    faces: usize,
    edges: usize,
    solids: usize,
    surfaces: Vec<(&'static str, usize)>,
    wraps: Vec<usize>,
    seams: Vec<usize>,
    open: Vec<usize>,
    sound: Soundness,
}

fn union(boxes: impl IntoIterator<Item = Option<[f64; 6]>>) -> Option<[f64; 6]> {
    boxes
        .into_iter()
        .flatten()
        .reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2]), a[3].max(b[3]), a[4].max(b[4]), a[5].max(b[5])])
}

fn face_box(face: &Shape) -> Option<[f64; 6]> {
    let mut o = [0.0; 6];
    matches!(fq::FQ_face_bbox(face.raw(), &mut o), Ok(true)).then_some(o)
}

/// `bbox` face by face on the engine's threads. AddOptimal is the union of the
/// same per face boxes, so the result is the same to the bit.
fn optimal_bbox(shape: &Shape, faces: &[Shape]) -> Option<[f64; 6]> {
    if faces.len() < 2 || fq::FQ_free_parts(shape.raw()) {
        let mut o = [0.0; 6];
        return matches!(fq::FQ_bbox(shape.raw(), true, &mut o), Ok(true)).then_some(o);
    }
    let work = crate::par::Shared(faces);
    union(crate::par::map_indexed(faces.len(), move |k| face_box(&work.get()[k])))
}

fn measure(shape: &Shape) -> Local {
    let faces = sa::items(shape, ItemKind::Face);
    let edges = sa::items(shape, ItemKind::Edge);
    let mut surfaces: Vec<(&'static str, usize)> = Vec::new();
    let mut wraps = Vec::new();
    for (k, f) in faces.iter().enumerate() {
        let name = sa::surface_type(f).name();
        match surfaces.iter_mut().find(|(n, _)| *n == name) {
            Some((_, c)) => *c += 1,
            None => surfaces.push((name, 1)),
        }
        if face_wraps(f) {
            wraps.push(k);
        }
    }
    surfaces.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    let adj = FaceAdjacency::new(shape);
    let (mut seams, mut open) = (Vec::new(), Vec::new());
    for (k, e) in edges.iter().enumerate() {
        let on = adj.faces_of_edge(e);
        if on.len() == 2 && on[0] == on[1] {
            seams.push(k);
        } else if on.len() < 2 && !adj.lies_inside(e) {
            open.push(k);
        }
    }
    let sound = soundness::of(shape);
    Local {
        // What a skin that does not close, or closes two ways, integrates to
        // is a number and not a volume.
        volume: if sound.fault().is_none() { volume(shape) } else { None },
        area: mass(shape, 2),
        bbox: optimal_bbox(shape, &faces),
        faces: faces.len(),
        edges: edges.len(),
        solids: shape.shape_map(ShapeType::Solid).len(),
        surfaces,
        wraps,
        seams,
        open,
        sound,
    }
}

type LocalKey = (u64, i32);

struct Cached {
    // Holds the TShape, so its address cannot be reused while it is a key.
    _keep: Shape,
    local: Arc<Local>,
    /// Boxes under placements no axis swap reaches, by the matrix's bits.
    placed: HashMap<[u64; 12], Option<[f64; 6]>>,
    used: u64,
}

#[derive(Default)]
struct LocalCache {
    calls: u64,
    entries: HashMap<LocalKey, Cached>,
    /// The entry each built body was last measured or found under, by `Body::identity`.
    bodies: HashMap<(u64, u64), LocalKey>,
}

/// Calls an entry survives unused, so a few one body inspects between two
/// whole document ones do not throw the document's measurements away.
const KEEP_FOR: u64 = 16;

fn local_cache() -> &'static Mutex<LocalCache> {
    static CACHE: OnceLock<Mutex<LocalCache>> = OnceLock::new();
    CACHE.get_or_init(Mutex::default)
}

/// False when a job abandoned mid inspect still holds the cache.
pub(crate) fn release_locals() -> bool {
    match local_cache().try_lock() {
        Ok(mut c) => c.clear(),
        Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner().clear(),
        Err(std::sync::TryLockError::WouldBlock) => return false,
    }
    true
}

impl LocalCache {
    fn clear(&mut self) {
        self.entries.clear();
        self.bodies.clear();
    }
}

#[cfg(test)]
pub(crate) fn locals_held(shapes: &[&Shape]) -> usize {
    let cache = local_cache().lock().unwrap_or_else(|p| p.into_inner());
    shapes.iter().filter(|s| cache.entries.contains_key(&local_key(s))).count()
}

fn local_key(shape: &Shape) -> LocalKey {
    (fq::FQ_tshape(shape.raw()), fq::FQ_orientation(shape.raw()))
}

/// Each shape's [`Local`] and the cache entry it came from, measured once per TShape: an assembly places one
/// screw many times, and a measurement outlives the call for the next one. A built body is found again by its
/// identity, since a rebuild resumed from RAM hands out a copy of every shape with new TShapes.
fn locals_of(
    shapes: &[Option<&Shape>],
    ids: &[Option<(u64, u64)>],
) -> (Vec<Option<Arc<Local>>>, Vec<Option<LocalKey>>) {
    let mut missing: Vec<(LocalKey, Shape)> = Vec::new();
    let keys: Vec<Option<LocalKey>> = {
        let cache = local_cache().lock().unwrap_or_else(|p| p.into_inner());
        let mut queued = HashSet::new();
        shapes
            .iter()
            .zip(ids)
            .map(|(s, id)| {
                let s = (*s)?;
                let known = id.as_ref().and_then(|id| cache.bodies.get(id)).copied();
                if let Some(k) = known.filter(|k| cache.entries.contains_key(k)) {
                    return Some(k);
                }
                let k = local_key(s);
                if !cache.entries.contains_key(&k) && queued.insert(k) {
                    missing.push((k, sa::unlocated(s)));
                }
                Some(k)
            })
            .collect()
    };
    let reps: Vec<&Shape> = missing.iter().map(|(_, s)| s).collect();
    let groups = crate::par::share_groups(&reps);
    let work = crate::par::Shared((&reps, crate::heartbeat::current()));
    let measured = crate::par::map_grouped(&groups, move |i| {
        let (reps, beat) = work.get();
        if let Some(b) = beat {
            b();
        }
        measure(reps[i])
    });
    let mut cache = local_cache().lock().unwrap_or_else(|p| p.into_inner());
    cache.calls += 1;
    let now = cache.calls;
    for ((k, s), (_, local)) in missing.into_iter().zip(measured) {
        cache.entries.insert(k, Cached { _keep: s, local: Arc::new(local), placed: HashMap::new(), used: now });
    }
    for (k, id) in keys.iter().zip(ids) {
        if let (Some(k), Some(id)) = (k, id) {
            cache.bodies.insert(*id, *k);
        }
    }
    let out = keys
        .iter()
        .map(|k| {
            let e = cache.entries.get_mut(k.as_ref()?)?;
            e.used = now;
            Some(e.local.clone())
        })
        .collect();
    let LocalCache { entries, bodies, .. } = &mut *cache;
    entries.retain(|_, e| e.used + KEEP_FOR > now);
    bodies.retain(|_, k| entries.contains_key(k));
    (out, keys)
}

/// `b` placed by `m` when `m` only swaps and flips axes and translates, which
/// carries an axis aligned box onto the placed shape's own.
fn permuted_box(m: &[f64; 12], b: &[f64; 6]) -> Option<[f64; 6]> {
    let mut out = [0.0; 6];
    let mut taken = [false; 3];
    for r in 0..3 {
        let row = &m[r * 4..r * 4 + 3];
        let j = (0..3).find(|&j| (row[j].abs() - 1.0).abs() <= 1e-12)?;
        if taken[j] || (0..3).any(|k| k != j && row[k].abs() > 1e-12) {
            return None;
        }
        taken[j] = true;
        let t = m[r * 4 + 3];
        (out[r], out[r + 3]) = if row[j] > 0.0 { (t + b[j], t + b[j + 3]) } else { (t - b[j + 3], t - b[j]) };
    }
    Some(out)
}

fn place_point(m: &Option<[f64; 12]>, p: [f64; 3]) -> [f64; 3] {
    match m {
        None => p,
        Some(m) => std::array::from_fn(|r| m[r * 4] * p[0] + m[r * 4 + 1] * p[1] + m[r * 4 + 2] * p[2] + m[r * 4 + 3]),
    }
}

/// Each placed shape's box: its TShape's own box carried over where the
/// placement allows it exactly, measured again where it does not.
fn placed_boxes(
    shapes: &[Option<&Shape>],
    keys: &[Option<LocalKey>],
    locals: &[Option<Arc<Local>>],
    placements: &[Option<[f64; 12]>],
) -> Vec<Option<[f64; 6]>> {
    let bits = |m: &[f64; 12]| m.map(f64::to_bits);
    let mut out: Vec<Option<[f64; 6]>> = Vec::with_capacity(shapes.len());
    let mut again: Vec<usize> = Vec::new();
    {
        let cache = local_cache().lock().unwrap_or_else(|p| p.into_inner());
        for (i, (l, m)) in locals.iter().zip(placements).enumerate() {
            let bb = l.as_ref().and_then(|l| l.bbox);
            out.push(match (m, bb) {
                (_, None) => None,
                (None, b) => b,
                (Some(m), Some(b)) => permuted_box(m, &b).or_else(|| {
                    let known = keys[i].and_then(|k| cache.entries.get(&k)).and_then(|e| e.placed.get(&bits(m)));
                    if known.is_none() {
                        again.push(i);
                    }
                    known.copied().flatten()
                }),
            });
        }
    }
    let shapes_again: Vec<&Shape> = again.iter().filter_map(|&i| shapes[i]).collect();
    let groups = crate::par::share_groups(&shapes_again);
    let work = crate::par::Shared(&shapes_again);
    let measured = crate::par::map_grouped(&groups, move |k| {
        let s = work.get()[k];
        optimal_bbox(s, &sa::items(s, ItemKind::Face))
    });
    let mut cache = local_cache().lock().unwrap_or_else(|p| p.into_inner());
    for (k, b) in measured {
        let i = again[k];
        out[i] = b;
        if let (Some(k), Some(m)) = (keys[i], &placements[i]) {
            if let Some(e) = cache.entries.get_mut(&k) {
                e.placed.insert(bits(m), b);
            }
        }
    }
    out
}

type Lists = (Vec<Value>, Vec<Value>);

fn detail_lists(comp: &Shape, body_id: &Value, max_faces: usize, max_edges: usize) -> builder::FResult<Lists> {
    let faces = sa::items(comp, ItemKind::Face);
    let edges = sa::items(comp, ItemKind::Edge);
    let adj = FaceAdjacency::new(comp);
    let mut renum_map = HashMap::new();
    for (k, f) in faces.iter().enumerate() {
        renum_map.insert(adj.index_of(f), k);
    }
    let renum = |j: usize| renum_map.get(&j).copied();
    let fs = &faces[..faces.len().min(max_faces)];
    let es = &edges[..edges.len().min(max_edges)];
    let face_list =
        fs.iter().enumerate().map(|(k, f)| face_entry(k, f, &adj, &renum, body_id)).collect::<Result<Vec<_>, _>>()?;
    let fps = edge_fingerprints(es, comp)?;
    let edge_list = es
        .iter()
        .zip(fps)
        .enumerate()
        .map(|(k, (e, fp))| edge_entry(k, e, fp, &adj, &renum, body_id))
        .collect::<Result<Vec<_>, _>>()?;
    Ok((face_list, edge_list))
}

pub fn inspect_bodies(
    bodies: &[InspectBody<'_>],
    detail: bool,
    max_faces: usize,
    max_edges: usize,
) -> builder::FResult<Vec<Value>> {
    inspect_bodies_at(bodies, if detail { Level::Detail } else { Level::Plain }, max_faces, max_edges)
}

pub fn inspect_bodies_at(
    bodies: &[InspectBody<'_>],
    level: Level,
    max_faces: usize,
    max_edges: usize,
) -> builder::FResult<Vec<Value>> {
    let shapes: Vec<Option<&Shape>> = bodies.iter().map(|b| b.shape).collect();
    let ids: Vec<Option<(u64, u64)>> = bodies.iter().map(|b| b.identity).collect();
    let (locals, keys) = crate::bench::phase("inspect_locals", || locals_of(&shapes, &ids));
    let placements: Vec<Option<[f64; 12]>> = shapes.iter().map(|s| s.and_then(sa::placement)).collect();
    let boxes = crate::bench::phase("inspect_boxes", || placed_boxes(&shapes, &keys, &locals, &placements));
    let mut lists: Vec<Option<builder::FResult<Lists>>> = (0..bodies.len()).map(|_| None).collect();
    if level == Level::Detail {
        let live: Vec<usize> = (0..bodies.len()).filter(|&i| shapes[i].is_some()).collect();
        let live_shapes: Vec<&Shape> = live.iter().filter_map(|&i| shapes[i]).collect();
        let groups = crate::par::share_groups(&live_shapes);
        let work = crate::par::Shared((bodies, &live, crate::heartbeat::current()));
        let found = crate::bench::phase("inspect_detail", || {
            crate::par::map_grouped(&groups, move |k| {
                let (bodies, live, beat) = work.get();
                if let Some(b) = beat {
                    b();
                }
                let b = &bodies[live[k]];
                b.shape.map(|s| detail_lists(s, &b.id, max_faces, max_edges))
            })
        });
        for (k, l) in found {
            lists[live[k]] = l;
        }
    }
    let mut out = Vec::with_capacity(bodies.len());
    for (i, b) in bodies.iter().enumerate() {
        let Some(local) = &locals[i] else {
            out.push(json!({"id": b.id, "name": b.name, "empty": true}));
            continue;
        };
        let m = &placements[i];
        let (mut vol, mut area, mut com) = (Value::Null, Value::Null, Value::Null);
        if let Some((v, c)) = local.volume {
            if v.abs() > 1e-12 {
                vol = r6(v.abs());
                com = r3(place_point(m, c));
            }
        }
        if let Some((a, c)) = local.area {
            area = r6(a);
            if com.is_null() {
                com = r3(place_point(m, c));
            }
        }
        let bb = boxes[i].unwrap_or([0.0; 6]);
        let mut entry = Map::new();
        entry.insert("id".into(), b.id.clone());
        entry.insert("name".into(), b.name.clone());
        entry.insert(
            "bbox".into(),
            json!({
                "min": r3([bb[0], bb[1], bb[2]]),
                "max": r3([bb[3], bb[4], bb[5]]),
                "size": r3([bb[3] - bb[0], bb[4] - bb[1], bb[5] - bb[2]]),
            }),
        );
        entry.insert("volume".into(), vol);
        entry.insert("area".into(), area);
        entry.insert("centerOfMass".into(), com);
        entry.insert("faceCount".into(), json!(local.faces));
        entry.insert("edgeCount".into(), json!(local.edges));
        entry.insert("solidCount".into(), json!(local.solids));
        if let Some(why) = local.sound.fault() {
            entry.insert("fault".into(), json!(why));
        } else if local.sound.inside_out() {
            entry.insert("insideOut".into(), json!(true));
        }
        match level {
            Level::Plain => {}
            Level::Summary => {
                let census: Vec<Value> = local.surfaces.iter().map(|(n, c)| json!([n, c])).collect();
                entry.insert("surfaces".into(), Value::Array(census));
                entry.insert("wraps".into(), json!(local.wraps));
                entry.insert("seams".into(), json!(local.seams));
                entry.insert("openEdges".into(), json!(local.open));
            }
            Level::Detail => {
                if let Some(l) = lists[i].take() {
                    let (face_list, edge_list) = l?;
                    let (nf, ne) = (face_list.len(), edge_list.len());
                    entry.insert("faces".into(), Value::Array(face_list));
                    entry.insert("edges".into(), Value::Array(edge_list));
                    if local.faces > nf || local.edges > ne {
                        entry.insert("truncated".into(), json!({"faces": local.faces - nf, "edges": local.edges - ne}));
                    }
                }
            }
        }
        out.push(Value::Object(entry));
    }
    Ok(out)
}

pub(crate) fn cap(req: &Map<String, Value>, key: &str, default: usize) -> usize {
    match req.get(key) {
        None | Some(Value::Null) => default,
        Some(v) => v.as_f64().map_or(default, |x| if x < 0.0 { 0 } else { x.trunc() as usize }),
    }
}

pub fn inspect_result(req: &Map<String, Value>, watch: &dyn Watch) -> JobResult {
    let _beat = crate::heartbeat::install(watch.heartbeat());
    let (_, r) = match rebuild_request(req, watch) {
        Ok(x) => x,
        Err(e) => return e,
    };
    let detail = req.get("detail").map_or(true, |v| fundacad_protocol::pyjson::truthy(Some(v)));
    let level = if detail {
        Level::Detail
    } else if fundacad_protocol::pyjson::truthy(req.get("summary")) {
        Level::Summary
    } else {
        Level::Plain
    };
    let want: Option<HashSet<String>> = req
        .get("bodies")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
        .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect());
    let live: Vec<InspectBody<'_>> = r
        .bodies
        .iter()
        .filter(|b| want.as_ref().map_or(true, |w| w.contains(&b.id) || w.contains(&b.name)))
        .map(InspectBody::built)
        .collect();
    let bodies = match inspect_bodies_at(&live, level, cap(req, "maxFaces", MAX_FACES), cap(req, "maxEdges", MAX_EDGES))
    {
        Ok(b) => b,
        Err(e) => return error_result(&fail_text(&e)),
    };
    let mut m = Map::new();
    m.insert("bodies".into(), Value::Array(bodies));
    m.insert("errors".into(), Value::Array(r.errors.iter().map(FeatureError::wire).collect()));
    let mut unknown: Vec<&String> =
        want.iter().flatten().filter(|w| !r.bodies.iter().any(|b| &b.id == *w || &b.name == *w)).collect();
    if !unknown.is_empty() {
        unknown.sort();
        m.insert("unknown".into(), json!(unknown));
        m.insert("have".into(), Value::Array(r.bodies.iter().map(|b| json!({"id": b.id, "name": b.name})).collect()));
    }
    JobResult::Json(m)
}

pub(crate) fn fail_text(f: &builder::Fail) -> String {
    match f {
        builder::Fail::Value { message, .. } => message.clone(),
        builder::Fail::Missing(k) => format!("'{k}'"),
        builder::Fail::Internal(n) => n.clone(),
    }
}

pub(crate) fn overlap(a: &[f64; 6], b: &[f64; 6], tol: f64) -> bool {
    a[0] <= b[3] + tol
        && a[3] >= b[0] - tol
        && a[1] <= b[4] + tol
        && a[4] >= b[1] - tol
        && a[2] <= b[5] + tol
        && a[5] >= b[2] - tol
}

/// The distance and a nearest point on each shape.
pub fn min_distance(a: &Shape, b: &Shape) -> Option<(f64, [f64; 3], [f64; 3])> {
    let d = a.distance(b, 0.0).ok()?;
    let s = d.solutions.first()?;
    Some((d.value, s.on_first.point.to_array(), s.on_second.point.to_array()))
}

enum Clash {
    Overlap(Value),
    Near(Value),
    Clear,
}

/// Common runs on copies: BOPAlgo may raise its arguments' tolerances in place and meshing the result
/// writes into faces it kept, so two pairs sharing a body cannot run at once on the originals.
fn clash(a: &BuiltBody, b: &BuiltBody, material: (&Shape, &Shape), threshold: Option<f64>) -> Clash {
    let common = kernel::copy(material.0)
        .and_then(|ca| kernel::copy(material.1).and_then(|cb| kernel::boolean_op(&ca, &[&cb], BoolKind::Common)))
        .ok();
    let vol = common.as_ref().map_or(0.0, |c| kernel::volume(c).abs());
    match common {
        Some(c) if vol > 1e-6 => {
            let bb = bbox(&c);
            let mut entry = json!({
                "a": a.id, "b": b.id, "aName": a.name, "bName": b.name,
                "volume": vol,
                "bbox": {"min": [bb[0], bb[1], bb[2]], "max": [bb[3], bb[4], bb[5]]},
            });
            let access = MeshAccess::new(&c);
            let t = tessellate(
                &c,
                &access,
                MeshParams {
                    linear: 0.25,
                    angular: 0.6,
                    interior: 1.0,
                    relative: false,
                    display: false,
                    force_remesh: false,
                },
            );
            if let Value::Object(m) = &mut entry {
                m.insert("positions".into(), json!(t.positions));
                m.insert("indices".into(), json!(t.indices));
            }
            Clash::Overlap(entry)
        }
        _ => match threshold.and_then(|t| min_distance(&a.shape, &b.shape).filter(|(d, _, _)| *d <= t)) {
            Some((d, pa, pb)) => Clash::Near(json!({
                "a": a.id, "b": b.id, "aName": a.name, "bName": b.name,
                "distance": d, "pointA": pa, "pointB": pb,
            })),
            None => Clash::Clear,
        },
    }
}

/// At most `max_ops` candidate pairs, run on the engine's threads and reported in row order. A body that
/// is not closed solids goes under `unchecked` untested, its common would come back wrong without an error.
pub fn interference(
    bodies: &[BuiltBody],
    clearance: Option<f64>,
    max_ops: usize,
    watch: &dyn Watch,
) -> Map<String, Value> {
    let boxes: Vec<[f64; 6]> = bodies.iter().map(|b| bbox(&b.shape)).collect();
    let threshold = clearance.filter(|t| *t > 0.0);
    let reject = threshold.unwrap_or(1e-6);
    let mut candidates = Vec::new();
    let mut truncated = false;
    'rows: for i in 0..bodies.len() {
        for j in i + 1..bodies.len() {
            if !overlap(&boxes[i], &boxes[j], reject) {
                continue;
            }
            if candidates.len() >= max_ops {
                truncated = true;
                break 'rows;
            }
            candidates.push((i, j));
        }
    }
    // Only the bodies of a candidate pair are judged: one whose box clears
    // every other overlaps none of them, whatever it is.
    let beat = crate::heartbeat::current();
    let mut material: Vec<Option<Result<Cow<'_, Shape>, String>>> = bodies.iter().map(|_| None).collect();
    for &(i, j) in &candidates {
        for k in [i, j] {
            if material[k].is_none() {
                material[k] = Some(soundness::material(&bodies[k].shape));
                if let Some(b) = &beat {
                    b();
                }
            }
        }
    }
    let cancel = watch.cancel_token();
    // A pair's common is one silent kernel call and the sweep has no feature or
    // body to report, so without beats the engine ends it as stalled a minute in.
    let work = crate::par::Shared((bodies, &candidates, &material, beat));
    let found = crate::heartbeat::while_running(SLOW_PAIR_BEATS, || {
        crate::par::map_indexed(candidates.len(), move |k| {
            if cancel.as_ref().is_some_and(|c| c.is_cancelled()) {
                return Clash::Clear;
            }
            let (bodies, candidates, material, beat) = work.get();
            let (i, j) = candidates[k];
            let hit = match (&material[i], &material[j]) {
                (Some(Ok(a)), Some(Ok(b))) => clash(&bodies[i], &bodies[j], (a.as_ref(), b.as_ref()), threshold),
                _ => Clash::Clear,
            };
            if let Some(b) = beat {
                b();
            }
            hit
        })
    });
    let (mut pairs, mut clearances) = (Vec::new(), Vec::new());
    for c in found {
        match c {
            Clash::Overlap(v) => pairs.push(v),
            Clash::Near(v) => clearances.push(v),
            Clash::Clear => {}
        }
    }
    let mut res = Map::new();
    res.insert("pairs".into(), Value::Array(pairs));
    if threshold.is_some() {
        res.insert("clearances".into(), Value::Array(clearances));
    }
    let unchecked: Vec<Value> = bodies
        .iter()
        .zip(&material)
        .filter_map(|(b, m)| match m {
            Some(Err(why)) => Some(json!({"id": b.id, "name": b.name, "reason": why})),
            _ => None,
        })
        .collect();
    if !unchecked.is_empty() {
        let judged = |k: usize| matches!(material[k], Some(Ok(_)));
        let skipped = candidates.iter().filter(|&&(i, j)| !(judged(i) && judged(j))).count();
        res.insert("unchecked".into(), Value::Array(unchecked));
        res.insert("uncheckedPairs".into(), json!(skipped));
    }
    if truncated {
        res.insert("truncated".into(), json!(true));
        res.insert(
            "message".into(),
            json!(format!(
                "Stopped after checking {max_ops} candidate pairs; pick a smaller set of bodies for a full sweep."
            )),
        );
    }
    res
}

pub fn interference_result(req: &Map<String, Value>, watch: &dyn Watch) -> JobResult {
    let _beat = crate::heartbeat::install(watch.heartbeat());
    let (_, r) = match rebuild_request(req, watch) {
        Ok(x) => x,
        Err(e) => return e,
    };
    if r.bodies.is_empty() {
        if let Some(e) = r.errors.first() {
            let mut m = Map::new();
            m.insert("error".into(), e.wire());
            return JobResult::Json(m);
        }
    }
    let clearance = req.get("clearance").and_then(Value::as_f64);
    // `bodies` narrows the sweep to the ones named, by id or by name, which is
    // what checks one mechanism's parts without paying for every other pair.
    let want: Option<Vec<&str>> = req
        .get("bodies")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
        .map(|a| a.iter().filter_map(Value::as_str).collect());
    let mut picked = r.bodies;
    if let Some(w) = &want {
        picked.retain(|b| w.contains(&b.id.as_str()) || w.contains(&b.name.as_str()));
    }
    let mut out = interference(&picked, clearance, MAX_INTERFERENCE_OPS, watch);
    if want.is_some() {
        out.insert(
            "checked".into(),
            Value::Array(picked.iter().map(|b| json!({"id": b.id, "name": b.name})).collect()),
        );
    }
    // A feature that failed changes which bodies there are to check, so a
    // clash report that hid it would answer a different question.
    if !r.errors.is_empty() {
        out.insert("errors".into(), Value::Array(r.errors.iter().map(FeatureError::wire).collect()));
    }
    JobResult::Json(out)
}

#[cfg(test)]
#[path = "inspect_locals_tests.rs"]
mod locals_tests;
