//! Regressions for rebuilding a document and resolving its bodies, targets,
//! and feature results. Each case runs in a fresh process.

#[path = "../support/isolated.rs"]
mod isolated;

mod body_names;
mod boolean_missing_tools;
mod builder_parity;
mod cancelled_build;
mod duplicate_ids;
mod error_detail;
mod face_owner_after_move;
mod failed_step;
mod fill_surface;
mod freeform;
mod hidden_targets;
mod join_reach;
mod lenient_document;
mod mirror_targets;
mod pattern_features;
mod pattern_path;
mod progress_phases;
mod scale_nonuniform;
mod separate_bodies;
mod shell_wall;
mod timing_line;
mod trimmed_face_box;
mod unread_fields;
