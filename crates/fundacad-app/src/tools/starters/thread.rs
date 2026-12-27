//! Thread, FundaCAD 1's threadTool.ts and threadMath.ts: one round face, a coarse ISO pitch for its diameter and the
//! 60 degree groove the engine sweeps along it. The view measures the face, this side only does the arithmetic.

#[path = "standard_thread.rs"]
pub mod standard;

#[cfg(test)]
#[path = "thread_tests.rs"]
mod tests;

use serde_json::{json, Map, Value};

use super::selectors;
use crate::i18n;
use crate::selection::{PickKind, Selection};
use crate::tools::{Doc, Start, Target};

pub const FACE: Target = Target { field: "face", kind: PickKind::Face, many: false };

/// What the view measured of a round face: its radius, whether the material is inside it (a shank, not a bore), its
/// axis and its length along it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Round {
    pub radius: f64,
    pub external: bool,
    pub axis: [f64; 3],
    pub length: f64,
}

/// ISO 261 coarse pitches by nominal diameter in mm.
const ISO_COARSE: [(f64, f64); 21] = [
    (1.6, 0.35),
    (2.0, 0.4),
    (2.5, 0.45),
    (3.0, 0.5),
    (4.0, 0.7),
    (5.0, 0.8),
    (6.0, 1.0),
    (8.0, 1.25),
    (10.0, 1.5),
    (12.0, 1.75),
    (14.0, 2.0),
    (16.0, 2.0),
    (18.0, 2.5),
    (20.0, 2.5),
    (24.0, 3.0),
    (30.0, 3.5),
    (36.0, 4.0),
    (42.0, 4.5),
    (48.0, 5.0),
    (56.0, 5.5),
    (64.0, 6.0),
];

/// ISO 68-1 basic thread height per pitch.
const DEPTH_RATIO: f64 = 0.6134;
/// How far the open side of the groove breaks out past the face: a cut tangent to the face removes nothing.
const BREAKOUT_RATIO: f64 = 0.15;
const BREAKOUT_FLOOR: f64 = 0.02;
/// The most breakout a pitch takes before the groove's mouth is wider than the pitch and the turns overlap, which the
/// engine refuses.
const BREAKOUT_CAP_RATIO: f64 = 0.14;

fn round_to(v: f64, places: i32) -> f64 {
    let k = 10f64.powi(places);
    (v * k).round() / k + 0.0
}

/// The nearest size's pitch, not the next smaller: a shaft measured off a mesh reads 5.9987 or 6.0013 and both are M6.
/// Outside the table the ratio at the nearer end carries on.
pub fn coarse_pitch(diameter: f64) -> f64 {
    if !(diameter > 0.0) || !diameter.is_finite() {
        return 1.0;
    }
    let (first, last) = (ISO_COARSE[0], ISO_COARSE[ISO_COARSE.len() - 1]);
    if diameter < first.0 {
        return round_to(first.1 * diameter / first.0, 3);
    }
    if diameter > last.0 {
        return round_to(last.1 * diameter / last.0, 3);
    }
    ISO_COARSE.iter().min_by(|a, b| (a.0 - diameter).abs().total_cmp(&(b.0 - diameter).abs())).map_or(1.0, |r| r.1)
}

/// The groove as `[into, along]` from the face: 60 degree flanks, 0.6134 P deep, a P/8 root flat. None when it would
/// reach the axis of a shank.
pub fn groove(radius: f64, pitch: f64, external: bool) -> Option<Vec<[f64; 2]>> {
    if !(radius > 0.0) || !(pitch > 0.0) || !radius.is_finite() || !pitch.is_finite() {
        return None;
    }
    let depth = pitch * DEPTH_RATIO;
    if external && depth >= radius - BREAKOUT_FLOOR {
        return None;
    }
    let tan30 = (std::f64::consts::PI / 6.0).tan();
    let floor = pitch / 16.0;
    let breakout = BREAKOUT_FLOOR.max(depth * BREAKOUT_RATIO).min(pitch * BREAKOUT_CAP_RATIO);
    let out = floor + (depth + breakout) * tan30;
    Some(
        [[-breakout, -out], [depth, -floor], [depth, floor], [-breakout, out]]
            .map(|p| p.map(|v| round_to(v, 5)))
            .into(),
    )
}

/// The face when exactly one is selected, its groove filled in once the view has measured it.
pub fn start(_: &Doc, s: &Selection) -> Result<Start, String> {
    let mut f = json!({"type": "thread", "pitch": 1, "starts": 1, "hand": "right", "operation": "cut", "profile": []});
    if let [face] = selectors(s, PickKind::Face).as_slice() {
        f["face"] = face.clone();
    }
    Ok(Start { feature: f, need: vec![FACE] })
}

