//! The viewport mesh of a body in the protocol v2 payload shape, with payload caches behind `PayloadCache`.

pub mod edges;
pub mod flat;
pub mod passes;
pub mod profile;
pub mod tessellate;

pub use edges::{edge_polylines, edge_walk, EdgeLine, WalkedEdge};
pub use profile::{effective_tolerance, viewport_profile, ViewportProfile};
pub use tessellate::{mesh_bbox, tessellate, MeshParams, Tessellation};

use blake2::digest::{Update, VariableOutput};
use blake2::Blake2bVar;
use fundacad_protocol::{Edge, FullBody, MeshResult, WireBody};
use opencascade::mesh_access::MeshAccess;
use opencascade::primitives::Shape;
use serde_json::{json, Map, Value};
use std::sync::Arc;

/// Bump whenever the payload changes for the same input, it keys the mesh artifact cache.
pub const CODE_VERSION: u32 = 14;

/// An edge's cross curvature (per mm) is sent above this: below it no fillet radius reaches the G2 and G3 bound.
const CURVATURE_SENT: f64 = 1e-12;

#[derive(Default)]
pub struct MeshBody<'a> {
    pub id: String,
    pub name: String,
    pub shape: Option<&'a Shape>,
    /// The owning feature id per face, in face order; empty for all null.
    pub face_owners: Vec<Value>,
    /// Face fingerprint to owning feature, read when `face_owners` is empty.
    pub owner_map: Option<&'a std::collections::HashMap<String, String>>,
    /// What `owner_map` gives each face, when the builder already worked it out for this shape.
    pub owner_list: Option<&'a [Option<String>]>,
    pub node_ref: Option<Value>,
    pub face_colors: Option<Value>,
    pub part_color: Option<Value>,
    /// `Body::identity`, what the in-memory payload cache matches on.
    pub identity: Option<(u64, u64)>,
    /// Mesh pass specs a plugin stashed on the body, displaced at tessellation time.
    pub mesh_passes: Vec<Value>,
    /// The content key of the checkpoint blob this shape was stored under.
    pub mesh_key: Option<String>,
    pub scan: bool,
    /// A coarse mesh will do for now, see [`DRAFT`].
    pub draft: bool,
}

impl MeshBody<'_> {
    /// Mesh passes can dominate an edit even on a plane, where relaxing OCCT's angle saves nothing.
    fn preview_passes(&self) -> bool {
        self.draft && !self.mesh_passes.is_empty()
    }
}

/// Set on a reply that holds a draft, so the client asks again for the full mesh.
pub const DRAFT: &str = "draft";

/// Whether `shape` holds the mesh of a draft.
pub fn is_drafted(shape: &Shape) -> bool {
    opencascade::mesh_access::spline_spans(shape) >= profile::DRAFT_SPANS
        && MeshAccess::new(shape).stored_angle() >= profile::DRAFT_ANG_TOL
}

