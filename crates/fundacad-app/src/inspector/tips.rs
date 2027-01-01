//! What a choice row and each of its options mean, as catalog keys. A plugin's own features explain themselves.

#[cfg(test)]
#[path = "tips_tests.rs"]
mod tests;

/// FundaCAD 1's optionFields.ts row tips.
pub fn row(ty: &str, field: &str) -> Option<&'static str> {
    Some(match (ty, field) {
        ("extrude", "endType" | "endType2") => "field.tip.end",
        ("extrude", "side") => "field.tip.wallSide",
        ("press-pull", "mode") => "field.tip.pressPullMode",
        ("press-pull", "direction") => "field.tip.direction",
        ("fillet", "sizeType") => "field.tip.sizeType",
        ("fillet", "continuity") => "field.tip.continuity",
        ("hole", "holeType") => "field.tip.holeType",
        ("hole", "standard") => "field.tip.standard",
        ("draft", "axis") => "field.tip.pullAxis",
        ("mechanism", "drive") => "field.tip.drive",
        _ => return None,
    })
}

pub fn option(ty: &str, field: &str, value: &str) -> Option<&'static str> {
    if crate::plugins::features::kind(ty).is_some() {
        return None;
    }
    Some(match (ty, field, value) {
        ("boolean", "operation", "union") => "field.optionTip.union",
        ("boolean", "operation", "subtract") => "field.optionTip.subtract",
        ("boolean", "operation", "intersect") => "field.optionTip.overlap",
        ("textOnFace" | "emboss", "operation", "join") => "field.optionTip.emboss",
        ("textOnFace" | "emboss", "operation", "cut") => "field.optionTip.engrave",
        (_, "operation" | "mode", "new") => "field.optionTip.newBody",
        (_, "operation" | "mode", "join") => "field.optionTip.join",
        (_, "operation" | "mode", "cut") => "field.optionTip.cut",
        (_, "operation" | "mode", "intersect") => "field.optionTip.intersect",
        ("press-pull", "mode", "auto") => "field.optionTip.auto",
        ("press-pull", "direction", "normal") => "field.optionTip.alongNormal",
        ("press-pull", "direction", "axis") => "field.optionTip.alongAxis",
        ("extrude", "startType", "sketch") => "field.optionTip.startSketch",
        ("extrude", "startType", "offset") => "field.optionTip.startOffset",
        ("extrude", "startType", "face") => "field.optionTip.startFace",
        ("extrude", "startType", "plane") => "field.optionTip.startPlane",
        ("extrude", "startType", "point") => "field.optionTip.startPoint",
        ("extrude", "endType" | "endType2", "distance") => "field.optionTip.distance",
        ("extrude", "endType" | "endType2", "upToFace") => "field.optionTip.upToFace",
        ("extrude", "endType" | "endType2", "upToPlane") => "field.optionTip.upToPlane",
        ("extrude", "endType" | "endType2", "upToPoint") => "field.optionTip.upToPoint",
        ("extrude", "endType" | "endType2", "throughAll") => "field.optionTip.throughAll",
        (_, "side", "center") => "field.optionTip.centered",
        (_, "side", "inside") => "field.optionTip.inside",
        (_, "side", "outside") => "field.optionTip.outside",
        (_, "side", "twoSides") => "field.optionTip.twoSides",
        ("rib", "kind", "rib") => "field.optionTip.rib",
        ("rib", "kind", "web") => "field.optionTip.web",
        ("loft", "start" | "end", "free") => "field.optionTip.free",
        ("loft", "start" | "end", "straight") => "field.optionTip.straight",
        ("loft", "start" | "end", "tangent") => "field.optionTip.tangent",
        ("curve", "start" | "end", "touch") => "field.optionTip.bridgeTouch",
        ("curve", "start" | "end", "tangent") => "field.optionTip.bridgeTangent",
        ("curve", "start" | "end", "curvature") => "field.optionTip.bridgeCurvature",
        ("thread", "hand", "right") => "field.optionTip.rightHand",
        ("thread", "hand", "left") => "field.optionTip.leftHand",
        ("split", "keep", "both") => "field.optionTip.keepBoth",
        ("split", "keep", "top") => "field.optionTip.keepTop",
        ("split", "keep", "bottom") => "field.optionTip.keepBottom",
        ("patternPath", "spread", "even") => "field.optionTip.evenly",
        ("patternPath", "spread", "distance") => "field.optionTip.bySpacing",
        ("patternPath", "orientation", "follow") => "field.optionTip.followPath",
        ("patternPath", "orientation", "keep") => "field.optionTip.keepOrientation",
        ("fillet", "sizeType", "radius") => "field.optionTip.radius",
        ("fillet", "sizeType", "chord") => "field.optionTip.chord",
        ("fillet", "continuity", "G1") => "field.optionTip.g1",
        ("fillet", "continuity", "G2") => "field.optionTip.g2",
        ("fillet", "continuity", "G3") => "field.optionTip.g3",
        ("chamfer", "chamferType", "equal") => "field.optionTip.equalDistance",
        ("chamfer", "chamferType", "twoDistance") => "field.optionTip.twoDistance",
        ("hole", "holeType", "simple") => "field.optionTip.simple",
        ("hole", "holeType", "counterbore") => "field.optionTip.counterbore",
        ("hole", "holeType", "countersink") => "field.optionTip.countersink",
        ("hole", "holeType", "insert") => "field.optionTip.insert",
        ("hole", "standard", "clearance") => "field.optionTip.clearance",
        ("hole", "standard", "tap") => "field.optionTip.tapDrill",
        ("hole", "standard", "custom") => "field.optionTip.custom",
        ("hole", "fit", "close") => "field.optionTip.closeFit",
        ("hole", "fit", "normal") => "field.optionTip.normalFit",
        ("hole", "fit", "loose") => "field.optionTip.looseFit",
        ("hole", "extent", "blind") => "field.optionTip.blind",
        ("hole", "extent", "through") => "field.optionTip.through",
        (_, "axis", "X") => "field.optionTip.x",
        (_, "axis", "Y") => "field.optionTip.y",
        (_, "axis", "Z") => "field.optionTip.z",
        (_, "plane" | "startPlane" | "upToPlane" | "upToPlane2", "XY") => "field.optionTip.xy",
        (_, "plane" | "startPlane" | "upToPlane" | "upToPlane2", "XZ") => "field.optionTip.xz",
        (_, "plane" | "startPlane" | "upToPlane" | "upToPlane2", "YZ") => "field.optionTip.yz",
        _ => return None,
    })
}
