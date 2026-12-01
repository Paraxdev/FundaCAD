//! FundaCAD 1's Project tool, sketch/projectFlow.ts: a model edge or face picked while sketching lands as linked
//! `projected` entities, and the engine's projection refresh patches their cached curves after a rebuild.

use serde_json::{json, Map, Value};

#[cfg(test)]
#[path = "project_tests.rs"]
mod tests;

use super::{fresh_id, Editor};
use crate::i18n::{t, tr};

/// What a Project click hit on the model: an edge by its probe point, or a face by the point the ray met it.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Edge { body: String, point: [f32; 3] },
    Face { body: String, point: [f32; 3] },
    Silhouette { body: String },
    SketchCurve { sketch: String, entity: String },
}

/// projectPanel.ts ProjectFilter, what a Project click takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    Edges,
    SketchCurves,
    Silhouette,
}

impl Filter {
    /// PROJECT_CHIPS, each with its label key.
    pub const CHIPS: [(Filter, &'static str); 3] = [
        (Filter::Edges, "sketch.project.edges"),
        (Filter::SketchCurves, "sketch.project.sketchCurves"),
        (Filter::Silhouette, "sketch.project.silhouette"),
    ];
}

fn round(v: [f32; 3]) -> [f64; 3] {
    v.map(|c| ((c as f64) * 1e4).round() / 1e4 + 0.0)
}

impl Target {
    /// FC1's source: a face lands as its boundary, re-found by a nearest point on its material.
    pub fn source(&self) -> Value {
        match self {
            Target::Edge { body, point } => {
                json!({"kind": "edge", "body": body, "sel": {"kind": "edge", "by": "nearest", "point": round(*point)}})
            }
            Target::Face { body, point } => json!({
                "kind": "faceBoundary", "body": body, "sel": {"kind": "face", "by": "nearest", "point": round(*point)}
            }),
            Target::Silhouette { body } => json!({"kind": "silhouette", "body": body}),
            Target::SketchCurve { sketch, entity } => {
                json!({"kind": "sketchCurve", "sketch": sketch, "entity": entity})
            }
        }
    }
}

/// Fingerprints carry engine float noise: same midpoint within 1e-3 mm, same unoriented tangent and matching length
/// when both carry one is the same edge.
pub fn fp_close(a: &Value, b: &Value) -> bool {
    let v = |x: &Value, k: &str| -> Option<[f64; 3]> {
        let a = x.get(k)?.as_array()?;
        Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
    };
    let (Some(am), Some(bm), Some(ad), Some(bd)) = (v(a, "mid"), v(b, "mid"), v(a, "dir"), v(b, "dir")) else {
        return false;
    };
    if ((am[0] - bm[0]).powi(2) + (am[1] - bm[1]).powi(2) + (am[2] - bm[2]).powi(2)).sqrt() > 1e-3 {
        return false;
    }
    if (ad[0] * bd[0] + ad[1] * bd[1] + ad[2] * bd[2]).abs() < 1.0 - 1e-6 {
        return false;
    }
    match (a.get("length").and_then(Value::as_f64), b.get("length").and_then(Value::as_f64)) {
        (Some(x), Some(y)) => (x - y).abs() <= 1e-3,
        _ => true,
    }
}

/// The document the projection reads: the features before `sketch`, so a sketch only projects older geometry.
pub fn prefix_doc(doc: &Map<String, Value>, sketch: &str) -> Map<String, Value> {
    let mut out = doc.clone();
    if let Some(fs) = out.get_mut("features").and_then(Value::as_array_mut) {
        if let Some(i) = fs.iter().position(|f| f.get("id").and_then(Value::as_str) == Some(sketch)) {
            fs.truncate(i);
        }
    }
    out.remove("rollback");
    out
}

/// Applies the refresh entries for `sketch` to its entities, true when one changed.
pub fn apply_updates(entities: &mut [Value], sketch: &str, updates: &[Value]) -> bool {
    let mut changed = false;
    for u in updates.iter().filter(|u| u.get("sketch").and_then(Value::as_str) == Some(sketch)) {
        let Some(id) = u.get("entity").and_then(Value::as_str) else { continue };
        let Some(e) = entities.iter_mut().find(|e| {
            e.get("type").and_then(Value::as_str) == Some("projected")
                && e.get("id").and_then(Value::as_str) == Some(id)
        }) else {
            continue;
        };
        if let Some(c) = u.get("curve").filter(|c| c.is_object()) {
            e["curve"] = c.clone();
        }
        match u.get("stale").and_then(Value::as_bool) {
            Some(true) => e["stale"] = json!(true),
            Some(false) => {
                if let Some(o) = e.as_object_mut() {
                    o.remove("stale");
                }
            }
            None => {}
        }
        changed = true;
    }
    changed
}

/// The sketches whose projections just lost their source, for the warning.
pub fn went_stale(updates: &[Value]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for u in updates.iter().filter(|u| u.get("stale").and_then(Value::as_bool) == Some(true)) {
        if let Some(s) = u.get("sketch").and_then(Value::as_str).filter(|s| !out.iter().any(|o| o == s)) {
            out.push(s.to_string());
        }
    }
    out
}

impl Editor {
    fn projected_with_fp(&self, fp: &Value) -> bool {
        self.entities.iter().any(|e| {
            e.get("type").and_then(Value::as_str) == Some("projected")
                && matches!(e["source"]["kind"].as_str(), Some("edge" | "faceBoundary"))
                && e["source"]["sel"]["by"] == "match"
                && fp_close(&e["source"]["sel"]["fp"], fp)
        })
    }

