//! FundaCAD's document core: the schema the engine rebuilds from, the
//! parameter expression language, body ids and face colour packing. No kernel
//! (docs/ENGINE.md, section 2.2).

pub mod app_folder;
pub mod body_ids;
pub mod face_colors;
pub mod face_prints;
pub mod freeform;
pub mod hole_standards;
pub mod material_library;
pub mod migrate;
pub mod params;
pub mod qos;
pub mod schema;
pub mod step_uses;
pub mod stress_materials;

pub use schema::CadDocument;
