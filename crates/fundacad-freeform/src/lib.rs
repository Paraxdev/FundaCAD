//! A freeform body is a cage: points, the faces between them and the edges that stay sharp. The body itself is the
//! smooth surface the cage settles on when it is subdivided without end (Catmull and Clark's rule). The app draws
//! that surface while a point is dragged, the engine turns the same surface into spline faces, so both read it here.

mod cage;
mod edit;
mod fit;
mod make;
mod net;
mod patch;
pub mod profile;
mod surface;
mod symmetry;
pub mod vec3;

#[cfg(test)]
mod tests;

pub use cage::{Cage, Problem};
pub use edit::Refusal;
pub use make::{cuboid, cylinder, plane, revolve, sphere, sweep, torus, tube};
pub use patch::{patches, Patch, Patches};
pub use surface::{Shape, Skin, Smooth};
pub use symmetry::Mirror;
pub use vec3::P3;