    /// Lands the engine's `curves` for `source` as projected entities, skipping edges already projected. The undo
    /// label, None with a notice when nothing new landed.
    pub fn add_projected(&mut self, source: &Value, curves: &[Value]) -> Option<String> {
        let fresh: Vec<&Value> = curves
            .iter()
            .filter(|c| c.get("fp").is_none_or(|fp| fp.is_null() || !self.projected_with_fp(fp)))
            .collect();
        let skipped = curves.len() - fresh.len();
        if skipped > 0 {
            self.notice = Some(if fresh.is_empty() {
                t("sketch.project.already")
            } else {
                tr!("sketch.project.skipped", n = skipped)
            });
        }
        if fresh.is_empty() {
            return None;
        }
        let mut group: Option<String> = None;
        for c in &fresh {
            let id = fresh_id("projected", &self.taken());
            let mut src = source.clone();
            if let Some(fp) = c.get("fp").filter(|fp| !fp.is_null()) {
                src["sel"] = json!({"kind": "edge", "by": "match", "fp": fp});
            }
            if fresh.len() > 1 {
                src["group"] = json!(group.get_or_insert_with(|| id.clone()).clone());
            }
            self.entities.push(json!({"type": "projected", "id": id, "source": src, "curve": c["curve"]}));
        }
        self.resolve(true);
        Some(tr!("sketch.project.step", n = fresh.len()))
    }

    /// projectFlow.ts projectClick's duplicate checks: the notice key when `target` is already in this sketch.
    pub fn projected_already(&self, target: &Target) -> Option<&'static str> {
        let has = |f: &dyn Fn(&Value) -> bool| {
            self.entities.iter().any(|e| e.get("type").and_then(Value::as_str) == Some("projected") && f(&e["source"]))
        };
        match target {
            Target::Silhouette { body } => has(&|s| s["kind"] == "silhouette" && s["body"] == body.as_str())
                .then_some("sketch.project.silhouetteDup"),
            Target::SketchCurve { sketch, entity } => {
                has(&|s| s["kind"] == "sketchCurve" && s["sketch"] == sketch.as_str() && s["entity"] == entity.as_str())
                    .then_some("sketch.project.curveDup")
            }
            _ => None,
        }
    }

    /// Whether the projected shape `id` lost its source and keeps its last curve.
    pub fn is_stale(&self, id: &str) -> bool {
        self.entities.iter().any(|e| {
            e.get("id").and_then(Value::as_str) == Some(id) && e.get("stale").and_then(Value::as_bool) == Some(true)
        })
    }
}

/// The other shown sketches, opened once per document and open sketch since opening them solves each.
#[derive(Default)]
pub struct Shown {
    key: Option<(Map<String, Value>, String)>,
    editors: Vec<Editor>,
}

impl Shown {
    pub fn editors(&mut self, doc: &Map<String, Value>, open: &str) -> &[Editor] {
        if !self.key.as_ref().is_some_and(|(d, o)| o == open && d == doc) {
            self.editors = super::areas::shown_editors(doc, false, Some(open)).collect();
            self.key = Some((doc.clone(), open.to_string()));
        }
        &self.editors
    }
}

/// projectFlow.ts committedCurveAt: the nearest curve of the `shown` sketches where the ray from `origin` along `dir`
/// meets its plane, within `tol` mm.
pub fn curve_at(shown: &[Editor], origin: glam::Vec3, dir: glam::Vec3, tol: f64) -> Option<(String, String)> {
    let mut best: Option<(f64, String, String)> = None;
    for e in shown {
        let Some(p) = e.plane.hit(origin, dir) else { continue };
        let Some(hit) = e.nearest(p, tol) else { continue };
        let depth = (e.plane.to_3d(p) - origin.as_dvec3()).length();
        if best.as_ref().is_none_or(|(d, _, _)| depth < *d) {
            best = Some((depth, e.feature.clone(), super::selection::base(&hit).to_string()));
        }
    }
    best.map(|(_, s, id)| (s, id))
}

impl Editor {
    /// The plane polylines of shape `id`, closed shapes closed, as the Project hover preview draws a curve whole.
    pub fn shape_lines(&self, id: &str) -> Vec<Vec<glam::DVec2>> {
        let mut out: Vec<Vec<glam::DVec2>> = self
            .solved
            .entities
            .iter()
            .filter(|x| x.id() == id)
            .filter_map(|x| {
                super::regions::path(x).or_else(|| {
                    let mut ring = super::regions::outline(x)?;
                    ring.extend(ring.first().copied());
                    Some(ring)
                })
            })
            .collect();
        out.extend(self.polygons().into_iter().filter(|(p, _)| p == id).map(|(_, mut p)| {
            p.extend(p.first().copied());
            p
        }));
        out
    }
}
