//! The geometry engine's jobs, what `fundacad --engine` runs.

use fundacad_core::{qos, CadDocument};
use fundacad_engine::{error_result, JobContext, Jobs};
use fundacad_protocol::JobResult;
use serde_json::{Map, Value};

use crate::builder::{self, Watch};
use crate::cache::{self, RebuildCache};
use crate::reply::mesh_result;

#[derive(Default)]
pub struct GeomJobs;

struct EngineWatch<'a>(&'a JobContext);

impl Watch for EngineWatch<'_> {
    fn feature_started(&self, index: usize) {
        self.0.progress.feature(i64::try_from(index).unwrap_or(i64::MAX));
    }

    fn phase(&self, phase: i64) {
        self.0.progress.phase(phase);
    }

    fn meshing(&self, done: usize, total: usize) {
        self.0.progress.meshing(i64::try_from(done).unwrap_or(i64::MAX), i64::try_from(total).unwrap_or(i64::MAX));
    }

    fn cancelled(&self) -> bool {
        self.0.cancel.is_cancelled()
    }

    fn cancel_token(&self) -> Option<fundacad_protocol::CancelToken> {
        Some(self.0.cancel.clone())
    }

    fn draft(&self) -> bool {
        self.0.progress.draft.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn heartbeat(&self) -> Option<crate::heartbeat::Beat> {
        let progress = self.0.progress.clone();
        Some(std::sync::Arc::new(move || progress.tick()))
    }
}

pub fn rebuild_result(doc: &Value, tolerance: f64, known: &Map<String, Value>, watch: &dyn Watch) -> JobResult {
    rebuild_with(doc, tolerance, known, watch, None)
}

pub fn rebuild_result_cached(
    doc: &Value,
    tolerance: f64,
    known: &Map<String, Value>,
    watch: &dyn Watch,
    cache: &mut RebuildCache,
) -> JobResult {
    rebuild_with(doc, tolerance, known, watch, Some(cache))
}

fn rebuild_with(
    doc: &Value,
    tolerance: f64,
    known: &Map<String, Value>,
    watch: &dyn Watch,
    mut cache: Option<&mut RebuildCache>,
) -> JobResult {
    let started = std::time::Instant::now();
    let _beat = crate::heartbeat::install(watch.heartbeat());
    let _cancel = crate::cancel::install(watch.cancel_token());
    let typed: CadDocument = match CadDocument::from_value_lenient(doc) {
        Ok(d) => d,
        Err(e) => return error_result(&format!("the document does not parse: {e}")),
    };
    let built = match cache.as_deref_mut() {
        Some(c) => c.rebuild(&typed, doc, watch),
        None => builder::rebuild(&typed, doc, watch),
    };
    let Ok(mut r) = built else {
        return error_result("cancelled");
    };
    let mut owes = r.errors.iter().any(|e| e.searching);
    if let (true, false, Some(c)) = (owes, watch.draft(), cache.as_deref_mut()) {
        if c.settle(&typed, doc, watch, &mut r).is_err() {
            return error_result("cancelled");
        }
        owes = false;
    }
    if r.bodies.is_empty() {
        if let Some(first) = r.errors.first().filter(|_| r.skipped.is_empty()) {
            let mut m = Map::new();
            m.insert("error".into(), first.wire());
            return JobResult::Json(m);
        }
        return JobResult::Json(builder::result_fields(&typed, &r));
    }
    watch.phase(fundacad_protocol::build_phase::ASSEMBLING);
    let fields = builder::result_fields(&typed, &r);
    let mut timing = None;
    let meshed = match cache {
        Some(c) => {
            c.draft = watch.draft();
            let m = c.mesh(&r, tolerance, known, &mut |done, total| watch.meshing(done, total));
            timing = Some(crate::cache::timing::wire(&c.stats, doc, started.elapsed()));
            JobResult::Mesh(m)
        }
        None => mesh_result(&r.bodies, tolerance, known, watch),
    };
    watch.phase(fundacad_protocol::build_phase::ASSEMBLING);
    match meshed {
        JobResult::Mesh(mut mesh) => {
            let bbox = mesh.fields.get("bbox").cloned().unwrap_or(Value::Null);
            let failed = mesh.fields.remove(crate::mesh::PASS_ERRORS);
            let mut merged = fields;
            merged.insert("bbox".into(), bbox);
            if let Some(t) = timing {
                merged.insert("timing".into(), t);
            }
            if let Some(Value::Array(failed)) = failed {
                add_pass_errors(&mut merged, failed, &r, doc);
            }
            for (k, v) in mesh.fields {
                if !merged.contains_key(&k) {
                    merged.insert(k, v);
                }
            }
            // Asks the client for the full build, which searches.
            if owes {
                merged.insert(crate::mesh::DRAFT.into(), Value::Bool(true));
            }
            mesh.fields = merged;
            JobResult::Mesh(mesh)
        }
        other => other,
    }
}

