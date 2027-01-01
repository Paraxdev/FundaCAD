//! FundaCAD 1's ui/stressVerdict.ts, stressWarnings.ts and the results half of ui/stress.ts: the plain words a result
//! opens with, its rows, and the engine's warnings and refusals in the panel's words.

#[cfg(test)]
#[path = "verdict_tests.rs"]
mod tests;

use serde_json::{Map, Value};

use super::model::{SupportKind, Vec3};
use crate::i18n::sentences::found;
use crate::i18n::{t, t_with, tr, Arg};
use crate::shell::view_controls::units::{display_round, fmt_length, Unit};
use crate::viewport::refusal::plain;

/// What a part that bends first is kept at before it counts as safe, for a reply that does not say.
pub const SAFE_MARGIN: f64 = 1.5;

/// How the part gives way, by the engine's word for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Way {
    #[default]
    Bend,
    Snap,
    Split,
}

impl Way {
    fn of(word: &str) -> Way {
        match word {
            "snap" => Way::Snap,
            "split" => Way::Split,
            _ => Way::Bend,
        }
    }

    fn arg(self) -> Arg {
        Arg::from(match self {
            Way::Bend => "bend",
            Way::Snap => "snap",
            Way::Split => "split",
        })
    }
}

/// What a verdict is told from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Told {
    pub safety: Option<f64>,
    pub way: Way,
    pub place: Option<PeakPlace>,
    pub margin: f64,
    /// Whether there was a strength to judge by.
    pub judged: bool,
}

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

/// JavaScript's toPrecision(12): the float noise of a step times a count dropped.
fn tidy(v: f64) -> f64 {
    format!("{v:.11e}").parse::<f64>().unwrap_or(v) + 0.
}

/// `x` to two significant figures, rounded down for a safety margin so it is never overstated, up for an overload
/// so it is never understated. None past 100, which reads as "more than 100".
pub fn factor(x: f64, down: bool) -> Option<f64> {
    if !x.is_finite() || x > 100. {
        return None;
    }
    if x <= 0. {
        return Some(0.);
    }
    let step = 10f64.powf(x.log10().floor() - 1.);
    // The nudge keeps 9.9 / 0.1 = 98.99999 from rounding a whole step the wrong way.
    let n = if down { (x / step + 1e-9).floor() } else { (x / step - 1e-9).ceil() };
    Some(tidy(n * step))
}

#[cfg(test)]
pub fn about_factor(x: f64, down: bool) -> String {
    factor(x, down).map_or("more than 100".into(), |v| format!("{v}"))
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
    /// None past 100.
    Factor(Option<f64>),
}

/// The overload of a factor below 1: under 2x in whole percent, rounded up, otherwise as a factor.
fn overload(sf: f64) -> Over {
    let x = 1. / sf;
    if x < 2. {
        return Over::Pct(((x - 1.) * 100. - 1e-9).ceil().max(1.));
    }
    Over::Factor(factor(x, false))
}

fn place_word(place: Option<PeakPlace>) -> &'static str {
    match place {
        Some(PeakPlace::Corner) => "corner",
        Some(PeakPlace::Support) => "support",
        None => "other",
    }
}

fn yes(b: bool) -> Arg {
    Arg::from(if b { "yes" } else { "no" })
}

/// `marked` while the weakest spot's pin shows in the view.
pub fn verdict(told: Told, marked: bool) -> Verdict {
    let Told { safety, way, place, margin, judged } = told;
    let Some(sf) = safety.filter(|s| !s.is_nan()) else {
        let key = if judged { "stress.verdict.none" } else { "stress.verdict.unjudged" };
        return Verdict { level: Level::None, headline: t(key), detail: None };
    };
    let where_ = [("place", Arg::from(place_word(place))), ("marked", yes(marked)), ("way", way.arg())];
    if sf < 1. {
        let (over, pct, f) = match overload(sf) {
            Over::Pct(p) => ("pct", p, 0.),
            Over::Factor(None) => ("more", 0., 0.),
            Over::Factor(Some(f)) => ("factor", 0., f),
        };
        let mut args = where_.to_vec();
        args.extend([("over", over.into()), ("pct", pct.into()), ("factor", f.into())]);
        return Verdict {
            level: Level::Fails,
            headline: t_with("stress.verdict.failHead", &where_),
            detail: Some(t_with("stress.verdict.failDetail", &args)),
        };
    }
    let safe = factor(sf, true);
    let more = t_with("stress.verdict.moreLoad", &where_);
    let detail = match place.is_some() || marked {
        true => tr!("stress.verdict.said", headline = t_with("stress.verdict.holdDetail", &where_), detail = more),
        false => more,
    };
    let detail = Some(detail);
    let keep = sf < margin;
    let headline = t_with(
        "stress.verdict.holds",
        &[
            ("rough", yes(place.is_some())),
            ("keep", yes(keep)),
            ("over", if safe.is_some() { "about" } else { "more" }.into()),
            ("safe", safe.unwrap_or(0.).into()),
            ("margin", margin.into()),
        ],
    );
    Verdict { level: if keep { Level::Marginal } else { Level::Holds }, headline, detail }
}