/// The pitch, groove and axis for the measured face, and the measure kept in `spec` so a new pitch regrooves it. The
/// thread runs the face's whole length, as FundaCAD 1's.
pub fn seat(f: &mut Map<String, Value>, round: &Round) -> Result<(), String> {
    if standard::standard(f) {
        return standard::seat(f, round);
    }
    let pitch = coarse_pitch(2.0 * round.radius);
    let profile = groove(round.radius, pitch, round.external).ok_or_else(|| i18n::t("tool.thread.tooCoarse"))?;
    f.insert("pitch".into(), json!(pitch));
    f.insert("profile".into(), json!(profile));
    f.insert("axis".into(), json!(round.axis.map(|c| round_to(c, 6))));
    f.insert(
        "spec".into(),
        json!({"tool": "thread", "radius": round_to(round.radius, 5), "external": round.external,
            "faceLength": round_to(round.length, 4)}),
    );
    f.remove("length");
    Ok(())
}

/// `seat` for a face the selection gave, or the face dropped again when the view found it is not round, so a click
/// picks one.
pub fn seat_or_drop(feature: &mut Value, round: Option<&Round>) {
    let Some(f) = feature.as_object_mut() else { return };
    match round.map(|r| seat(f, r)) {
        Some(Ok(())) => {}
        _ => {
            f.remove("face");
        }
    }
}

/// A click on a face for the thread: refused unless round, else seated.
pub fn picked(doc: &mut Doc, id: &str, round: Option<&Round>) -> Result<(), String> {
    let round = round.ok_or_else(|| i18n::t("tool.thread.notRoundEsc"))?;
    seat(crate::tools::feature_mut(doc, id)?, round)
}

/// A value without trailing zeros, as the History fields print it.
fn short_num(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn measured(f: &Map<String, Value>) -> Option<(f64, bool)> {
    let spec = f.get("spec")?;
    (spec.get("tool")? == "thread").then_some(())?;
    Some((spec.get("radius")?.as_f64()?, spec.get("external")?.as_bool()?))
}

/// Regrooves every thread this tool made whose pitch changed since, so a typed pitch never leaves a groove too wide
/// for it. A pitch bound to a parameter, or too coarse for the face, keeps the groove it has.
pub fn keep_groove(doc: &mut Doc) {
    let Some(list) = doc.get_mut("features").and_then(Value::as_array_mut) else { return };
    for f in list.iter_mut().filter_map(Value::as_object_mut) {
        if f.get("type").and_then(Value::as_str) != Some("thread") {
            continue;
        }
        let (Some((radius, external)), Some(pitch)) = (measured(f), f.get("pitch").and_then(Value::as_f64)) else {
            continue;
        };
        if let Some(profile) = groove(radius, pitch, external).map(|p| json!(p)) {
            if f.get("profile") != Some(&profile) {
                f.insert("profile".into(), profile);
            }
        }
    }
}

/// What OK waits for beyond the face: a pitch the face can take and at least one whole turn.
pub fn short(f: &Value) -> Option<String> {
    let f = f.as_object()?;
    if standard::standard(f) {
        return standard::short(f);
    }
    let (radius, external) = measured(f)?;
    let pitch = f.get("pitch").and_then(Value::as_f64)?;
    if groove(radius, pitch, external).is_none() {
        return Some(i18n::t("tool.thread.tooCoarse"));
    }
    let length = f.get("length").and_then(Value::as_f64).or_else(|| f.get("spec")?.get("faceLength")?.as_f64())?;
    (length < pitch - 1e-9).then(|| i18n::tr!("tool.thread.oneTurn", pitch = short_num(pitch)))
}

/// The prompt's numbers: internal or external, the diameter, the pitch and the turns.
pub fn prompt(f: &Value) -> Option<String> {
    let (radius, external) = measured(f.as_object()?)?;
    let pitch = f.get("pitch").and_then(Value::as_f64)?;
    let length = f.get("length").and_then(Value::as_f64).or_else(|| f.get("spec")?.get("faceLength")?.as_f64())?;
    let turns = if pitch > 0.0 { length / pitch } else { 0.0 };
    Some(i18n::tr!(
        "tool.thread.typePrompt",
        side = if external { "external" } else { "internal" },
        diameter = format!("{:.2}", 2.0 * radius),
        pitch = short_num(pitch),
        turns = format!("{turns:.1}")
    ))
}
