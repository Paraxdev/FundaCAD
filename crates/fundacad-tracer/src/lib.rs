//! Trace mode on the native side: the page's bodies, materials and camera in,
//! progressively accumulated frames out through fundacad-frames.

pub mod atrous;
pub mod bloom;
pub mod blue;
pub mod bsdf;
pub mod bvh;
pub mod caustics;
pub mod denoise;
pub mod env;
pub mod funda;
mod gpu;
pub mod graph_preview;
pub mod lamps;
pub mod material;
pub mod oidn;
pub use gpu::pictures_entry;
pub mod pictures;
pub mod scene;
pub mod selfcheck;
pub mod wire;

/// The material graph interpreter, which the viewport's studio shader shares.
/// The host declares `graph_pictures`, a `texture_2d_array<f32>` of [`pictures::upload`].
pub const GRAPH_WGSL: &str =
    concat!(include_str!("graph.wgsl"), "\n", include_str!("vectors.wgsl"), "\n", include_str!("picture.wgsl"));
/// The same without the vector ops, for a kernel that draws none.
pub(crate) const GRAPH_PICTURE_WGSL: &str =
    concat!(include_str!("graph.wgsl"), "\n", include_str!("no_vectors.wgsl"), "\n", include_str!("picture.wgsl"));
/// The same without the Picture op as well.
pub(crate) const GRAPH_PLAIN_WGSL: &str =
    concat!(include_str!("graph.wgsl"), "\n", include_str!("no_vectors.wgsl"), "\n", include_str!("no_picture.wgsl"));
/// The op of a program's Picture node.
pub const GRAPH_PICTURE_OP: f32 = 14.0;
/// The op that sets a normal, and the first of vectors.wgsl's own.
pub(crate) const GRAPH_NORMAL_OP: f32 = 24.0;
pub(crate) const GRAPH_VECTOR_OP: f32 = 30.0;
/// graph.wgsl's op that drives an input of the material other than its color, roughness, metalness and normal.
pub const GRAPH_PARAM_OP: f32 = 25.0;

pub use bloom::Bloom;
pub use denoise::{Denoiser, Engine, Quality, Tuning};
pub use env::{Environment, Up};
pub use gpu::{
    choose, encode_png, picture_refusal, profiling, Camera, Candidate, Estimator, Ground, GroundMode, Lens, LightDesc,
    Lights, Look, Ortho, Path, Picture, Refusal, Tracer, TracerOptions, CPU_WARM_LIMIT, MAX_BOUNCES, WAIT_LIMIT,
};
pub use lamps::{Lamp, LampKind, Lamps};
pub use material::{pack_material, tri_slots, GpuMaterial, Group, PageMaterial};
pub use scene::{pack_inst, Accel, BodyDesc, Commit, GpuInst, Instance, Mesh, Scene};
pub use selfcheck::{display16, Reference, SelfCheck};
pub use wire::{decode_colors, decode_env, decode_mesh};