/// The refusal of the blend `feature` of `document` with its search for a size that fits done, empty when it builds.
pub fn blend_fit_result(req: &Map<String, Value>, watch: &dyn Watch, cache: &mut RebuildCache) -> JobResult {
    let doc = req.get("document").unwrap_or(&Value::Null);
    let id = req.get("feature").and_then(Value::as_str).unwrap_or_default();
    let typed: CadDocument = match CadDocument::from_value_lenient(doc) {
        Ok(d) => d,
        Err(e) => return error_result(&format!("the document does not parse: {e}")),
    };
    match cache.refusal(&typed, doc, watch, id) {
        Ok(found) => JobResult::Json(found.map(|e| ("refusal".to_owned(), e.wire_full())).into_iter().collect()),
        Err(_) => error_result("cancelled"),
    }
}

/// Faces a mesh pass left plain become `featureErrors` of their features, so a texture that could
/// not apply raises the error notice although its feature built. So does a body that came out with no faces.
fn add_pass_errors(fields: &mut Map<String, Value>, failed: Vec<Value>, r: &builder::Rebuild, doc: &Value) {
    let mut errors = crate::faceless::errors(&failed, r, doc);
    let plain: Vec<builder::FeatureError> = failed
        .iter()
        .filter(|f| f.get(crate::mesh::FACELESS).is_none())
        .map(|f| {
            let faces = f.get("faces").and_then(Value::as_u64).unwrap_or(1);
            let message = f.get("message").and_then(Value::as_str).unwrap_or("the mesh pass failed");
            builder::FeatureError {
                feature_id: f.get("feature_id").and_then(Value::as_str).map(str::to_owned),
                message: if faces > 1 { format!("{message} ({faces} faces left plain)") } else { message.to_owned() },
                code: Some("mesh-pass".into()),
                detail: None,
                searching: false,
            }
        })
        .collect();
    errors.extend(plain);
    let Some(last) = errors.last() else {
        return;
    };
    if !fields.contains_key("featureError") {
        fields.insert("featureError".into(), last.wire());
    }
    let list = fields.entry("featureErrors").or_insert_with(|| Value::Array(Vec::new()));
    if let Value::Array(list) = list {
        list.extend(errors.iter().map(builder::FeatureError::wire_full));
    }
}

#[cfg(test)]
#[path = "jobs_release_tests.rs"]
mod release_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_meshed_body_beats_the_stall_watchdog() {
        let ctx = JobContext { cancel: Default::default(), progress: Default::default() };
        let doc = json!({"features": [
            {"id": "a", "type": "box", "length": 10, "width": 10, "height": 10},
            {"id": "b", "type": "box", "length": 4, "width": 4, "height": 4},
            {"id": "c", "type": "box", "length": 2, "width": 2, "height": 2},
        ]});
        let JobResult::Mesh(m) = rebuild_result(&doc, 0.1, &Map::new(), &EngineWatch(&ctx)) else {
            panic!("expected a mesh result");
        };
        assert_eq!(m.bodies.len(), 3);
        // 3 features, the two phase changes around meshing, the meshing start, 3 bodies and their 18 faces, and the
        // mesher's own steps, whose count is OCCT's business.
        assert!(ctx.progress.beats() > 27, "{} beats", ctx.progress.beats());
    }

    /// The field report's fillet: three edges at a corner, a radius the kernel's filleter refuses, so it
    /// falls back to the lofted section blend, seconds of work in one feature.
    fn corner_fillet(radius: f64) -> Value {
        let edge = |p: [f64; 3]| json!({"kind": "edge", "by": "nearest", "point": p, "body": "body1"});
        json!({"parameters": {}, "bodyIds": {"f2:0": "body1"}, "features": [
            {"id": "f1", "type": "sketch", "plane": "XY", "entities": [
                {"type": "rectangle", "id": "e0", "width": 100, "height": 100, "x": 0, "y": 0}]},
            {"id": "f2", "type": "extrude", "sketch": "f1", "distance": 35.466, "operation": "new",
             "regions": [[0, 0, 0]], "hiddenBodies": []},
            {"id": "f3", "type": "fillet", "radius": radius, "profile": 0.987, "continuity": "G1", "edges": [
                edge([-50.0, -50.0, 17.733]), edge([-50.0, 0.0, 35.466]), edge([0.0, -50.0, 35.466])]},
        ]})
    }

    #[test]
    fn a_cancel_stops_a_section_blend_inside_the_feature() {
        let ctx = JobContext { cancel: Default::default(), progress: Default::default() };
        let cancel = ctx.cancel.clone();
        let delay = std::time::Duration::from_millis(400);
        let canceller = std::thread::spawn(move || {
            std::thread::sleep(delay);
            cancel.cancel();
            std::time::Instant::now()
        });
        let r = rebuild_result(&corner_fillet(37.0), 0.1, &Map::new(), &EngineWatch(&ctx));
        let returned = std::time::Instant::now();
        let cancelled_at = canceller.join().unwrap();
        let JobResult::Json(m) = r else {
            panic!("the blend finished before the cancel, the test proves nothing");
        };
        assert_eq!(Value::Object(m), json!({"error": {"message": "cancelled"}}));
        let late = returned.saturating_duration_since(cancelled_at);
        assert!(late < std::time::Duration::from_secs(2), "returned {late:?} after the cancel");
    }
}

