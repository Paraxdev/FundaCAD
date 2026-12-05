//! Regressions for importing, analyzing, and reporting unsound geometry.

#[path = "../support/isolated.rs"]
mod isolated;
#[allow(dead_code)]
#[path = "mod.rs"]
mod unsound;

mod import_crafted_geometry;
mod unsound_analyses;
mod unsound_notes;
mod unsound_payload;
