//! FundaCAD.Screws runs as a .fplugin (plugins/FundaCAD.Screws/logic-rs). The catalogue the app carried before is
//! kept for its tests only, which check the package expands every choice as it did.

#[allow(dead_code)]
mod catalogue;
#[path = "guest_tests.rs"]
mod guest_tests;

pub const ID: &str = "FundaCAD.Screws";