/// A store of built payloads, consulted before a body is meshed. What it
/// returns and stores has the envelope keys stripped.
pub trait PayloadCache {
    fn get(&mut self, body: &MeshBody<'_>, tolerance: f64, profile: ViewportProfile) -> Option<Cached>;
    fn put(
        &mut self,
        body: &MeshBody<'_>,
        tolerance: f64,
        profile: ViewportProfile,
        payload: FullBody,
        etag: &str,
        build: std::time::Duration,
    );
}

/// A stored payload with the `etag_with` it was stored under, valid while the hit key matches.
pub struct Cached {
    pub etag: String,
    pub payload: Arc<FullBody>,
}

enum Built {
    Fresh(FullBody),
    Hit(Cached),
}

pub struct NoPayloadCache;

impl PayloadCache for NoPayloadCache {
    fn get(&mut self, _: &MeshBody<'_>, _: f64, _: ViewportProfile) -> Option<Cached> {
        None
    }
    fn put(&mut self, _: &MeshBody<'_>, _: f64, _: ViewportProfile, _: FullBody, _: &str, _: std::time::Duration) {}
}

pub const ENVELOPE_KEYS: [&str; 7] = ["id", "name", "etag", "nodeRef", "faceColors", "partColor", "scan"];

/// The payload without its envelope, the part a cache may share between bodies.
pub fn strip_envelope(full: &FullBody) -> FullBody {
    let mut out = full.clone();
    for k in ENVELOPE_KEYS {
        out.fields.shift_remove(k);
    }
    out
}

fn with_envelope(body: &MeshBody<'_>, payload: FullBody) -> FullBody {
    let tag = etag_with(&payload, pass_key(body).as_deref());
    with_etag(body, payload, &tag)
}

fn with_etag(body: &MeshBody<'_>, payload: FullBody, tag: &str) -> FullBody {
    let mut out = payload;
    let mut fields = envelope(body, tag);
    fields.extend(std::mem::take(&mut out.fields));
    out.fields = fields;
    out
}

/// The full payload of one body, meshed at the wire `tolerance` under
/// `profile`, with null face owners.
pub fn body_payload(shape: &Shape, id: &str, name: &str, tolerance: f64, profile: ViewportProfile) -> FullBody {
    body_payload_for(
        &MeshBody { id: id.into(), name: name.into(), shape: Some(shape), ..Default::default() },
        shape,
        tolerance,
        profile,
        false,
    )
}

/// One body's payload as a reply meshes it, from its face tier fitted to `budget` wire bytes.
pub fn fitted_body_payload(
    shape: &Shape,
    id: &str,
    name: &str,
    tolerance: f64,
    profile: ViewportProfile,
    budget: usize,
) -> FullBody {
    let body = MeshBody { id: id.into(), name: name.into(), shape: Some(shape), ..Default::default() };
    let faces = crate::kernel::count(shape, crate::kernel::Kind::Face);
    fitted(&body, shape, faces, tolerance, profile, budget, &|| false)
}

fn fitted(
    body: &MeshBody<'_>,
    shape: &Shape,
    faces: usize,
    tolerance: f64,
    profile: ViewportProfile,
    budget: usize,
    stopped: &dyn Fn() -> bool,
) -> FullBody {
    profile::fit(profile, faces, budget, stopped, |p, clean| {
        let b = body_payload_for(body, shape, tolerance, p, clean);
        let size = b.wire_size();
        (b, size)
    })
}

fn body_payload_for(
    body: &MeshBody<'_>,
    shape: &Shape,
    tolerance: f64,
    profile: ViewportProfile,
    clean: bool,
) -> FullBody {
    let access = crate::bench::phase("mesh_access", || MeshAccess::new(shape));
    let claims = crate::bench::phase("resolve_passes", || PassClaims::resolve(shape, &body.mesh_passes));
    let tess = claims.tessellate(
        shape,
        &access,
        MeshParams {
            linear: effective_tolerance(tolerance, profile.size_scale),
            angular: profile.angular,
            interior: profile.interior(),
            relative: true,
            // A displaced face's shading lives in its normals, so a pass keeps
            // them even on the coarse large-document tiers.
            display: profile.display_normals() || !claims.is_empty(),
            // BRepMesh keeps a stored mesh finer than asked, so a coarser retry has to clear it.
            force_remesh: clean,
        },
        if body.preview_passes() { DRAFT_DENSITY_CAP } else { VIEWPORT_DENSITY_CAP },
    );
    let lines = crate::bench::phase("edges", || edge_polylines(&access));
    let from_map: Vec<Value> = match (body.owner_list, body.owner_map) {
        (Some(listed), _) if body.face_owners.is_empty() => {
            listed.iter().map(|o| o.clone().map_or(Value::Null, Value::String)).collect()
        }
        (None, Some(owners)) if body.face_owners.is_empty() => crate::bench::phase("owner_keys", || {
            let faces = crate::kernel::subshapes(shape, crate::kernel::Kind::Face);
            let work = crate::par::Shared(&faces);
            crate::par::map_indexed(faces.len(), move |i| crate::builder::owners::face_key(&work.get()[i]))
                .into_iter()
                .map(|k| k.and_then(|k| owners.get(&k)).map_or(Value::Null, |o| Value::String(o.clone())))
                .collect()
        }),
        _ => Vec::new(),
    };
    let listed = if from_map.is_empty() { &body.face_owners } else { &from_map };
    let face_owners: Vec<Value> =
        (0..access.face_count()).map(|i| listed.get(i).cloned().unwrap_or(Value::Null)).collect();
    let face_count = tess.face_ids.iter().max().map_or(0, |m| m + 1);
    let bbox = bbox_value(mesh_bbox(shape, &tess.positions));

    let mut b = FullBody {
        positions: tess.positions.iter().map(|&v| v as f32).collect(),
        normals: tess.normals.as_ref().map(|n| n.iter().map(|&v| v as f32).collect()),
        uvs: tess.uvs,
        indices: tess.indices,
        face_ids: tess.face_ids,
        edges: lines
            .into_iter()
            .map(|l| Edge {
                points: l.points.iter().map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]).collect(),
                smooth: l.smooth,
                curvature: (l.curvature > CURVATURE_SENT).then_some([l.curvature as f32, l.chord_curvature as f32]),
            })
            .collect(),
        ..Default::default()
    };
    // The mesh keys hold placeholders so they keep the Python engine's key order.
    let mut payload = Map::new();
    payload.insert("positions".into(), Value::Null);
    payload.insert("indices".into(), Value::Null);
    payload.insert("faceIds".into(), Value::Null);
    payload.insert("faceOwners".into(), Value::Array(face_owners));
    payload.insert("edges".into(), Value::Null);
    payload.insert("faceCount".into(), face_count.into());
    payload.insert("bbox".into(), bbox);
    let bands = crate::bench::phase("face_bands", || crate::faces::face_bands(shape));
    if !bands.is_empty() {
        payload.insert("faceBands".into(), serde_json::json!(bands));
    }
    if !claims.is_empty() {
        if let Some(slots) = passes::face_color_slots(access.face_count(), |k| claims.spec(k)) {
            payload.insert("faceColorSlots".into(), Value::Array(slots));
        }
    }
    if b.normals.is_some() {
        payload.insert("normals".into(), Value::Null);
    }
    if b.uvs.is_some() {
        payload.insert("uvs".into(), Value::Null);
    }
    let mut failed = claims.failures();
    if face_count == 0 {
        failed.push(serde_json::json!({ FACELESS: "" }));
    }
    if !failed.is_empty() {
        payload.insert(PASS_ERRORS.into(), Value::Array(failed));
    }
    let sound = crate::bench::phase("soundness", || crate::soundness::of(shape));
    let fault = sound.fault().or_else(|| sound.inside_out().then(|| crate::soundness::INSIDE_OUT.to_owned()));
    if let Some(why) = fault {
        payload.insert("fault".into(), Value::String(why));
    }
    b.fields = payload;
    with_envelope(body, b)
}

