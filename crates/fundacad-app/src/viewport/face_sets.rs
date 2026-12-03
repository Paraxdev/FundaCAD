//! The face menu's "Select coplanar faces" and "Select tangent faces", as FundaCAD 1's viewport.selectCoplanarFaces
//! and offerTangentFaces.

#[cfg(test)]
#[path = "face_sets_tests.rs"]
mod tests;

use std::collections::BTreeMap;

use glam::Vec3;
use gpui::*;
use serde_json::{json, Map, Value};

use super::popup_spot::face_centre;
use super::resolve::resolve;
use super::scene::{Scene, SceneBody};
use super::Viewport;
use crate::i18n::tr;
use crate::selection::{Filter, Pick};

const PARALLEL: f32 = 0.999;

struct Facet {
    normal: Vec3,
    point: Vec3,
    flat: bool,
}

fn facets(body: &SceneBody) -> BTreeMap<u32, Facet> {
    let mut out: BTreeMap<u32, Facet> = BTreeMap::new();
    for t in body.indices.chunks_exact(3) {
        let [p, q, r] = [0, 1, 2].map(|k| body.vertices[t[k] as usize].position());
        let n = (q - p).cross(r - p);
        if n.length_squared() <= f32::MIN_POSITIVE {
            continue;
        }
        let f =
            out.entry(body.vertices[t[0] as usize].face).or_insert(Facet { normal: Vec3::ZERO, point: p, flat: true });
        if f.normal != Vec3::ZERO && f.normal.normalize().dot(n.normalize()) <= PARALLEL {
            f.flat = false;
        }
        f.normal += n;
    }
    for f in out.values_mut() {
        f.normal = f.normal.normalize_or_zero();
    }
    out
}

/// Every flat face of every body on the plane of `face` and facing the same way, the clicked face included. The
/// tolerance scales with the model box as in FundaCAD 1; a curved face gives only itself.
pub fn coplanar(bodies: &[SceneBody], body: usize, face: u32) -> Vec<(usize, u32)> {
    let all: Vec<BTreeMap<u32, Facet>> = bodies.iter().map(facets).collect();
    let Some(seed) = all.get(body).and_then(|m| m.get(&face)) else { return Vec::new() };
    if !seed.flat {
        return vec![(body, face)];
    }
    let (lo, hi) = bodies
        .iter()
        .flat_map(|b| b.vertices.iter().map(|v| v.position()))
        .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), p| (lo.min(p), hi.max(p)));
    let tol = 1e-3 * (hi - lo).length() + 1e-4;
    let plane = seed.normal.dot(seed.point);
    let mut found = Vec::new();
    for (bi, faces) in all.iter().enumerate() {
        for (&id, f) in faces {
            let on = f.flat && f.normal.dot(seed.normal) >= PARALLEL && (seed.normal.dot(f.point) - plane).abs() <= tol;
            if on || (bi == body && id == face) {
                found.push((bi, id));
            }
        }
    }
    found
}

/// The faces of a `faceAxis` reply's tangent run on `body`, the clicked face first and none twice.
pub fn run_faces(reply: &Value, scene: &Scene, body: &str, clicked: u32) -> Vec<u32> {
    let mut ids = vec![clicked];
    let run = reply.pointer("/resize/tangent/run").and_then(Value::as_array);
    for p in run.into_iter().flatten() {
        let at = json!({"kind": "face", "by": "nearest", "point": p, "body": body});
        if let Some(Pick::Face { face, .. }) = resolve(scene, &[], &at) {
            if !ids.contains(&face) {
                ids.push(face);
            }
        }
    }
    ids
}

impl Viewport {
    fn select_faces(&mut self, faces: &[(usize, u32)], cx: &mut Context<Self>) -> usize {
        let picks: Vec<Pick> = faces
            .iter()
            .filter_map(|&(bi, face)| {
                let b = self.scene.bodies.get(bi)?;
                let (point, normal) = face_centre(b, face)?;
                Some(Pick::Face { body: b.source.id.clone(), face, point: point.to_array(), normal: normal.to_array() })
            })
            .collect();
        if self.picking.filter == Filter::Bodies {
            self.picking.filter = Filter::Faces;
        }
        let n = picks.len();
        self.set_selection(picks, cx);
        n
    }

    pub fn select_coplanar(&mut self, pick: &Pick, cx: &mut Context<Self>) {
        let Pick::Face { body, face, .. } = pick else { return };
        let Some(bi) = self.scene.body_index(body) else { return };
        let found = coplanar(&self.scene.bodies, bi, *face);
        let n = self.select_faces(&found, cx);
        self.say(tr!("ctx.face.coplanarDone", n = n), cx);
    }

    /// Asks the engine for the face's tangent run; an answer after the scene changed is dropped, since a rebuild may
    /// renumber the faces.
    pub fn select_tangent(&mut self, pick: &Pick, cx: &mut Context<Self>) {
        let Pick::Face { body, face, .. } = pick.clone() else { return };
        let Some(client) = self.session.as_ref().map(|s| s.client.clone()) else {
            return self.tangent_answer(&Value::Null, &body, face, cx);
        };
        let Some(selector) = pick.selector() else { return };
        let mut fields = Map::new();
        fields.insert("face".into(), selector);
        fields.insert("body".into(), json!(body));
        let revision = self.scene.revision;
        cx.spawn(async move |this, cx| {
            let answer = cx.background_spawn(async move { client.request_built("faceAxis", fields) }).await;
            let reply = answer.map(Value::Object).unwrap_or(Value::Null);
            let _ = this.update(cx, |v, cx| {
                if v.scene.revision == revision {
                    v.tangent_answer(&reply, &body, face, cx);
                }
            });
        })
        .detach();
    }

    fn tangent_answer(&mut self, reply: &Value, body: &str, face: u32, cx: &mut Context<Self>) {
        let Some(bi) = self.scene.body_index(body) else { return };
        let faces: Vec<(usize, u32)> = run_faces(reply, &self.scene, body, face).into_iter().map(|f| (bi, f)).collect();
        let n = self.select_faces(&faces, cx);
        self.say(tr!("ctx.face.tangentDone", n = n), cx);
    }
}
