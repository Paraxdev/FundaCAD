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
mod graph_gpu;
pub mod graph_heights;
pub mod graph_preview;
mod lamp_tree;
pub mod lamps;
pub mod lobes;
pub mod material;
pub mod near;
pub mod oidn;
pub use gpu::pictures_entry;
pub mod pictures;
pub mod relief;
pub mod scene;
pub mod selfcheck;
pub mod wear;
pub mod wire;

/// The material graph interpreter, which the viewport's studio shader shares.
/// The host declares `graph_pictures`, a `texture_2d_array<f32>` of [`pictures::upload`], and `graph_camera()`, the view
/// as coords.wgsl's `GCam`.
pub const GRAPH_WGSL: &str = concat!(
    include_str!("graph.wgsl"),
    "\n",
    include_str!("vectors.wgsl"),
    "\n",
    include_str!("tools.wgsl"),
    "\n",
    include_str!("patterns.wgsl"),
    "\n",
    include_str!("weave.wgsl"),
    "\n",
    include_str!("grain.wgsl"),
    "\n",
    include_str!("coords.wgsl"),
    "\n",
    include_str!("picture.wgsl")
);
/// The same without the built patterns, which cost the vector nodes speed even never run.
pub(crate) const GRAPH_VECTOR_WGSL: &str = concat!(
    include_str!("graph.wgsl"),
    "\n",
    include_str!("vectors.wgsl"),
    "\n",
    include_str!("tools.wgsl"),
    "\n",
    include_str!("no_patterns.wgsl"),
    "\n",
    include_str!("picture.wgsl")
);
/// The same without the vector ops, for a kernel that draws none.
pub(crate) const GRAPH_PICTURE_WGSL: &str =
    concat!(include_str!("graph.wgsl"), "\n", include_str!("no_vectors.wgsl"), "\n", include_str!("picture.wgsl"));
/// The same without the Picture op as well.
pub(crate) const GRAPH_PLAIN_WGSL: &str =
    concat!(include_str!("graph.wgsl"), "\n", include_str!("no_vectors.wgsl"), "\n", include_str!("no_picture.wgsl"));
/// The op of a program's Picture node.
pub const GRAPH_PICTURE_OP: f32 = 14.0;
/// The color of a thin film, for the tracer and the studio view alike.
pub const FILM_WGSL: &str = include_str!("film.wgsl");
/// How the lines of a print turn the light, for the realtime view too.
pub const PRINT_WGSL: &str = include_str!("print.wgsl");
/// Sheen, stretched highlights, coats and chalk, for both as well.
pub const LOBES_WGSL: &str = include_str!("lobes.wgsl");
/// The first op of vectors.wgsl's own.
pub(crate) const GRAPH_VECTOR_OP: f32 = 30.0;
/// The first op of patterns.wgsl.
pub(crate) const GRAPH_BUILT_OP: f32 = 60.0;
/// graph.wgsl's op that drives an input of the material other than its color, roughness, metalness and normal.
pub const GRAPH_PARAM_OP: f32 = 25.0;

/// The number from 0 to 1 a body has of its own, by its id, for the material graph's Random per body. One of 2^23, so
/// a float holds it whole.
pub fn body_number(id: &str) -> f32 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in id.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    h = (h ^ (h >> 33)).wrapping_mul(0xff51_afd7_ed55_8ccd);
    (h >> 41) as f32 / (1u64 << 23) as f32
}

pub use bloom::Bloom;
pub use denoise::{Denoiser, Engine, Guides, Quality, Tuning};
pub use env::{Environment, Up};
pub use gpu::{
    choose, encode_png, kernel_of, picture_refusal, profiling, Camera, Candidate, Estimator, Ground, GroundMode, Lens,
    LightDesc, Lights, Look, Ortho, Path, Picture, Refusal, Sampling, Tracer, TracerOptions, CPU_WARM_LIMIT, KERNELS,
    MAX_BOUNCES, MAX_SEED, WAIT_LIMIT,
};
pub use lamps::{Lamp, LampKind, Lamps};
pub use material::{pack_material, tri_slots, GpuMaterial, Group, PageMaterial, Printed};
pub use scene::{pack_inst, Accel, BodyDesc, Commit, GpuInst, Instance, Mesh, Scene};
pub use selfcheck::{display16, Reference, SelfCheck};
pub use wire::{decode_colors, decode_env, decode_mesh};