/// The payload key a body's mesh pass failures ride on, through the mesh cache
/// up to `mesh_result_full`, which lifts them off the bodies to the reply.
pub const PASS_ERRORS: &str = "passErrors";

/// The entry under `PASS_ERRORS` of a body none of whose faces kept a triangle, its value the body's id.
pub const FACELESS: &str = "faceless";

/// A displaced face's triangle budget on screen, an export gets `export::EXPORT_DENSITY_CAP_PER_FACE`.
pub const VIEWPORT_DENSITY_CAP: u32 = 80_000;

/// Keep displacement work down until edits pause. The plugin can still request fewer triangles.
const DRAFT_DENSITY_CAP: u32 = 8_000;

/// The faces of a body its mesh passes claim, resolved against the final
/// shape. Empty without the plugin host or without a pass.
pub struct PassClaims {
    faces: Vec<Shape>,
    #[cfg(feature = "plugins")]
    claims: std::collections::HashMap<usize, crate::plugins::PassClaim>,
    #[cfg(feature = "plugins")]
    failures: std::sync::Mutex<Vec<crate::plugins::PassFailure>>,
    /// The job's cancel, taken on the thread that resolved, since the faces displace on the pool's threads.
    #[cfg(feature = "plugins")]
    cancel: Option<fundacad_protocol::CancelToken>,
}