/// The weakest spot's pin in the view.
pub fn weak_spot_label(sf: Option<f64>, way: Way) -> String {
    let Some(sf) = sf.filter(|s| s.is_finite()) else { return tr!("stress.verdict.weakSpot", kind = "none") };
    if sf < 1. {
        return t_with("stress.verdict.gives", &[("way", way.arg())]);
    }
    let f = factor(sf, true);
    let more = if f.is_none() { "yes" } else { "no" };
    tr!("stress.verdict.weakSpot", kind = "safe", more = more, value = f.unwrap_or(0.))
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
    let (drawn, s) = match scale {
        None => ("none", 0.),
        Some(s) if s == 0. => ("hidden", 0.),
        Some(s) if s == 1. => ("true", 1.),
        Some(s) => (if s < 1. { "smaller" } else { "larger" }, tidy_sig(s, 2)),
    };
    Some(tr!("stress.verdict.bend", length = fmt_length(max, unit), drawn = drawn, scale = s))
}

pub fn tidy_sig(v: f64, digits: usize) -> f64 {
    format!("{v:.*e}", digits.saturating_sub(1)).parse::<f64>().unwrap_or(v) + 0.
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
    pub told: Told,
    /// mm.
    pub max_deflection: Option<f64>,
    /// The engine's reply and the support kinds sent, so the panel can read it again in another language or unit.
    pub reply: Map<String, Value>,
    pub kinds: Vec<SupportKind>,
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

/// The peak of each pass over the mesh, MPa.
fn passes(mesh: Option<&Value>) -> Vec<f64> {
    let list = mesh.and_then(|m| m.get("passes")).and_then(Value::as_array);
    list.into_iter().flatten().filter_map(|p| p.get("maxVonMises").and_then(Value::as_f64)).collect()
}

/// How often the mesh was made finer and why that stopped.
fn refinement(mesh: Option<&Value>) -> Option<String> {
    const STOPS: [&str; 6] = ["off", "settled", "elements", "time", "memory", "unrefinable"];
    let stop = mesh?.get("stop")?.as_str()?;
    match passes(mesh)[..] {
        [from, .., to] => {
            let times = passes(mesh).len() - 1;
            Some(tr!("stress.result.refined", n = times, from = n(from), to = n(to), stop = stop))
        }
        _ => STOPS.contains(&stop).then(|| tr!("stress.result.refineOnce", stop = stop)),
    }
}

/// FundaCAD 1's formatStressResult. `supports` are the kinds sent, in order, the order of the engine's reactions.
pub fn format_result(r: &Map<String, Value>, unit: Unit, supports: &[SupportKind]) -> ResultView {
    let sf = r.get("safetyFactor").and_then(Value::as_f64);
    let failure = r.get("failure").filter(|f| f.is_object());
    let how = |k: &str| failure.and_then(|f| f.get(k));
    let mat = r.get("material");
    let strength = |k: &str| mat.and_then(|m| m.get(k)).and_then(Value::as_f64);
    let judged = strength("yield").or(strength("ultimate")).is_some() || mat.is_none();
    let num = |a: &str, b: &str| r.get(a).and_then(|v| v.get(b)).and_then(Value::as_f64);
    let peak = num("maxVonMises", "value");
    let deflection = num("maxDisplacement", "value");
    let mut rows = vec![(
        t("stress.result.safetyFactor"),
        match sf.filter(|s| s.is_finite()) {
            Some(s) => n(s),
            None if judged => t("stress.result.noStress"),
            None => t("stress.result.noStrength"),
        },
    )];
    if let Some(p) = peak {
        rows.push((t("stress.result.peakStress"), format!("{} MPa", n(p))));
    }
    if let Some(d) = deflection {
        rows.push((t("stress.result.maxDeflection"), fmt_length(d, unit)));
    }
    let mut details = Vec::new();
    if let Some(name) = mat.and_then(|m| m.get("name")).and_then(Value::as_str) {
        details.push((t("stress.setup.material"), super::model::material_label(name)));
    }
    if let Some(at) = v3(r.get("maxVonMises").and_then(|m| m.get("at"))) {
        details.push((t("stress.result.peakAt"), point(at, unit)));
    }
    if let Some(at) = v3(r.get("maxDisplacement").and_then(|m| m.get("at"))) {
        details.push((t("stress.result.deflectionAt"), point(at, unit)));
    }
    if let Some(y) = strength("yield").or(strength("ultimate")) {
        details.push((t("stress.setup.strength"), format!("{} MPa", n(y))));
    }
    if let Some(s) = r.get("layers").and_then(|l| l.get("strength")).and_then(Value::as_f64) {
        details.push((t("stress.result.acrossLayers"), format!("{} %", n(s * 100.))));
    }
    if let Some(w) = v3(r.get("weight")) {
        details.push((t("stress.result.weight"), force(w)));
    }
    if let Some(a) = v3(r.get("applied")) {
        details.push((t("stress.result.applied"), force(a)));
    }
    if let Some(a) = v3(r.get("reaction")) {
        details.push((t("stress.result.reaction"), force(a)));
    }
    let reactions: Vec<Vec3> =
        r.get("reactions").and_then(Value::as_array).into_iter().flatten().filter_map(|v| v3(Some(v))).collect();
    // One support's reaction is the total above, so per support only with several.
    if reactions.len() > 1 {
        for (i, f) in reactions.iter().enumerate() {
            let kind = supports.get(i).map_or("", |k| k.word());
            details.push((tr!("stress.result.support", i = i + 1, kind = kind), force(*f)));
        }
    }
    let mesh = r.get("mesh");
    if let (Some(e), Some(s)) = (
        mesh.and_then(|m| m.get("elements")).and_then(Value::as_u64),
        mesh.and_then(|m| m.get("size")).and_then(Value::as_f64),
    ) {
        // In mm like the Mesh size box and the engine's warnings about it.
        let passes = passes(mesh);
        let finest = mesh.and_then(|m| m.get("finest")).and_then(Value::as_f64).filter(|f| *f < s && passes.len() > 1);
        let line = match finest {
            Some(f) => {
                tr!("stress.result.meshRefined", elements = e, size = n(s), finest = n(f), passes = passes.len())
            }
            None => tr!("stress.result.meshLine", elements = e, size = n(s)),
        };
        details.push((t("stress.result.mesh"), line));
    }
    details.extend(refinement(mesh).map(|line| (t("stress.setup.meshDetail"), line)));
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
        let msg = plain(e.get("message").and_then(Value::as_str).unwrap_or_default());
        match e.get("feature_id").and_then(Value::as_str) {
            Some(id) => warnings.push(format!("{id}: {msg}")),
            None => warnings.push(msg),
        }
    }
    ResultView {
        rows,
        details,
        warnings,
        yields: sf.is_some_and(|s| s < 1.),
        told: Told {
            safety: sf,
            way: how("mode").and_then(Value::as_str).map_or(Way::Bend, Way::of),
            place: peak_place(&engine),
            margin: how("needs").and_then(Value::as_f64).unwrap_or(SAFE_MARGIN),
            judged,
        },
        max_deflection: deflection,
        reply: r.clone(),
        kinds: supports.to_vec(),
    }
}

