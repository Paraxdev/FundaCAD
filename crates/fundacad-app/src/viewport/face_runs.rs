//! Round faces a model stores in several patches, as imported bores often are, which the view lights and takes as the
//! one face they look like. Flat faces and the pieces a Divide Face made stay apart.

#[cfg(test)]
#[path = "face_runs_tests.rs"]
mod tests;

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use glam::Vec3;
use serde_json::Value;

use super::material_drop::face_bands;
use super::popup_spot::face_centre;
use super::scene::{Body, Scene, SceneBody, Vertex};
use super::Viewport;
use crate::selection::{Pick, Selection};
use crate::tools::{self, Doc};

/// Below this cosine between two of its facets a run is round.
const FLAT: f32 = 0.999;

/// The run each face of a body is in, for the faces that are in one.
pub type Runs = HashMap<u32, Arc<[u32]>>;

pub fn runs_of(body: &Body) -> Runs {
    let bands: Vec<Arc<[u32]>> = face_bands(&body.fields).map(Arc::from).collect();
    if bands.is_empty() {
        return Runs::new();
    }
    let at: HashMap<u32, usize> = bands.iter().enumerate().flat_map(|(i, b)| b.iter().map(move |&f| (f, i))).collect();
    let point = |i: u32| body.positions.get(i as usize * 3..i as usize * 3 + 3).map(Vec3::from_slice);
    let mut first: Vec<Option<Vec3>> = vec![None; bands.len()];
    let mut round = vec![false; bands.len()];
    for (t, face) in body.indices.chunks_exact(3).zip(&body.face_ids) {
        let Some(&i) = at.get(face).filter(|&&i| !round[i]) else { continue };
        let (Some(p), Some(q), Some(r)) = (point(t[0]), point(t[1]), point(t[2])) else { continue };
        let Some(n) = (q - p).cross(r - p).try_normalize() else { continue };
        round[i] = first[i].get_or_insert(n).dot(n) < FLAT;
    }
    at.into_iter().filter(|&(_, i)| round[i]).map(|(f, i)| (f, bands[i].clone())).collect()
}

/// The features of `doc` that divide faces.
pub fn divides(doc: &Doc) -> HashSet<String> {
    let id = |f: &Value| (f["type"] == "imprint").then(|| f["id"].as_str().map(str::to_owned))?;
    tools::features(doc).iter().filter_map(id).collect()
}

fn divided(body: &Body, run: &[u32], divides: &HashSet<String>) -> bool {
    let owner = |f: &u32| body.face_owners.get(*f as usize)?.as_ref();
    !divides.is_empty() && run.iter().filter_map(owner).any(|o| divides.contains(o))
}

/// The faces of `body` that look one with `face`, itself included.
pub fn run_in(body: &Body, face: u32, divides: &HashSet<String>) -> Arc<[u32]> {
    let run = runs_of(body).remove(&face).filter(|r| !divided(body, r, divides));
    run.unwrap_or_else(|| Arc::from([face]))
}

impl Scene {
    pub fn run(&self, body: usize, face: u32) -> Option<&[u32]> {
        let b = self.bodies.get(body)?;
        b.runs().get(&face).filter(|r| !divided(&b.source, r, &self.divides)).map(|r| &r[..])
    }

    /// The face that stands for `face` in the highlight, one for a whole run.
    pub fn lead(&self, body: usize, face: u32) -> u32 {
        self.run(body, face).map_or(face, |r| r[0])
    }

    /// The vertices of `drawn`, shown for body `i`, with each run under its lead, so one face id lights all of it.
    pub(super) fn led<'a>(&self, i: usize, drawn: &'a SceneBody) -> Cow<'a, [Vertex]> {
        if self.bodies.get(i).is_none_or(|b| b.runs().is_empty()) {
            return Cow::Borrowed(&drawn.vertices);
        }
        let mut leads: HashMap<u32, u32> = HashMap::new();
        let mut lead = |f: u32| *leads.entry(f).or_insert_with(|| self.lead(i, f));
        Cow::Owned(drawn.vertices.iter().map(|v| Vertex { face: lead(v.face), ..*v }).collect())
    }
}

impl Viewport {
    /// `Pick::same`, or two patches of what looks one face.
    pub fn same_face(&self, a: &Pick, b: &Pick) -> bool {
        let (Pick::Face { body, face, .. }, Pick::Face { body: on, face: other, .. }) = (a, b) else {
            return a.same(b);
        };
        let run = || self.scene.run(self.scene.body_index(body)?, *face);
        a.same(b) || (body == on && run().is_some_and(|r| r.contains(other)))
    }

    /// The other patches of the face `pick` is on.
    pub(super) fn other_patches(&self, pick: &Pick) -> Vec<Pick> {
        let Pick::Face { body, face, .. } = pick else { return Vec::new() };
        let Some(i) = self.scene.body_index(body) else { return Vec::new() };
        let patch = |&f: &u32| {
            let (point, normal) = face_centre(&self.scene.bodies[i], f)?;
            Some(Pick::Face { body: body.clone(), face: f, point: point.to_array(), normal: normal.to_array() })
        };
        let run = self.scene.run(i, *face).unwrap_or_default();
        run.iter().filter(|f| *f != face).filter_map(patch).collect()
    }

    /// `picks` with every patch of their faces, for a step that works on the picked patch alone.
    pub fn whole_faces(&self, picks: &[Pick]) -> Vec<Pick> {
        let mut all = Selection { picks: picks.to_vec() };
        for p in picks.iter().flat_map(|p| self.other_patches(p)) {
            if !all.has(&p) {
                all.picks.push(p);
            }
        }
        all.picks
    }
}