impl PassClaims {
    pub fn resolve(shape: &Shape, specs: &[Value]) -> PassClaims {
        #[cfg(feature = "plugins")]
        {
            if specs.is_empty() {
                return PassClaims {
                    faces: Vec::new(),
                    claims: Default::default(),
                    failures: Default::default(),
                    cancel: None,
                };
            }
            let cancel = crate::cancel::token();
            let faces = crate::kernel::subshapes(shape, crate::kernel::Kind::Face);
            let (claims, failed) = crate::plugins::claim_faces(shape, &faces, specs, cancel.as_ref());
            PassClaims { faces, claims, failures: std::sync::Mutex::new(failed), cancel }
        }
        #[cfg(not(feature = "plugins"))]
        {
            let _ = (shape, specs);
            PassClaims { faces: Vec::new() }
        }
    }

    pub fn is_empty(&self) -> bool {
        #[cfg(feature = "plugins")]
        {
            self.claims.is_empty()
        }
        #[cfg(not(feature = "plugins"))]
        {
            true
        }
    }

    /// The spec that claimed face `k`.
    pub fn spec(&self, k: usize) -> Option<&Value> {
        #[cfg(feature = "plugins")]
        {
            self.claims.get(&k).map(|c| &c.spec)
        }
        #[cfg(not(feature = "plugins"))]
        {
            let _ = k;
            None
        }
    }

    /// Face `k` displaced by the pass that claimed it.
    pub fn displace(&self, k: usize, density_cap: u32, split_creases: bool) -> Option<passes::FaceMesh> {
        #[cfg(feature = "plugins")]
        {
            let claim = self.claims.get(&k)?;
            match crate::plugins::displace_face(
                self.faces.get(k)?,
                claim,
                density_cap,
                split_creases,
                self.cancel.as_ref(),
            ) {
                Ok(m) => Some(m),
                Err(None) => None,
                Err(Some(f)) => {
                    if let Ok(mut all) = self.failures.lock() {
                        all.push(f);
                    }
                    None
                }
            }
        }
        #[cfg(not(feature = "plugins"))]
        {
            let _ = (k, density_cap, split_creases, &self.faces);
            None
        }
    }

    /// The faces a pass could not texture so far, one entry per feature in the
    /// order they first failed, as `{feature_id, message, faces}`.
    pub fn failures(&self) -> Vec<Value> {
        #[cfg(feature = "plugins")]
        {
            let all = self.failures.lock().map(|f| f.clone()).unwrap_or_default();
            let mut out: Vec<(Option<String>, String, usize)> = Vec::new();
            for f in all {
                match out.iter_mut().find(|o| o.0 == f.feature_id) {
                    Some(o) => o.2 += 1,
                    None => out.push((f.feature_id, f.message, 1)),
                }
            }
            out.into_iter()
                .map(|(id, message, faces)| serde_json::json!({"feature_id": id, "message": message, "faces": faces}))
                .collect()
        }
        #[cfg(not(feature = "plugins"))]
        {
            Vec::new()
        }
    }

    /// Mesh `shape` with the claimed faces displaced.
    pub fn tessellate(&self, shape: &Shape, access: &MeshAccess, params: MeshParams, density_cap: u32) -> Tessellation {
        if self.is_empty() {
            return tessellate(shape, access, params);
        }
        let split = params.display;
        let d = |k: usize| self.displace(k, density_cap, split);
        tessellate::tessellate_with(shape, access, params, Some(&d))
    }
}

