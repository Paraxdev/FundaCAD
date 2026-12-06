//! FundaCAD 1's ui/stressVerdict.ts, stressWarnings.ts and the results half of ui/stress.ts: the plain words a result
//! opens with, its rows, and the engine's warnings and refusals in the panel's words.

#[cfg(test)]
#[path = "verdict_tests.rs"]
mod tests;

use serde_json::{Map, Value};

use super::model::{SupportKind, Vec3};
use crate::shell::view_controls::units::{display_round, fmt_length, Unit};

/// A printed or moulded part is kept at about 1.5 times what it takes before it counts as safe.
pub const SAFE_MARGIN: f64 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Holds,
    Marginal,
    Fails,
    None,
}

/// Where the engine's own warning puts the peak, which it reads too high there, and higher with a finer mesh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeakPlace {
    Corner,
    Support,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    pub level: Level,
    pub headline: String,
    pub detail: Option<String>,
}

/// JavaScript's toPrecision(12) then String(): the float noise of a step times a count dropped.
fn tidy(v: f64) -> String {
    let v = format!("{v:.11e}").parse::<f64>().unwrap_or(v) + 0.;
    format!("{v}")
}

/// `x` to two significant figures, rounded down for a safety margin so it is never overstated, up for an overload
/// so it is never understated.
pub fn about_factor(x: f64, down: bool) -> String {
    if !x.is_finite() || x > 100. {
        return "more than 100".into();
    }
    if x <= 0. {
        return "0".into();
    }
    let step = 10f64.powf(x.log10().floor() - 1.);
    // The nudge keeps 9.9 / 0.1 = 98.99999 from rounding a whole step the wrong way.
    let n = if down { (x / step + 1e-9).floor() } else { (x / step - 1e-9).ceil() };
    tidy(n * step)
}

pub fn peak_place(warnings: &[String]) -> Option<PeakPlace> {
    for w in warnings {
        if w.starts_with("the peak stress is at a sharp inside corner") {
            return Some(PeakPlace::Corner);
        }
        if w.strip_prefix("the peak stress is where a ").is_some_and(|r| r.contains(" ends")) {
            return Some(PeakPlace::Support);
        }
    }
    None
}

enum Over {
    Pct(f64),
    Factor(String),
}

/// The overload of a factor below 1: under 2x in whole percent, rounded up, otherwise as a factor.
fn overload(sf: f64) -> Over {
    let x = 1. / sf;
    if x < 2. {
        return Over::Pct(((x - 1.) * 100. - 1e-9).ceil().max(1.));
    }
    Over::Factor(about_factor(x, false))
}

/// `marked` while the weakest spot's pin shows in the view.
pub fn verdict(sf: Option<f64>, place: Option<PeakPlace>, margin: f64, marked: bool) -> Verdict {
    let Some(sf) = sf.filter(|s| !s.is_nan()) else {
        return Verdict { level: Level::None, headline: crate::i18n::t("stress.verdict.none"), detail: None };
    };
    let spot = match (place, marked) {
        (Some(PeakPlace::Corner), true) => Some("at the marked sharp corner"),
        (Some(PeakPlace::Corner), false) => Some("at a sharp inside corner"),
        (Some(PeakPlace::Support), true) => Some("at the marked edge of a support"),
        (Some(PeakPlace::Support), false) => Some("at the edge of a support"),
        (None, true) => Some("at the marked spot"),
        (None, false) => None,
    };
    let rough = place.map(|p| match p {
        PeakPlace::Corner => "The number at a sharp corner is rough, and rounding the corner makes it stronger.",
        PeakPlace::Support => "The number there is rough, so read the colour a little away from it.",
    });
    if sf < 1. {
        let load = match overload(sf) {
            Over::Pct(p) => format!("The load is about {p}% more than it can take."),
            Over::Factor(f) if f.starts_with("more") => "The load is more than 100x what it can take.".into(),
            Over::Factor(f) => format!("The load is about {f}x what it can take."),
        };
        let headline = format!(
            "Likely to fail{}{}.",
            spot.map_or(String::new(), |s| format!(" {s}")),
            if rough.is_some() { ", by a rough reading" } else { "" }
        );
        let detail = match rough {
            Some(r) => format!("{load} {r}"),
            None => load,
        };
        return Verdict { level: Level::Fails, headline, detail: Some(detail) };
    }
    let safe = about_factor(sf, true);
    let about = if safe.starts_with("more") { safe } else { format!("about {safe}") };
    let holds = if rough.is_some() { "Holds by a rough reading," } else { "Holds," };
    let detail: Vec<String> =
        spot.map(|s| format!("Weakest {s}.")).into_iter().chain(rough.map(str::to_string)).collect();
    let detail = (!detail.is_empty()).then(|| detail.join(" "));
    if sf < margin {
        return Verdict {
            level: Level::Marginal,
            headline: format!("{holds} but only {about}x safe, keep about {margin}x."),
            detail,
        };
    }
    Verdict { level: Level::Holds, headline: format!("{holds} {about}x safe."), detail }
}

