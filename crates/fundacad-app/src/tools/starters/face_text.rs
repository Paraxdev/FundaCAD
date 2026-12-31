//! Text on Face, FundaCAD 1's textOnFaceTool.ts: one face, the letters standing up from it or cut into it, anchored
//! where the face was clicked.

use serde_json::{json, Value};

use super::{build, round, selectors};
use crate::i18n::t;
use crate::selection::{PickKind, Selection};
use crate::tools::{Doc, Start, Target};

pub const FACE: Target = Target { field: "face", kind: PickKind::Face, many: false };

pub fn start(_: &Doc, s: &Selection) -> Result<Start, String> {
    let mut f = json!({"type": "textOnFace", "text": "Text", "height": 8, "depth": 1, "operation": "join",
        "align": "center"});
    place(&mut f, s);
    Ok(Start { feature: f, need: vec![FACE] })
}

fn place(f: &mut Value, s: &Selection) {
    let faces = s.of(PickKind::Face);
    if let ([pick], [face]) = (faces.as_slice(), selectors(s, PickKind::Face).as_slice()) {
        f["face"] = face.clone();
        f["point"] = json!(round(super::spot(pick)));
    }
}

pub(in crate::tools) fn closed(doc: &Doc, sketch: &str) -> Result<(), String> {
    if crate::sketch::Editor::open(doc, sketch).is_none_or(|e| e.regions().is_empty()) {
        return Err(t("tool.emboss.needProfile"));
    }
    Ok(())
}

/// A whole sketch follows later changes to its outline. Explicit area picks limit the mark to those areas.
pub fn emboss(doc: &Doc, s: &Selection) -> Result<Start, String> {
    let mut f = json!({"type": "emboss", "depth": 1, "operation": "join", "scale": 1, "angle": 0, "flip": false});
    if let Some((sketch, regions)) = build::picked_areas(s) {
        f["sketch"] = json!(sketch);
        f["regions"] = json!(regions);
    } else if let Some(sketch) = build::picked_sketch(s) {
        closed(doc, sketch)?;
        f["sketch"] = json!(sketch);
    } else if crate::sketch::areas::shown_editors(doc, false, None).all(|e| e.regions().is_empty()) {
        return Err(t("tool.emboss.needProfile"));
    }
    place(&mut f, s);
    Ok(Start { feature: f, need: vec![build::EMBOSS_PROFILE, FACE] })
}