/// `id`, `name`, `etag` and the envelope keys that change without the geometry.
fn envelope(body: &MeshBody<'_>, etag: &str) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("id".into(), body.id.clone().into());
    m.insert("name".into(), body.name.clone().into());
    m.insert("etag".into(), etag.into());
    if let Some(v) = body.node_ref.as_ref().filter(|v| truthy(v)) {
        m.insert("nodeRef".into(), v.clone());
    }
    if let Some(v) = body.face_colors.as_ref().filter(|v| truthy(v)) {
        m.insert("faceColors".into(), v.clone());
    }
    if let Some(v) = body.part_color.as_ref().filter(|v| truthy(v)) {
        m.insert("partColor".into(), v.clone());
    }
    if body.scan {
        m.insert("scan".into(), true.into());
    }
    m
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

fn bbox_value(bb: Option<([f64; 3], [f64; 3])>) -> Value {
    match bb {
        Some((min, max)) => json!({"min": min, "max": max}),
        None => Value::Null,
    }
}

/// blake2b-128 of everything the payload carries as 32 hex digits, so it survives a worker restart.
/// Envelope keys (`id`, `name`, `nodeRef`, colours) are not part of it.
pub fn etag(body: &FullBody) -> String {
    etag_with(body, None)
}

/// The specs and code version of each pass that will displace the body, so a plugin that changes its
/// algorithm is never served the previous version's mesh.
pub fn pass_key(body: &MeshBody<'_>) -> Option<String> {
    #[cfg(feature = "plugins")]
    {
        crate::plugins::pass_cache_key(&body.mesh_passes)
    }
    #[cfg(not(feature = "plugins"))]
    {
        (!body.mesh_passes.is_empty()).then(|| Value::Array(body.mesh_passes.clone()).to_string())
    }
}

thread_local! {
    static HASHED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many etags this thread has hashed, so a test can see a cached body was not hashed again.
#[doc(hidden)]
pub fn etags_hashed() -> usize {
    HASHED.with(std::cell::Cell::get)
}

/// `etag`, with the mesh passes mixed in.
pub fn etag_with(body: &FullBody, passes: Option<&str>) -> String {
    HASHED.with(|n| n.set(n.get() + 1));
    let mut h = match Blake2bVar::new(16) {
        Ok(h) => h,
        Err(_) => return String::new(),
    };
    let mut section = |tag: &[u8], len: usize, bytes: &mut dyn Iterator<Item = [u8; 4]>| {
        h.update(tag);
        h.update(&(len as u64).to_le_bytes());
        for b in bytes {
            h.update(&b);
        }
    };
    section(b"positions", body.positions.len(), &mut body.positions.iter().map(|v| v.to_le_bytes()));
    let normals = body.normals.as_deref().unwrap_or(&[]);
    section(
        if body.normals.is_some() { b"normals" } else { b"no-normals" },
        normals.len(),
        &mut normals.iter().map(|v| v.to_le_bytes()),
    );
    if let Some(uvs) = &body.uvs {
        section(b"uvs", uvs.len(), &mut uvs.iter().map(|v| v.to_le_bytes()));
    }
    section(b"indices", body.indices.len(), &mut body.indices.iter().map(|v| v.to_le_bytes()));
    section(b"faceIds", body.face_ids.len(), &mut body.face_ids.iter().map(|v| v.to_le_bytes()));
    for e in &body.edges {
        section(
            match (e.smooth, e.curvature) {
                (true, _) => b"edge-smooth",
                (false, Some(_)) => b"edge-curved",
                (false, None) => b"edge",
            },
            e.points.len(),
            &mut e.points.iter().flatten().chain(e.curvature.iter().flatten()).map(|v| v.to_le_bytes()),
        );
    }
    let mut rest = body.fields.clone();
    for k in ENVELOPE_KEYS {
        rest.shift_remove(k);
    }
    h.update(Value::Object(rest).to_string().as_bytes());
    if let Some(passes) = passes {
        h.update(b"passes");
        h.update(passes.as_bytes());
    }
    let mut out = [0u8; 16];
    if h.finalize_variable(&mut out).is_err() {
        return String::new();
    }
    out.iter().map(|b| format!("{b:02x}")).collect()
}

/// Union of per-body `{"min", "max"}` boxes, null when there are none.
pub fn union_bbox<'a>(boxes: impl IntoIterator<Item = &'a Value>) -> Value {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let mut any = false;
    for bb in boxes {
        let (Some(lo), Some(hi)) = (bb.get("min"), bb.get("max")) else {
            continue;
        };
        any = true;
        for k in 0..3 {
            min[k] = min[k].min(lo[k].as_f64().unwrap_or(f64::INFINITY));
            max[k] = max[k].max(hi[k].as_f64().unwrap_or(f64::NEG_INFINITY));
        }
    }
    if any {
        json!({"min": min, "max": max})
    } else {
        Value::Null
    }
}

/// One profile for the whole reply, shapeless bodies left out, a stub where the client holds the etag.
/// The builder's own keys (`bodyIds`, `datumPlanes`, errors) are the caller's to add.
pub fn mesh_result(bodies: &[MeshBody<'_>], tolerance: f64, known: &Map<String, Value>) -> MeshResult {
    mesh_result_full(bodies, tolerance, known, &mut NoPayloadCache, &mut |_, _| {})
}

/// `mesh_result` reporting each body as it starts, which is what keeps the
/// stall watchdog off a long meshing pass.
pub fn mesh_result_watched(
    bodies: &[MeshBody<'_>],
    tolerance: f64,
    known: &Map<String, Value>,
    on_body: &mut dyn FnMut(usize, usize),
) -> MeshResult {
    mesh_result_full(bodies, tolerance, known, &mut NoPayloadCache, on_body)
}

/// `mesh_result`, reusing the payloads `cache` holds.
pub fn mesh_result_cached(
    bodies: &[MeshBody<'_>],
    tolerance: f64,
    known: &Map<String, Value>,
    cache: &mut dyn PayloadCache,
) -> MeshResult {
    mesh_result_full(bodies, tolerance, known, cache, &mut |_, _| {})
}

/// The cache is read and written here in body order so cached and fresh runs agree, misses mesh on other
/// threads. `on_body(done, total)` counts only the misses, a hit is not meshing and a cache full of them
/// reports nothing, so the stall watchdog gets a beat per hit instead.
fn built_payloads(
    bodies: &[MeshBody<'_>],
    tolerance: f64,
    profile: ViewportProfile,
    cache: &mut dyn PayloadCache,
    on_body: &mut dyn FnMut(usize, usize),
) -> (Vec<Option<Built>>, bool) {
    let mut out: Vec<Option<Built>> = Vec::with_capacity(bodies.len());
    let mut misses: Vec<usize> = Vec::new();
    let ticked = std::sync::atomic::AtomicUsize::new(0);
    let faces: Vec<usize> =
        bodies.iter().map(|b| b.shape.map_or(0, |s| crate::kernel::count(s, crate::kernel::Kind::Face))).collect();
    // A fitted payload is cached under its body's starting guess, the profile known before meshing.
    let mut profiles: Vec<ViewportProfile> = faces.iter().map(|&n| profile.for_faces(n)).collect();
    let mut drafted = vec![false; bodies.len()];
    let mut preview_passes = false;
    for (i, body) in bodies.iter().enumerate() {
        let mut cached = body.shape.and_then(|_| cache.get(body, tolerance, profiles[i]));
        if let (None, true, Some(shape), Some(p)) = (&cached, body.draft, body.shape, profiles[i].draft()) {
            if opencascade::mesh_access::spline_spans(shape) >= profile::DRAFT_SPANS {
                profiles[i] = p;
                drafted[i] = true;
                if !body.preview_passes() {
                    cached = cache.get(body, tolerance, p);
                }
            }
        }
        let cached = cached.map(Built::Hit);
        if cached.is_none() && body.shape.is_some() {
            preview_passes |= body.preview_passes();
            misses.push(i);
        } else {
            crate::heartbeat::beat();
        }
        out.push(cached);
    }
    // The pool's threads do not carry this thread's token, and a big model meshes for many seconds after a cancel.
    let token = crate::cancel::token();
    let stopped = || token.as_ref().is_some_and(fundacad_protocol::CancelToken::is_cancelled);
    let total = misses.len();
    if total > 0 && !stopped() {
        on_body(0, total);
    }

    let tick = std::sync::Mutex::new(on_body);
    // The hook is thread local and the pool's threads would mesh a big body for minutes without a beat.
    let beat = crate::heartbeat::current();
    let mesh_one = |k: usize| {
        if stopped() {
            return None;
        }
        let _beat = crate::heartbeat::install(beat.clone());
        let _cancel = crate::cancel::install(token.clone());
        let i = misses[k];
        let body = &bodies[i];
        let shape = body.shape.expect("a miss has a shape");
        let began = std::time::Instant::now();
        let full = crate::bench::phase("body_payload", || {
            let profile = if drafted[i] { profiles[i] } else { profile };
            fitted(body, shape, faces[i], tolerance, profile, profile::SINGLE_BODY_BUDGET, &stopped)
        });
        let done = ticked.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if let Ok(mut t) = tick.lock() {
            t(done, total);
        }
        Some((full, began.elapsed()))
    };
    let made: Vec<(usize, Option<(FullBody, std::time::Duration)>)> = if crate::par::worth_it(misses.len()) {
        let shapes: Vec<&Shape> = misses.iter().filter_map(|&i| bodies[i].shape).collect();
        let groups = crate::bench::phase("share_groups", || crate::par::share_groups(&shapes));
        crate::bench::note("mesh_groups", groups.len());
        crate::bench::note("mesh_largest_group", groups.iter().map(Vec::len).max().unwrap_or(0));
        let work = crate::par::Shared(&mesh_one);
        crate::par::map_grouped(&groups, move |k| (work.get())(k))
    } else {
        (0..misses.len()).map(|k| (k, mesh_one(k))).collect()
    };
    // A body meshed past a cancel may hold faces a pass left flat, which must not be cached.
    if stopped() {
        return (out.iter().map(|_| None).collect(), false);
    }
    for (k, (full, took)) in made.into_iter().filter_map(|(k, m)| Some((k, m?))) {
        let i = misses[k];
        let tag = full.fields.get("etag").and_then(Value::as_str).unwrap_or_default();
        // The profile keys the base mesh, not a pass's triangle budget. Never cache a transient displacement.
        if !bodies[i].preview_passes() {
            cache.put(&bodies[i], tolerance, profiles[i], strip_envelope(&full), tag, took);
        }
        out[i] = Some(Built::Fresh(full));
    }
    (out, preview_passes || drafted.contains(&true))
}

/// A payload's failures as the reply takes them. A cached payload can be another body's, so the id goes in here.
fn failures_of(body: &MeshBody<'_>, failed: Vec<Value>) -> impl Iterator<Item = Value> {
    let id = Value::String(body.id.clone());
    failed.into_iter().map(move |mut f| {
        if let Some(of) = f.get_mut(FACELESS) {
            *of = id.clone();
        }
        f
    })
}

/// The payload loop, over `cache` and reporting each body to `on_body`.
pub fn mesh_result_full(
    bodies: &[MeshBody<'_>],
    tolerance: f64,
    known: &Map<String, Value>,
    cache: &mut dyn PayloadCache,
    on_body: &mut dyn FnMut(usize, usize),
) -> MeshResult {
    crate::par::configure_occt();
    let profile = viewport_profile(bodies.len());
    let mut out = Vec::new();
    let mut boxes = Vec::new();
    let (mut built, drafted) = built_payloads(bodies, tolerance, profile, cache, on_body);
    let mut failed = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        let mut full = match built[i].take() {
            None => continue,
            Some(Built::Fresh(full)) => full,
            // Read off the shared payload in the order the full path below takes them, so the reply bytes match.
            Some(Built::Hit(c)) if known.get(&body.id).and_then(Value::as_str) == Some(c.etag.as_str()) => {
                if let Some(Value::Array(f)) = c.payload.fields.get(PASS_ERRORS) {
                    failed.extend(failures_of(body, f.clone()));
                }
                boxes.push(c.payload.fields.get("bbox").cloned().unwrap_or(Value::Null));
                let mut stub = envelope(body, &c.etag);
                stub.insert("unchanged".into(), Value::Bool(true));
                out.push(WireBody::Stub(stub));
                continue;
            }
            Some(Built::Hit(c)) => with_etag(body, Arc::unwrap_or_clone(c.payload), &c.etag),
        };
        if let Some(Value::Array(f)) = full.fields.remove(PASS_ERRORS) {
            failed.extend(failures_of(body, f));
        }
        boxes.push(full.fields.get("bbox").cloned().unwrap_or(Value::Null));
        let tag = full.fields.get("etag").cloned().unwrap_or(Value::Null);
        if known.get(&body.id) == Some(&tag) {
            let mut stub = envelope(body, tag.as_str().unwrap_or_default());
            stub.insert("unchanged".into(), Value::Bool(true));
            out.push(WireBody::Stub(stub));
        } else {
            out.push(WireBody::Full(full));
        }
    }
    let mut fields = Map::new();
    fields.insert("protocol".into(), 2.into());
    fields.insert("bodies".into(), Value::Null);
    fields.insert("bbox".into(), union_bbox(&boxes));
    if !failed.is_empty() {
        fields.insert(PASS_ERRORS.into(), Value::Array(failed));
    }
    if drafted {
        fields.insert(DRAFT.into(), Value::Bool(true));
    }
    MeshResult { fields, bodies: out }
}
