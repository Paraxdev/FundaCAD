//! Press/pull regressions share one executable and run in separate processes.

#[path = "../support/isolated.rs"]
mod isolated;

mod axis;
mod blend_many;
mod blend_regrow;
mod cached_part;
mod keeps_blends;
mod many_faces;
mod neighbours;
mod resize_face;
mod resize_speed;
mod round;
mod split;
mod tangent_run;