/// The weakest spot's pin in the view.
pub fn weak_spot_label(sf: Option<f64>) -> String {
    let Some(sf) = sf.filter(|s| s.is_finite()) else { return "Weakest".into() };
    if sf >= 1. {
        return format!("Weakest, {}x safe", about_factor(sf, true));
    }
    match overload(sf) {
        Over::Pct(p) => format!("Weakest, {p}% over"),
        Over::Factor(f) => format!("Weakest, {f}x over"),
    }
}

/// A probe's readout: stress in MPa, deflection in the display unit.
pub fn probe_label(von_mises: f64, deflection: Option<f64>, unit: Unit) -> String {
    let vm = format!("{} MPa", display_round(von_mises) + 0.);
    match deflection {
        Some(d) => format!("{vm}, {}", fmt_length(d, unit)),
        None => vm,
    }
}

/// How far the part bends. `scale` is how the view draws it, None while the view draws no bend.
pub fn deflection_note(max_mm: Option<f64>, unit: Unit, scale: Option<f64>) -> Option<String> {
    let max = max_mm.filter(|m| m.is_finite())?;
    let bends = format!("Bends at most {}", fmt_length(max, unit));
    Some(match scale {
        None => format!("{bends}."),
        Some(s) if s == 0. => format!("{bends}, not drawn."),
        Some(s) if s == 1. => format!("{bends}, drawn at true size."),
        Some(s) => format!("{bends}, drawn {}x larger.", tidy_sig(s, 2)),
    })
}

fn tidy_sig(v: f64, digits: usize) -> String {
    let v = format!("{v:.*e}", digits.saturating_sub(1)).parse::<f64>().unwrap_or(v) + 0.;
    format!("{v}")
}

pub type Row = (String, String);

#[derive(Clone, Debug, PartialEq)]
pub struct ResultView {
    /// Whether it holds and how far it bends; `details` holds the rest.
    pub rows: Vec<Row>,
    pub details: Vec<Row>,
    pub warnings: Vec<String>,
    /// Below 1 the part is expected to yield.
    pub yields: bool,
    pub safety: Option<f64>,
    pub peak_place: Option<PeakPlace>,
    /// mm.
    pub max_deflection: Option<f64>,
}

fn n(v: f64) -> String {
    format!("{}", display_round(v) + 0.)
}

fn v3(v: Option<&Value>) -> Option<Vec3> {
    let a = v?.as_array()?;
    let n: Vec<f64> = a.iter().filter_map(Value::as_f64).collect();
    (n.len() == 3).then(|| [n[0], n[1], n[2]])
}

fn force(f: Vec3) -> String {
    format!("{}, {}, {} N", n(f[0]), n(f[1]), n(f[2]))
}

fn point(p: Vec3, unit: Unit) -> String {
    let bare = |v: f64| {
        let s = fmt_length(v, unit);
        s.rsplit_once(' ').map_or(s.clone(), |(n, _)| n.to_string())
    };
    format!("{}, {}, {} {}", bare(p[0]), bare(p[1]), bare(p[2]), unit.id())
}