fn word_start(s: &str, i: usize) -> bool {
    s[..i].chars().next_back().is_none_or(|c| !c.is_alphanumeric() && c != '_')
}

fn digits(s: &str) -> &str {
    &s[..s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len())]
}

/// The engine numbers the loads it was sent, `rows` says which of the panel's each one is.
pub fn own_loads(message: &str, rows: &[usize]) -> String {
    let named = renumber(message, "load ", |n| Some(rows.get(n.checked_sub(1)?)? + 1));
    renumber(&named, "loads[", |k| rows.get(k).copied())
}

fn renumber(text: &str, before: &str, to: impl Fn(usize) -> Option<usize>) -> String {
    let (mut out, mut rest) = (String::new(), text);
    while let Some(i) = rest.find(before) {
        let (head, tail) = rest.split_at(i + before.len());
        let n = digits(tail);
        out.push_str(head);
        out.push_str(&n.parse().ok().and_then(&to).map_or(n.to_string(), |k| k.to_string()));
        rest = &tail[n.len()..];
    }
    out + rest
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
    if s.is_empty() || s.ends_with(['.', '?', '!', '\u{3002}', '\u{ff01}', '\u{ff1f}']) {
        s
    } else {
        format!("{s}.")
    }
}

/// A warning and what to do about it, as one line.
fn with_fix(warning: String, fix: &str) -> String {
    tr!("stress.warning.withFix", warning = warning, fix = t(fix))
}

