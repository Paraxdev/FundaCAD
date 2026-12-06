//! Text on Face, FundaCAD 1's textOnFaceTool.ts: one face, the letters standing up from it or cut into it, anchored
//! where the face was clicked.

use serde_json::json;

use super::{round, selectors};
use crate::selection::{PickKind, Selection};
use crate::tools::{Doc, Start, Target};

pub const FACE: Target = Target { field: "face", kind: PickKind::Face, many: false };

pub fn start(_: &Doc, s: &Selection) -> Result<Start, String> {
    let mut f = json!({"type": "textOnFace", "text": "Text", "height": 8, "depth": 1, "operation": "join",
        "align": "center"});
    let faces = s.of(PickKind::Face);
    if let ([pick], [face]) = (faces.as_slice(), selectors(s, PickKind::Face).as_slice()) {
        f["face"] = face.clone();
        f["point"] = json!(round(super::spot(pick)));
    }
    Ok(Start { feature: f, need: vec![FACE] })
}