/// FundaCAD 1's formatStressResult. `supports` are the kinds sent, in order, the order of the engine's reactions.
pub fn format_result(r: &Map<String, Value>, unit: Unit, supports: &[SupportKind]) -> ResultView {
    let sf = r.get("safetyFactor").and_then(Value::as_f64);
    let num = |a: &str, b: &str| r.get(a).and_then(|v| v.get(b)).and_then(Value::as_f64);
    let peak = num("maxVonMises", "value");
    let deflection = num("maxDisplacement", "value");
    let mut rows = vec![(
        crate::i18n::t("stress.result.safetyFactor"),
        match sf.filter(|s| s.is_finite()) {
            Some(s) => n(s),
            None => crate::i18n::t("stress.result.noStress"),
        },
    )];
    if let Some(p) = peak {
        rows.push((crate::i18n::t("stress.result.peakStress"), format!("{} MPa", n(p))));
    }
    if let Some(d) = deflection {
        rows.push((crate::i18n::t("stress.result.maxDeflection"), fmt_length(d, unit)));
    }
    let mut details = Vec::new();
    let mat = r.get("material");
    if let Some(name) = mat.and_then(|m| m.get("name")).and_then(Value::as_str) {
        details.push((crate::i18n::t("stress.setup.material"), super::model::material_label(name)));
    }
    if let Some(at) = v3(r.get("maxVonMises").and_then(|m| m.get("at"))) {
        details.push((crate::i18n::t("stress.result.peakAt"), point(at, unit)));
    }
    if let Some(at) = v3(r.get("maxDisplacement").and_then(|m| m.get("at"))) {
        details.push((crate::i18n::t("stress.result.deflectionAt"), point(at, unit)));
    }
    if let Some(y) = mat.and_then(|m| m.get("yield")).and_then(Value::as_f64) {
        details.push((crate::i18n::t("stress.setup.yield"), format!("{} MPa", n(y))));
    }
    if let Some(w) = v3(r.get("weight")) {
        details.push((crate::i18n::t("stress.result.weight"), force(w)));
    }
    if let Some(a) = v3(r.get("applied")) {
        details.push((crate::i18n::t("stress.result.applied"), force(a)));
    }
    if let Some(a) = v3(r.get("reaction")) {
        details.push((crate::i18n::t("stress.result.reaction"), force(a)));
    }
    let reactions: Vec<Vec3> =
        r.get("reactions").and_then(Value::as_array).into_iter().flatten().filter_map(|v| v3(Some(v))).collect();
    // One support's reaction is the total above, so per support only with several.
    if reactions.len() > 1 {
        for (i, f) in reactions.iter().enumerate() {
            let kind = supports.get(i).map_or("", |k| k.word());
            details.push((crate::i18n::tr!("stress.result.support", i = i + 1, kind = kind), force(*f)));
        }
    }
    let mesh = r.get("mesh");
    if let (Some(e), Some(s)) = (
        mesh.and_then(|m| m.get("elements")).and_then(Value::as_u64),
        mesh.and_then(|m| m.get("size")).and_then(Value::as_f64),
    ) {
        // In mm like the Mesh size box and the engine's warnings about it.
        details.push((
            crate::i18n::t("stress.result.mesh"),
            crate::i18n::tr!("stress.result.meshLine", elements = e, size = n(s)),
        ));
    }
    let engine: Vec<String> = r
        .get("warnings")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect();
    let mut warnings = engine.clone();
    for e in r.get("errors").and_then(Value::as_array).into_iter().flatten() {
        let msg = e.get("message").and_then(Value::as_str).unwrap_or_default();
        match e.get("feature_id").and_then(Value::as_str) {
            Some(id) => warnings.push(format!("{id}: {msg}")),
            None => warnings.push(msg.to_string()),
        }
    }
    ResultView {
        rows,
        details,
        warnings,
        yields: sf.is_some_and(|s| s < 1.),
        safety: sf,
        peak_place: peak_place(&engine),
        max_deflection: deflection,
    }
}

fn word_start(s: &str, i: usize) -> bool {
    s[..i].chars().next_back().is_none_or(|c| !c.is_alphanumeric() && c != '_')
}

fn digits(s: &str) -> &str {
    &s[..s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len())]
}

/// "support 1 (supports[0].faces[1])" as the panel names the row, "Support 1".
fn rename_rows(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    loop {
        let next = [("support ", " (supports[", "Support "), ("load ", " (loads[", "Load ")]
            .into_iter()
            .filter_map(|(w, list, say)| {
                let mut from = 0;
                while let Some(i) = rest[from..].find(w).map(|i| i + from) {
                    if word_start(rest, i) {
                        return Some((i, w, list, say));
                    }
                    from = i + w.len();
                }
                None
            })
            .min_by_key(|x| x.0);
        let Some((i, w, list, say)) = next else {
            out.push_str(rest);
            return out;
        };
        let after = &rest[i + w.len()..];
        let d = digits(after);
        let tail = &after[d.len()..];
        match (d.is_empty(), tail.strip_prefix(list).and_then(|t| t.find(')').map(|c| (t, c)))) {
            (false, Some((t, c))) => {
                out.push_str(&rest[..i]);
                out.push_str(say);
                out.push_str(d);
                rest = &t[c + 1..];
            }
            _ => {
                out.push_str(&rest[..i + w.len()]);
                rest = after;
            }
        }
    }
}

