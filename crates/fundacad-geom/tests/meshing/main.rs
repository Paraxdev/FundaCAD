//! Mesh generation, payload, and round-trip regressions in isolated processes.

#[path = "../support/isolated.rs"]
mod isolated;

mod flat_triangles;
mod holed_plate;
mod mesh_beats;
mod mesh_face_tier;
mod mesh_import;
mod mesh_oracle;
mod payload_etags;
mod shared_face_mesh;
