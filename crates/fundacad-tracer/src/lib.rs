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
pub mod scene;
pub mod selfcheck;
pub mod wire;

/// The material graph interpreter, which the viewport's studio shader shares.
pub const GRAPH_WGSL: &str = include_str!("graph.wgsl");
/// The colour of a thin film, for the tracer and the studio view alike.
pub const FILM_WGSL: &str = include_str!("film.wgsl");

pub use bloom::Bloom;
pub use denoise::{Denoiser, Engine, Guides, Quality, Tuning};
pub use env::{Environment, Up};
pub use gpu::{
    choose, encode_png, picture_refusal, profiling, Camera, Candidate, Estimator, Ground, GroundMode, Lens, LightDesc,
    Lights, Look, Ortho, Path, Picture, Refusal, Sampling, Tracer, TracerOptions, CPU_WARM_LIMIT, MAX_BOUNCES,
    MAX_SEED, WAIT_LIMIT,
};
pub use lamps::{Lamp, LampKind, Lamps};
pub use material::{pack_material, tri_slots, GpuMaterial, Group, PageMaterial};
pub use scene::{pack_inst, Accel, BodyDesc, Commit, GpuInst, Instance, Mesh, Scene};
pub use selfcheck::{display16, Reference, SelfCheck};
pub use wire::{decode_colors, decode_env, decode_mesh};
