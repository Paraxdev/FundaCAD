//! Import, export, and format round-trip regressions in isolated processes.

#[path = "../support/isolated.rs"]
mod isolated;

mod canonical;
mod export_2d;
mod export_project3mf;
mod export_writers;
mod import_assembly_limits;
mod import_cancel;
mod import_inline_brep;
mod import_progress;
mod import_svg;
mod step_io;
mod step_threads;
