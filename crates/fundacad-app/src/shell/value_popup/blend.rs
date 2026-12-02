//! The Fillet popup's profile, 0 a chamfer, 0.5 the circular round and 1 the sharp corner. A drag sideways on its chip scrubs it and a click
//! opens its presets, see `profile_chip`. The continuity has its own picker, see `continuity_chip`.

#[cfg(test)]
#[path = "blend_tests.rs"]
mod tests;

use serde_json::{json, Value};

use crate::i18n;

/// The document's profile runs from the chamfer at -1 through the circular round at 0 to the sharp corner at 1. The
/// chip shows it as 0 to 1, (1 + p) / 2.
pub const PROFILE_MAX: f64 = 1.0;
pub const PROFILE_MIN: f64 = -1.0;
/// The band at each end and about the round that snaps to it, one shown hundredth.
pub const PROFILE_DETENT: f64 = 0.02;
/// The wider band about the round a drag or the slider catches on.
const ROUND_CATCH: f64 = 0.06;
/// profileChip.ts SCRUB_PX, the pixels of scrub for the whole range, Shift four times finer.
const SCRUB_PX: f32 = 260.0;

/// The panel's presets, chamfer to sharp, by label key.
pub const PANEL: [(&str, f64); 5] = [
    ("fillet.profile.chamfer", -1.0),
    ("fillet.profile.flat", -0.74),
    ("fillet.profile.soft", -0.4),
    ("fillet.profile.round", 0.0),
    ("fillet.profile.sharp", 1.0),
];

pub fn profile(f: &Value) -> f64 {
    f.get("profile").and_then(Value::as_f64).unwrap_or(0.0)
}

/// Whether the fillet builds as the chamfer, where its continuity does not apply.
pub fn is_flat(f: &Value) -> bool {
    profile(f) <= PROFILE_MIN + 1e-6
}

/// A stored profile as the chip shows it, 0 to 1.
pub fn shown(p: f64) -> f64 {
    (p + 1.0) / 2.0
}

/// A shown 0 to 1 as the document stores it.
pub fn stored(t: f64) -> f64 {
    2.0 * t - 1.0
}

fn clamp_profile(p: f64) -> f64 {
    if p.is_finite() {
        p.clamp(PROFILE_MIN, PROFILE_MAX)
    } else {
        0.0
    }
}

/// The profile held to the range, the ends caught by their detents.
pub fn snap_profile(p: f64) -> f64 {
    let v = clamp_profile(p);
    if v.abs() < PROFILE_DETENT {
        0.0
    } else if v < PROFILE_MIN + PROFILE_DETENT {
        PROFILE_MIN
    } else if v > PROFILE_MAX - PROFILE_DETENT {
        PROFILE_MAX
    } else {
        v
    }
}

/// A dragged profile caught on the round when it passes near it.
pub fn catch_round(p: f64) -> f64 {
    if p.abs() < ROUND_CATCH {
        0.0
    } else {
        p
    }
}

/// The chip's 0 to 1 for a profile, also the slider's place.
pub fn fraction_from(p: f64) -> f64 {
    shown(clamp_profile(p))
}

pub fn profile_from(t: f64) -> f64 {
    if !t.is_finite() {
        return 0.0;
    }
    clamp_profile(stored(t))
}

/// One step of profileChip.ts wireScrub: the range fraction `f` moved by `dx` pixels, held to the range.
pub fn scrub_fraction(f: f64, dx: f32, fine: bool) -> f64 {
    let span = if fine { SCRUB_PX * 4.0 } else { SCRUB_PX };
    (f + (dx / span) as f64).clamp(0.0, 1.0)
}

fn two_decimals(p: f64) -> f64 {
    (p * 100.0).round() / 100.0
}

/// The profile on the shown hundredth, as two decimals of the stored value.
fn on_hundredths(p: f64) -> f64 {
    two_decimals(stored(two_decimals(shown(p))))
}

/// The profile as the document holds it on two decimals, the plain round written as none.
pub fn profile_value(p: f64) -> Value {
    let v = on_hundredths(snap_profile(p));
    if v == 0.0 {
        Value::Null
    } else {
        json!(v)
    }
}

pub fn describe_profile(p: f64) -> String {
    let v = snap_profile(p);
    i18n::t(if v == 0.0 {
        "fillet.profile.word.round"
    } else if v == PROFILE_MIN {
        "fillet.profile.word.chamfer"
    } else if v == PROFILE_MAX {
        "fillet.profile.word.sharp"
    } else if v < -0.9 {
        "fillet.profile.word.nearlyChamfer"
    } else if v < 0.0 {
        "fillet.profile.word.flatter"
    } else if v > 0.9 {
        "fillet.profile.word.nearlySharp"
    } else {
        "fillet.profile.word.sharper"
    })
}

/// The profile as the chip reads it, 0 the chamfer, 0.5 the round and 1 the sharp corner, two decimals at most in the
/// language's mark.
pub fn format_profile(p: f64) -> String {
    let v = two_decimals(shown(clamp_profile(p)));
    let text = format!("{v:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    text.replace('.', &i18n::decimal_mark().to_string())
}

/// profileChip.ts onWheel: a notch steps the shown profile, Shift finer.
pub fn wheel_step(p: f64, up: bool, fine: bool) -> f64 {
    let step = if fine { 0.01 } else { 0.05 };
    on_hundredths(clamp_profile(stored(shown(p) + if up { step } else { -step })))
}

/// A place along the slider, 0 to 1, as a profile on the shown hundredth, caught on the round near it.
pub fn profile_on_track(t: f64) -> f64 {
    catch_round(snap_profile(on_hundredths(profile_from(t))))
}

/// The 0 to 1 typed in the panel's box as a profile, or why it was refused.
pub fn typed_profile(text: &str) -> Result<f64, String> {
    let range = || i18n::tr!("fillet.profile.range", min = "0", max = "1");
    let text = text.trim();
    let canon = i18n::read_typed(text, i18n::decimal_mark()).map_err(|e| e.to_string())?;
    match canon.parse::<f64>() {
        Ok(v) if (0.0..=1.0).contains(&v) && !text.is_empty() => Ok(snap_profile(on_hundredths(stored(v)))),
        _ => Err(range()),
    }
}

/// The fullest profile the kernel builds, fundacad-geom's `PROFILE_MAX`.
const KERNEL_MAX: f64 = 0.98;

/// profileArcMath.ts weightScale, the kernel's middle weight for a profile.
fn weight_scale(p: f64) -> f64 {
    let v = if p.is_finite() { p.clamp(PROFILE_MIN, KERNEL_MAX) } else { 0.0 };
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

/// The profile as the prompt names it, None on the circular fillet, which FC1 leaves out.
pub fn prompt_profile(f: &Value) -> Option<String> {
    let p = profile(f);
    (f.get("type").and_then(Value::as_str) == Some("fillet") && p.abs() >= 1e-6).then(|| format_profile(p))
}
