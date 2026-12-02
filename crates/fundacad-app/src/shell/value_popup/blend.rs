//! The Fillet / Chamfer popup's two switches, edgeFeatureTool.ts mountInput: the profile chip (profileChip.ts) and
//! the continuity toggle, both on a fillet only. A drag sideways on the profile scrubs it and a click opens its
//! presets, see `profile_chip`, a click on the continuity walks G1, G2 and FundaCAD 2's G3.

#[cfg(test)]
#[path = "blend_tests.rs"]
mod tests;

use serde_json::{json, Value};

use crate::i18n;

const CONTINUITY: [&str; 3] = ["G1", "G2", "G3"];

/// profileArcMath.ts PROFILE_MAX, PROFILE_MIN and PROFILE_DETENT, the band around zero that snaps to the round.
pub const PROFILE_MAX: f64 = 0.95;
pub const PROFILE_MIN: f64 = -0.99;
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

/// profileArcMath.ts formatProfile, always signed off the circular fillet, in the language's decimal mark.
pub fn format_profile(p: f64) -> String {
    let v = clamp_profile(p);
    if v.abs() < 1e-6 {
        return "0".into();
    }
    let digits = format!("{:.3}", v.abs()).replace('.', &i18n::decimal_mark().to_string());
    format!("{}{digits}", if v > 0.0 { "+" } else { "-" })
}

/// profileChip.ts onWheel: a notch steps the profile, Shift finer. A step across zero lands on it, the detent is
/// too narrow to hit by steps.
pub fn wheel_step(p: f64, up: bool, fine: bool) -> f64 {
    let step = if fine { 0.01 } else { 0.05 };
    let next = p + if up { step } else { -step };
    if p != 0.0 && (next == 0.0 || next.signum() != p.signum()) {
        0.0
    } else {
        next
    }
}

/// profileChip.ts fromTrack: a place along the slider, 0 to 1, as a profile on three decimals.
pub fn profile_on_track(t: f64) -> f64 {
    snap_profile((profile_from(t) * 1000.0).round() / 1000.0)
}

/// profileChip.ts profileTyped: the profile typed in the panel's box, or why it was refused.
pub fn typed_profile(text: &str) -> Result<f64, String> {
    let range =
        || i18n::tr!("fillet.profile.range", min = format_profile(PROFILE_MIN), max = format_profile(PROFILE_MAX));
    let text = text.trim().trim_start_matches('+');
    let canon = i18n::read_typed(text, i18n::decimal_mark()).map_err(|e| e.to_string())?;
    match canon.parse::<f64>() {
        Ok(v) if v.is_finite() && !text.is_empty() => Ok(snap_profile(v)),
        _ => Err(range()),
    }
}

/// profileArcMath.ts weightScale, the kernel's middle weight for a profile.
fn weight_scale(p: f64) -> f64 {
    let v = clamp_profile(p);
    if v <= 0.0 {
        1.0 + v
    } else {
        1.0 / (1.0 - v)
    }
}

/// profileArcMath.ts sectionPath in its 24 unit box: the top face, the conic section sampled, the side face.
pub fn section_points(p: f64) -> Vec<(f32, f32)> {
    let ([x0, y0], [cx, cy], [x2, y2]) = ([4.0, 4.0], [20.0, 4.0], [20.0, 20.0]);
    let w = std::f64::consts::FRAC_1_SQRT_2 * weight_scale(p);
    let mut out = vec![(1.0, 4.0)];
    for i in 0..=20 {
        let t = i as f64 / 20.0;
        let (a, b, c) = ((1.0 - t) * (1.0 - t), 2.0 * w * t * (1.0 - t), t * t);
        let d = a + b + c;
        out.push((((a * x0 + b * cx + c * x2) / d) as f32, ((a * y0 + b * cy + c * y2) / d) as f32));
    }
    out.push((20.0, 23.0));
    out
}

/// The chip's readout, "Round" on the circular fillet and the signed value off it, lit off it.
pub fn profile_face(f: &Value) -> (String, bool) {
    let p = profile(f);
    match p.abs() < 1e-6 {
        true => (i18n::t("fillet.profile.round"), false),
        false => (format_profile(p), true),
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
