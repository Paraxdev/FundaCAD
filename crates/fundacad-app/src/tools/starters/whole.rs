//! The whole document steps FundaCAD 1 adds at once from the ribbon: Simplify Mesh and Clean Up.

use serde_json::json;

use crate::selection::Selection;
use crate::tools::{Doc, Start};

/// Ribbon ids added the moment they start, and the line each says when there is no body yet.
pub const AT_ONCE: [(&str, &str); 2] =
    [("simplify-mesh", "tool.simplifyMesh.needBody"), ("clean-up", "tool.cleanUp.needBody")];

/// The refusal of an at once tool with no body to act on, None for every other tool or once a body is there.
pub fn refusal(id: &str, bodies: usize) -> Option<&'static str> {
    AT_ONCE.iter().find(|(t, _)| *t == id).filter(|_| bodies == 0).map(|(_, why)| *why)
}

pub fn adds_at_once(id: &str) -> bool {
    AT_ONCE.iter().any(|(t, _)| *t == id)
}

/// FC1's startSimplifyMesh: coplanar faces merged within a degree.
pub fn simplify_mesh(_: &Doc, _: &Selection) -> Result<Start, String> {
    Ok(Start { feature: json!({"type": "simplifyMesh", "tolerance": 1}), need: vec![] })
}

pub fn clean_up(_: &Doc, _: &Selection) -> Result<Start, String> {
    Ok(Start { feature: json!({"type": "cleanUp"}), need: vec![] })
}
