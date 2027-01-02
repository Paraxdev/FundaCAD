//! The face prints the app keeps face materials on, shared through fundacad-core, read off the MCP's own mesh.

use std::sync::Arc;

pub use fundacad_core::face_prints::Placed;
use fundacad_core::face_prints::{self as shared, Bodies, FaceMesh, Follower};
use serde_json::{Map, Value};

use crate::mesh::MeshBody;

impl FaceMesh for MeshBody {
    fn id(&self) -> &str {
        MeshBody::id(self)
    }
    fn positions(&self) -> &[f32] {
        &self.positions
    }
    fn indices(&self) -> &[u32] {
        &self.indices
    }
    fn face_ids(&self) -> &[u32] {
        &self.face_ids
    }
    fn face_count(&self) -> Option<u64> {
        self.get("faceCount").and_then(Value::as_u64)
    }
}

pub fn body_prints(body: &MeshBody) -> Vec<Value> {
    shared::body_prints(body)
}

pub fn placed<'a>(
    materials: &'a Map<String, Value>,
    prints: &Map<String, Value>,
    mesh: &[MeshBody],
) -> Vec<Placed<'a>> {
    shared::placed(materials, prints, mesh)
}

pub fn rekeyed(
    materials: &Map<String, Value>,
    prints: &Map<String, Value>,
    mesh: &[MeshBody],
) -> (Map<String, Value>, Map<String, Value>) {
    shared::rekeyed(materials, prints, mesh)
}

/// The looks of the private document from build to build, as the app's view keeps them.
#[derive(Debug, Default)]
pub struct Looks {
    bodies: Bodies,
    follower: Follower,
    built: Arc<Vec<MeshBody>>,
    /// A dressed document as it came in, until its first build.
    opened: Option<Map<String, Value>>,
}

impl Looks {
    fn dressed(doc: &Map<String, Value>) -> bool {
        ["bodyMaterial", "bodyColors", "faceMaterials"]
            .iter()
            .any(|k| doc.get(*k).and_then(Value::as_object).is_some_and(|m| !m.is_empty()))
    }

    pub fn of(doc: &Map<String, Value>) -> Looks {
        Looks { opened: Self::dressed(doc).then(|| doc.clone()), ..Default::default() }
    }

    /// A save can come straight after an edit, before a build. Leave an untouched file as it came in.
    pub fn pending(&self, doc: &Map<String, Value>) -> bool {
        if !Self::dressed(doc) {
            return false;
        }
        // Only a split or separation can pass a whole body's look to another body.
        let faces = doc.get("faceMaterials").and_then(Value::as_object).is_some_and(|m| !m.is_empty());
        let parts =
            || crate::model::features(doc).iter().any(|f| matches!(f["type"].as_str(), Some("split" | "separate")));
        (faces || parts())
            && self.opened.as_ref().is_none_or(|d| ["features", "parameters"].iter().any(|k| d.get(*k) != doc.get(*k)))
    }

    /// The app always shows a file before an edit, so that build comes first and the edit's parts take their looks from it.
    pub fn unseen(&mut self, doc: &Map<String, Value>) -> Option<Map<String, Value>> {
        if self.pending(doc) {
            self.opened.take()
        } else {
            None
        }
    }

    pub fn saved(&mut self) {
        self.follower.held = shared::Held::default();
    }

    /// Moves every look in `doc` to where it is in this build and hands the parts of a split the looks of the whole.
    /// Returns how many dressed faces the build lost. Face numbers wait while the timeline is not whole.
    pub fn follow(&mut self, doc: &mut Map<String, Value>, mesh: &Arc<Vec<MeshBody>>, result: &Value) -> usize {
        self.opened = None;
        let errors = result.get("featureErrors").and_then(Value::as_array).into_iter().flatten();
        let failed = mesh.is_empty() || errors.into_iter().any(|e| e["code"] != "mesh-pass");
        let off = crate::materials_doc::faces_unreliable(doc).is_some();
        let parted =
            self.bodies.built(Some(doc), mesh.iter().map(MeshBody::id), result.get("splitFrom"), failed || off);
        if off {
            if let Some(p) = parted {
                p.dress(doc);
            }
            return 0;
        }
        let lost = self.follower.follow(doc, &self.built, mesh, parted.as_ref(), failed);
        self.keep(doc, mesh);
        lost
    }

    /// Takes in faces dressed or cleared on the build last followed.
    pub fn edited(&mut self, doc: &mut Map<String, Value>, mesh: &Arc<Vec<MeshBody>>) {
        if crate::materials_doc::faces_unreliable(doc).is_none() && !mesh.is_empty() {
            self.follower.follow(doc, &[], mesh, None, false);
            self.keep(doc, mesh);
        }
    }

    fn keep(&mut self, doc: &Map<String, Value>, mesh: &Arc<Vec<MeshBody>>) {
        self.built = if doc.contains_key("faceMaterials") { mesh.clone() } else { Arc::default() };
    }
}