impl Jobs for GeomJobs {
    fn rebuild(
        &mut self,
        doc: &Value,
        tolerance: f64,
        known: &Map<String, Value>,
        fresh: bool,
        ctx: &JobContext,
    ) -> JobResult {
        let _class = qos::enter(qos::Class::Waited);
        let _tracked = crate::bench::track_this_thread();
        let mut cache = cache::global().lock().unwrap_or_else(|p| p.into_inner());
        if fresh {
            cache.purge(doc);
        }
        // No known etags, so every body comes back full.
        let none = Map::new();
        let known = if fresh { &none } else { known };
        let r = crate::bench::phase("rebuild_job", || {
            rebuild_result_cached(doc, tolerance, known, &EngineWatch(ctx), &mut cache)
        });
        crate::bench::dump("rebuild");
        r
    }

    fn run(&mut self, op: &str, req: &Map<String, Value>, ctx: &JobContext) -> JobResult {
        let _class = qos::enter(if op == "stress" { qos::Class::Background } else { qos::Class::Waited });
        let _tracked = crate::bench::track_this_thread();
        match op {
            "export" => crate::export::export_result(req, &EngineWatch(ctx)),
            "import" => {
                let watch = EngineWatch(ctx);
                let _beat = crate::heartbeat::install(watch.heartbeat());
                let _cancel = crate::cancel::install(watch.cancel_token());
                let progress = ctx.progress.clone();
                let _stage =
                    crate::import::stage::install(Some(std::sync::Arc::new(move |s, d, t| progress.stage(s, d, t))));
                let r = crate::bench::phase("import_job", || crate::import::import_result(req));
                crate::bench::dump("import");
                r
            }
            "blendFit" => {
                let watch = EngineWatch(ctx);
                let _beat = crate::heartbeat::install(watch.heartbeat());
                let _cancel = crate::cancel::install(watch.cancel_token());
                let mut cache = cache::global().lock().unwrap_or_else(|p| p.into_inner());
                blend_fit_result(req, &watch, &mut cache)
            }
            "listFonts" => crate::text::list_fonts_result(),
            "tessellateText" => crate::text::tessellate_result(req),
            "migrateGeometry" => crate::import::migrate_result(req),
            "blobHas" | "blobRead" | "blobWrite" => crate::import::blob_result(op, req),
            "inspect" => crate::inspect::inspect_result(req, &EngineWatch(ctx)),
            "measure" => crate::measure::measure_result(req, &EngineWatch(ctx)),
            "topology" => crate::topology::topology_result(req, &EngineWatch(ctx)),
            "interference" => crate::inspect::interference_result(req, &EngineWatch(ctx)),
            "motionRange" => crate::motion::motion_range_result(req, &EngineWatch(ctx)),
            "stress" => crate::stress::stress_result(req, &EngineWatch(ctx)),
            "printability" => crate::printcheck::op::printability_result(req, &EngineWatch(ctx)),
            "faceAxis" => crate::features::axis_push::face_axis_result(req, &EngineWatch(ctx)),
            "faceAnchor" => crate::features::text_on_face::face_anchor_result(req, &EngineWatch(ctx)),
            "profileCuts" => crate::features::sketch::profile_cuts_result(req),
            "sketchOutline" => crate::features::sketch::sketch_outline_result(req, &EngineWatch(ctx)),
            "bodyOutline" => crate::outline::body_outline_result(req, &EngineWatch(ctx)),
            "patternAxis" => crate::features::pattern::pattern_axis_result(req, &EngineWatch(ctx)),
            "projectGeometry" => crate::projection::project_geometry_result(req, &EngineWatch(ctx)),
            #[cfg(feature = "plugins")]
            "generateShape" => crate::plugins::generate_shape_result(req, Some(ctx.cancel.clone())),
            #[cfg(feature = "plugins")]
            "exportWith" => crate::plugins::export_with_result(req, &EngineWatch(ctx), Some(ctx.cancel.clone())),
            other => error_result(&format!("unknown op: {other}")),
        }
    }

    fn doing() -> Option<String> {
        crate::bench::doing()
    }

    // An abandoned job can still hold a cache, so this never waits for it. The memos are this thread's, the job
    // thread's, and keyed by shape, not by document.
    fn release(&mut self) -> bool {
        crate::kernel::forget_remembered();
        crate::features::resize::memo::forget();
        crate::features::regrow::forget();
        let rebuilt = match cache::global().try_lock() {
            Ok(mut cache) => {
                cache.release();
                true
            }
            Err(std::sync::TryLockError::Poisoned(p)) => {
                p.into_inner().release();
                true
            }
            Err(std::sync::TryLockError::WouldBlock) => false,
        };
        crate::inspect::release_locals() && rebuilt
    }
}
