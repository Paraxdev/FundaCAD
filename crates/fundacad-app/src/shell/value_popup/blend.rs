//! The Fillet / Chamfer popup's two switches, edgeFeatureTool.ts mountInput: the profile chip (profileChip.ts) and
//! the continuity toggle, both on a fillet only. A drag sideways on the profile scrubs it and a click opens its
//! presets, see `profile_chip`, a click on the continuity walks G1, G2 and FundaCAD 2's G3.

#[cfg(test)]
#[path = "blend_tests.rs"]
mod tests;

use serde_json::{json, Value};

use crate::i18n;

/// profileChip.ts PRESETS in the order a click walks them, from the plain round.
const PRESETS: [f64; 5] = [0.0, 0.5, 0.9, -0.9, -0.5];
const CONTINUITY: [&str; 3] = ["G1", "G2", "G3"];

/// profileArcMath.ts PROFILE_MAX, PROFILE_MIN and PROFILE_DETENT, the band around zero that snaps to the round.
const PROFILE_MAX: f64 = 0.95;
const PROFILE_MIN: f64 = -0.99;
pub const PROFILE_DETENT: f64 = 0.02;
/// profileChip.ts SCRUB_PX, the pixels of scrub for the whole range, Shift four times finer.
const SCRUB_PX: f32 = 260.0;

/// profileChip.ts PRESETS as its panel lays them out, flat to tight, by label key.
pub const PANEL: [(&str, f64); 5] = [
    ("fillet.profile.flat", -0.9),
    ("fillet.profile.soft", -0.5),
    ("fillet.profile.round", 0.0),
    ("fillet.profile.full", 0.5),
    ("fillet.profile.tight", 0.9),
];

pub fn profile(f: &Value) -> f64 {
    f.get("profile").and_then(Value::as_f64).unwrap_or(0.0)
}

fn clamp_profile(p: f64) -> f64 {
    if p.is_finite() {
        p.clamp(PROFILE_MIN, PROFILE_MAX)
    } else {
        0.0
    }
}

/// profileArcMath.ts snapProfile.
pub fn snap_profile(p: f64) -> f64 {
    let v = clamp_profile(p);
    if v.abs() < PROFILE_DETENT {
        0.0
    } else {
        v
    }
}

/// profileArcMath.ts fractionFromProfile, the round at the middle of the range.
pub fn fraction_from(p: f64) -> f64 {
    let v = clamp_profile(p);
    (v / if v < 0.0 { -PROFILE_MIN } else { PROFILE_MAX } + 1.0) / 2.0
}

/// profileArcMath.ts profileFromFraction.
pub fn profile_from(t: f64) -> f64 {
    if !t.is_finite() {
        return 0.0;
    }
    let s = t.clamp(0.0, 1.0) * 2.0 - 1.0;
    clamp_profile(s * if s < 0.0 { -PROFILE_MIN } else { PROFILE_MAX })
}

/// One step of profileChip.ts wireScrub: the range fraction `f` moved by `dx` pixels, held to the range.
pub fn scrub_fraction(f: f64, dx: f32, fine: bool) -> f64 {
    let span = if fine { SCRUB_PX * 4.0 } else { SCRUB_PX };
    (f + (dx / span) as f64).clamp(0.0, 1.0)
}

/// The profile as the document holds it, the plain round written as none.
pub fn profile_value(p: f64) -> Value {
    let v = snap_profile(p);
    if v == 0.0 {
        Value::Null
    } else {
        json!(v)
    }
}

/// profileArcMath.ts describeProfile.
pub fn describe_profile(p: f64) -> String {
    let v = snap_profile(p);
    i18n::t(if v == 0.0 {
        "fillet.profile.word.circular"
    } else if v > 0.9 {
        "fillet.profile.word.nearlySharp"
    } else if v > 0.0 {
        "fillet.profile.word.fuller"
    } else if v < -0.9 {
        "fillet.profile.word.nearlyChamfer"
    } else {
        "fillet.profile.word.flatter"
    })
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
