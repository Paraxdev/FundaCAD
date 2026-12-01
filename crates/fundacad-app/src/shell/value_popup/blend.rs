//! The Fillet / Chamfer popup's two switches, edgeFeatureTool.ts mountInput: the profile chip (profileChip.ts) and
//! the continuity toggle, both on a fillet only. A click on the profile steps through FC1's presets, a click on the
//! continuity walks G1, G2 and FundaCAD 2's G3.

#[cfg(test)]
#[path = "blend_tests.rs"]
mod tests;

use serde_json::{json, Value};

use crate::i18n;

/// profileChip.ts PRESETS in the order a click walks them, from the plain round.
const PRESETS: [f64; 5] = [0.0, 0.5, 0.9, -0.9, -0.5];
const CONTINUITY: [&str; 3] = ["G1", "G2", "G3"];

fn profile(f: &Value) -> f64 {
    f.get("profile").and_then(Value::as_f64).unwrap_or(0.0)
}

/// profileArcMath.ts formatProfile, always signed off the circular fillet.
pub fn format_profile(p: f64) -> String {
    if p.abs() < 1e-6 {
        return "0".into();
    }
    format!("{}{:.3}", if p > 0.0 { "+" } else { "-" }, p.abs())
}

/// The chip's readout, "Round" on the circular fillet and the signed value off it, lit off it.
pub fn profile_face(f: &Value) -> (String, bool) {
    let p = profile(f);
    match p.abs() < 1e-6 {
        true => (i18n::t("fillet.profile.round"), false),
        false => (format_profile(p), true),
    }
}

/// The next preset, the plain round written as no profile, as FC1 keeps a plain fillet plain in the document.
pub fn profile_press(f: &Value) -> Value {
    let p = profile(f);
    let at = PRESETS.iter().position(|x| (x - p).abs() < 1e-6);
    let next = at.map_or(0.0, |i| PRESETS[(i + 1) % PRESETS.len()]);
    if next == 0.0 {
        Value::Null
    } else {
        json!(next)
    }
}

/// The toggle's label, lit off G1 as FC1's `initial: continuity === "G2"`.
pub fn continuity_face(f: &Value) -> (String, bool) {
    let c = f.get("continuity").and_then(Value::as_str).unwrap_or("G1");
    (c.to_string(), c != "G1")
}

/// The next continuity, G1 written as none, as FC1's buildFeature only writes G2.
pub fn continuity_press(f: &Value) -> Value {
    let c = f.get("continuity").and_then(Value::as_str).unwrap_or("G1");
    let at = CONTINUITY.iter().position(|x| *x == c).unwrap_or(0);
    match CONTINUITY[(at + 1) % CONTINUITY.len()] {
        "G1" => Value::Null,
        next => json!(next),
    }
}

/// The profile as the prompt names it, None on the circular fillet, which FC1 leaves out.
pub fn prompt_profile(f: &Value) -> Option<String> {
    let p = profile(f);
    (f.get("type").and_then(Value::as_str) == Some("fillet") && p.abs() >= 1e-6).then(|| format_profile(p))
}