/// "supports[0].spots[1] of " as "spot 2 of ".
fn rename_spots(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    'scan: while let Some(i) = rest.find(".spots[") {
        let head = &rest[..i];
        for list in ["supports[", "loads["] {
            let Some(j) = head.rfind(list) else { continue };
            let inner = &head[j + list.len()..];
            if !word_start(head, j) || inner.len() < 2 || !inner.ends_with(']') {
                continue;
            }
            let idx = &inner[..inner.len() - 1];
            if idx.is_empty() || !idx.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            let after = &rest[i + ".spots[".len()..];
            let k = digits(after);
            if let (false, Some(t)) = (k.is_empty(), after[k.len()..].strip_prefix("] of ")) {
                out.push_str(&head[..j]);
                out.push_str(&format!("spot {} of ", k.parse::<u64>().unwrap_or(0) + 1));
                rest = t;
                continue 'scan;
            }
        }
        out.push_str(&rest[..i + 1]);
        rest = &rest[i + 1..];
    }
    out.push_str(rest);
    out
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// An engine refusal in the panel's words: the request paths it gives MCP callers dropped.
pub fn panel_message(message: &str) -> String {
    capital(&rename_spots(&rename_rows(message)))
}

pub fn sentence(text: &str) -> String {
    let s = capital(text.trim());
    if s.is_empty() || s.ends_with(['.', '?', '!']) {
        s
    } else {
        format!("{s}.")
    }
}

const FINER: &str = "Stress there grows as the mesh gets finer, so read the colour a little away from it.";
const SMALLER_MESH: &str = "Set a smaller Mesh size under More options.";

/// The engine keeps its own wording for MCP callers, so a warning this does not know still shows, as a sentence.
pub fn plain_warning(w: &str) -> String {
    if w.starts_with("the peak stress is at a sharp inside corner,") {
        return format!("The peak is at a sharp inside corner. {FINER}");
    }
    if let Some((what, _)) = w.strip_prefix("the peak stress is where a ").and_then(|r| r.split_once(" ends,")) {
        return format!("The peak is where a {what} ends. {FINER}");
    }
    if w.starts_with("the largest deflection, ") && w.contains(" is more than a tenth of the part's smallest size") {
        return "The part bends more than a tenth of its smallest size. The numbers are rough for a bend this large."
            .into();
    }
    if w.starts_with("the elements (") && w.contains(") are larger than half the part's typical thickness") {
        return format!(
            "The mesh is coarse for the thinnest walls, so they read stiffer than they are. {SMALLER_MESH}"
        );
    }
    if w.starts_with("the element size grew from") {
        return "The mesh was made coarser to keep the analysis small enough to run.".into();
    }
    let k = digits(w);
    if let Some(rest) = (!k.is_empty()).then(|| &w[k.len()..]).and_then(|r| r.strip_prefix(" of the ")) {
        if let Some((kind, _)) = rest.split_once(" faces got no elements") {
            if !kind.is_empty() && kind.chars().all(|c| c.is_alphanumeric() || c == '_') {
                return format!("{k} of the {kind} faces are narrower than the mesh and hold nothing. {SMALLER_MESH}");
            }
        }
    }
    if w.starts_with("spot ") {
        if let Some((spot, rest)) = w.split_once(" (radius ") {
            if rest.contains(" mm) is smaller than the elements") {
                return format!(
                    "{} is smaller than the mesh, so the stress right at it is rough. Make it larger, or set a smaller Mesh size.",
                    panel_message(spot)
                );
            }
        }
    }
    if w.starts_with("printed parts are weaker across their layers") {
        return "A printed part is weaker across its layers, often by half. Keep a margin when the load pulls the layers apart."
            .into();
    }
    if w.starts_with("load ") {
        if let Some((load, _)) = w.split_once(" is only on fixed faces") {
            if load.ends_with(')') && load.contains(" (loads[") {
                return format!("{} is only on fixed faces, so it does nothing to the part.", panel_message(load));
            }
        }
    }
    sentence(&panel_message(w))
}
