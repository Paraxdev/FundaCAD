//! Fillet, chamfer, and seam regressions in one executable, with a fresh
//! process per case. Tests that override kernel settings live separately.

#[path = "../support/isolated.rs"]
mod isolated;

mod blend_corner;
mod blend_limit;
mod blend_options;
mod blend_overrun;
mod blend_section_vectors;
mod conic_profile;
mod false_tangent_rim;
mod fillet_into_tangent_seam;
mod fillet_profile_sweep;
mod fillet_search_stall;
mod g2_fillet;
mod g2_then_corner_fillet;
mod g3_fillet;
mod oversize_fillet;
mod rim_blend;
mod seam_blend;
mod seam_corner_mesh;
