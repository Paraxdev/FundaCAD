//! Solid construction and machining features in isolated processes.

#[path = "../support/isolated.rs"]
mod isolated;

mod curve;
mod extrude_extents;
mod helical_cut_whole;
mod hole_follows_face;
mod hole_on_round_face;
mod hole_plate_chamfer;
mod loft_cut_volume;
mod loft_ends;
mod move_order;
mod pipe;
mod references;
mod rib_web;
mod split_cutters;
mod sweep_region;
mod sweep_turn;
mod thin_extrude;
mod thread_edges;
mod thread_feature;
