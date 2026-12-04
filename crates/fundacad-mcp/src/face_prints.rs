//! The face prints the app keeps face materials on, shared through fundacad-core, read off the MCP's own mesh.

pub use fundacad_core::face_prints::Placed;
use fundacad_core::face_prints::{self as shared, FaceMesh};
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
