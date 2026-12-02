//! FundaCAD 1's carry on (features/carryOn.ts, app/carryOn.ts): while an Extrude or Press/Pull waits at its depth,
//! the next profile, face or edge pick, or the next tool command, commits it and starts the next tool.

use crate::i18n;

/// What a press during the tool carries on to. Only its kind is kept: face and edge indices change with the build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    Profile,
    Face,
    Edge,
}

/// The tool commands that finish the open step first, app/carryOn.ts NEXT_TOOL.
pub const NEXT_TOOLS: [&str; 4] = ["fillet", "chamfer", "presspull", "extrude"];

pub fn tool_of(next: Next) -> &'static str {
    match next {
        Next::Profile => "extrude",
        Next::Face => "presspull",
        Next::Edge => "fillet",
    }
}

/// carryOffered: a fresh Extrude or Press/Pull at its depth phase, not a reopened step nor one still picking.
pub fn offered(ty: &str, reopened: bool, picking: bool) -> bool {
    matches!(ty, "extrude" | "press-pull") && !reopened && !picking
}

/// carryBlocked before the commit: an Extrude whose depth still follows the cursor has nothing set to keep.
pub fn blocked(ty: &str, depth_set: bool) -> Option<String> {
    (ty == "extrude" && !depth_set).then(|| i18n::t("carry.depthFirst"))
}

/// carryPressTarget's order: an edge, then a profile the tool does not hold, then a face it does not push.
pub fn press_target(edge: bool, free_profile: bool, face: Option<bool>) -> Option<Next> {
    if edge {
        Some(Next::Edge)
    } else if free_profile {
        Some(Next::Profile)
    } else {
        face.filter(|own| !own).map(|_| Next::Face)
    }
}

/// commitForCarry's "nothing": a depth of 0 makes no step, the tool is dropped and the target still taken.
pub fn makes_nothing(distance: Option<f64>) -> bool {
    distance.is_some_and(|d| d.abs() < 1e-6)
}