fn small_spot(spot: &str) -> String {
    let of = |shape, owner: &str| {
        let (_, key, values) = found(&[(shape, "stress.warn.smallSpot")], spot)?;
        let mut args: Vec<(&str, Arg)> = values.iter().map(|v| (v.0, v.1.parse::<u64>().unwrap_or(0).into())).collect();
        args.extend([("owner", owner.into()), ("pick", "".into())]);
        Some(t_with(key, &args))
    };
    of("spot {k} of support {i} (", "support")
        .or_else(|| of("spot {k} of load {i} (", "load"))
        .unwrap_or_else(|| tr!("stress.warn.smallSpot", owner = "other", what = panel_message(spot), pick = ""))
}

/// A warning that a run with finer detail answers, in the panel's words.
pub fn finer_helps(w: &str) -> Option<String> {
    if w.starts_with("the elements (") && w.contains(") are larger than half the part's typical thickness") {
        return Some(t("stress.warning.thinWalls"));
    }
    let k = digits(w);
    if let Some(rest) = (!k.is_empty()).then(|| &w[k.len()..]).and_then(|r| r.strip_prefix(" of the ")) {
        let kind = rest.split_once(" faces got no elements")?.0;
        let word = !kind.is_empty() && kind.chars().all(|c| c.is_alphanumeric() || c == '_');
        let n = k.parse::<u64>().unwrap_or(0);
        return word.then(|| tr!("stress.warn.narrowFaces", n = n, which = kind, pick = ""));
    }
    if w.starts_with("spot ") {
        let (spot, rest) = w.split_once(" (radius ")?;
        return rest.contains(" mm) is smaller than the elements").then(|| small_spot(spot));
    }
    moved(w).filter(|_| w.contains("a fine refinement"))
}

/// The peak still moved with the last pass.
fn moved(w: &str) -> Option<String> {
    let pct = w.strip_prefix("the peak stress moved by ")?.split_once("% with the last")?.0;
    Some(tr!("stress.warn.unsettled", pct = pct.parse::<f64>().unwrap_or(0.), pick = ""))
}

/// The engine keeps its own wording for MCP callers, so a warning this does not know still shows, as a sentence.
/// After a run with `fine` detail only a smaller Mesh size is left to advise, before it the panel has a button.
pub fn plain_warning(w: &str, fine: bool) -> String {
    if let Some(said) = finer_helps(w) {
        return if fine { with_fix(said, "stress.warning.smallerMesh") } else { said };
    }
    if w.starts_with("the peak stress is at a sharp inside corner,") {
        return t("stress.warn.corner");
    }
    if let Some((what, _)) = w.strip_prefix("the peak stress is where a ").and_then(|r| r.split_once(" ends,")) {
        let edge = match what {
            "fixed spot" => "fixedSpot",
            "fixed face" => "fixed",
            "pinned face" => "pinned",
            "slider face" => "slider",
            _ => "other",
        };
        return tr!("stress.warn.supportEnd", edge = edge, what = what);
    }
    if w.starts_with("the largest deflection, ") && w.contains(" is more than a tenth of the part's smallest size") {
        return t("stress.warn.bigBend");
    }
    if w.starts_with("the element size grew from") || w.starts_with("maxElements is capped at") {
        return t("stress.warn.coarser");
    }
    if w.starts_with("the refinement stopped after ") {
        return t("stress.warn.unrefined");
    }
    if let Some(said) = moved(w) {
        return said;
    }
    if w.starts_with("printed parts are weaker across their layers") {
        return t("stress.warn.printed");
    }
    if let Some(load) = w.strip_prefix("load ") {
        if let Some((load, _)) = load.split_once(" is only on fixed faces") {
            let i = digits(load);
            if !i.is_empty() && load[i.len()..].starts_with(" (loads[") && load.ends_with(')') {
                return tr!("stress.warn.deadLoad", i = i.parse::<u64>().unwrap_or(0));
            }
        }
    }
    sentence(&panel_message(w))
}
