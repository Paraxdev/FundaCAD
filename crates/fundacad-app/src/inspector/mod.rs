//! The rows of one feature, FeatureProperties.vue's model: what the build said of it, what it is applied to, its
//! choices, switches and numbers, and the document edit behind each. A sketch's numbers are its dimensions, file rows come only from plugins.

mod bare_lengths;
mod binding;
mod build_rows;
pub(crate) mod expr;
pub(crate) mod fields;
mod hole;
pub(crate) mod options;
pub(crate) mod parse;
mod targets;
pub(crate) mod tips;

use serde_json::{json, Map, Value};

pub use binding::{
    check_bound_angles, condition, parse_condition, parse_edit, set_condition, store_formula, unbind, Formula,
};
pub use fields::{num_fields, value_problem, Kind, Rule};
pub use hole::diameter as hole_diameter;
pub use options::{Choice, ChoiceField, Opt, ToggleField};
pub use parse::{parse, parse_in, parse_with};
pub use targets::{TargetField, TargetKind};

use crate::document::Target;
use crate::tools::thread::standard;
use crate::viewport::FeatureIssue;

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Readout(String),
    /// What the last build said of the feature, the note its History step carries.
    Note {
        text: String,
        warning: bool,
    },
    /// The features a pattern repeats, by name. Which ones is chosen by pointing before Pattern starts.
    Repeats {
        names: String,
    },
    /// What the feature is applied to, counted.
    Target {
        label: &'static str,
        text: String,
        empty: bool,
    },
    Choice(ChoiceRow),
    Toggle {
        field: &'static str,
        label: &'static str,
        on: bool,
    },
    Number(NumRow),
    /// A string the feature writes out, Text on Face's letters.
    Text {
        field: &'static str,
        label: &'static str,
        value: String,
    },
    /// A file a plugin's feature reads, by its path.
    File {
        field: &'static str,
        label: &'static str,
        path: Option<String>,
        filter: (&'static str, &'static [&'static str]),
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChoiceRow {
    pub field: &'static str,
    pub label: &'static str,
    pub options: Vec<Choice>,
    pub current: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NumRow {
    pub field: String,
    pub label: String,
    pub kind: Kind,
    pub rule: Rule,
    /// None while the feature leaves the field out and nothing stands in for it.
    pub value: Option<f64>,
    /// A bound expression, shown in place of the number and read only.
    pub expr: Option<String>,
    /// Where an edit goes, None while the value is bound to an expression.
    pub target: Option<Target>,
}

type Feature = Map<String, Value>;

fn features(doc: &Map<String, Value>) -> Vec<&Feature> {
    doc.get("features").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object).collect()
}

fn id_of(f: &Feature) -> &str {
    f.get("id").and_then(Value::as_str).unwrap_or_default()
}

fn type_of(f: &Feature) -> &str {
    f.get("type").and_then(Value::as_str).unwrap_or_default()
}

/// The parameter that drives `features[id].key`, by name.
pub(crate) fn binding<'a>(doc: &'a Map<String, Value>, id: &str, key: &str) -> Option<(&'a String, &'a Value)> {
    doc.get("paramDefs")?.as_object()?.iter().find(|(_, d)| {
        let t = d.get("target");
        let s = |k: &str| t.and_then(|t| t.get(k)).and_then(Value::as_str);
        s("kind") == Some("feature") && s("feature") == Some(id) && s("field") == Some(key)
    })
}

/// The number fields of step `id` a parameter drives, which a handle must not write over.
pub(crate) fn driven_fields(doc: &Map<String, Value>, id: &str) -> Vec<String> {
    rows(doc, id, &[])
        .into_iter()
        .filter_map(|r| match r {
            Row::Number(n) if !matches!(n.target, Some(Target::Field { .. })) => Some(n.field),
            _ => None,
        })
        .collect()
}

/// Whether a parameter drives `key` of the step `id`.
pub fn bound(doc: &Map<String, Value>, id: &str, key: &str) -> bool {
    binding(doc, id, key).is_some()
}

fn is_plain_number(expr: &str) -> bool {
    expr.trim().parse::<f64>().is_ok_and(f64::is_finite)
}

/// The string fields a feature type shows as a typed row, by field and label.
fn text_fields(ty: &str) -> &'static [(&'static str, &'static str)] {
    match ty {
        "textOnFace" => &[("text", "tool.text")],
        _ => &[],
    }
}

/// The rows FeatureProperties shows for `id`, in its order. Empty when the document has no such feature.
pub fn rows(doc: &Map<String, Value>, id: &str, issues: &[FeatureIssue]) -> Vec<Row> {
    let all = features(doc);
    let Some(f) = all.iter().copied().find(|f| id_of(f) == id) else { return Vec::new() };
    let ty = type_of(f);
    let mut out = Vec::new();
    if let Some(i) = issues.iter().find(|i| i.feature_id == id && !i.message.is_empty()) {
        out.push(Row::Note { text: i.message.clone(), warning: i.warning });
    }
    let repeats: Vec<String> = f
        .get("features")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(|r| match all.iter().find(|x| id_of(x) == r) {
            Some(src) => {
                let own = src.get("name").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty());
                own.map_or_else(|| crate::document::meta(src).1, str::to_string)
            }
            None => r.to_string(),
        })
        .collect();
    if !repeats.is_empty() {
        out.push(Row::Repeats { names: repeats.join(", ") });
    }
    for t in targets::targets_for(ty, f) {
        let entries = targets::read_target(f, &t);
        let unset =
            t.region && entries.is_empty() && f.get("sketch").is_none_or(|k| k.as_str().is_none_or(str::is_empty));
        let text = if unset { "nothing selected".into() } else { targets::describe(&t, &entries) };
        out.push(Row::Target { label: t.label, text, empty: entries.is_empty() });
    }
    for &(field, label) in text_fields(ty) {
        let value = f.get(field).and_then(Value::as_str).unwrap_or_default().to_string();
        out.push(Row::Text { field, label, value });
    }
    let catalog = ty == "thread" && standard::standard(f);
    let fixed = |key| bound(doc, id, key) || f.get(key).is_some_and(Value::is_string);
    if catalog {
        standard::rows(f, &mut out, fixed("pitch"), fixed("clearance"));
    }
    for c in options::choice_fields(ty).iter().filter(|c| options::field_applies(ty, c.field, f)) {
        let (options, current) = match (ty, c.field) {
            ("patternCircular", "axis") => options::pattern_axis_choice(f, &all),
            ("mechanism", "drive") => options::mechanism_drive_choice(f),
            ("split", "plane") => options::modify::split_plane_choice(f, &all),
            ("revolve", "axis") => build_rows::revolve_axis_choice(doc, f, &all),
            ("sweep" | "patternPath" | "pipe", "path") => build_rows::path_choice(f, &all),
            ("textOnFace", "font") => options::font_choice(f),
            _ => options::datum_choice_row(ty, f, c.field, &all).unwrap_or_else(|| {
                (
                    c.options.iter().map(|&(v, l)| Choice { value: v.into(), label: crate::i18n::t(l) }).collect(),
                    options::choice_value(ty, f, c),
                )
            }),
        };
        out.push(Row::Choice(ChoiceRow { field: c.field, label: c.label, options, current }));
    }
    for t in options::toggle_fields(ty).iter().filter(|t| options::field_applies(ty, t.field, f)) {
        out.push(Row::Toggle { field: t.field, label: t.label, on: options::toggle_value(f, t) });
    }
    let files = crate::plugins::features::kind(ty).map_or(&[][..], |k| k.files);
    for file in files.iter().filter(|x| options::field_applies(ty, x.field, f)) {
        let path = f.get(file.field).and_then(Value::as_str).filter(|p| !p.is_empty()).map(str::to_owned);
        out.push(Row::File { field: file.field, label: file.label, path, filter: file.filter });
    }
    let params = crate::sketch::solve::params(doc);
    for n in num_fields(ty, f, &params).into_iter().filter(|n| options::field_applies(ty, &n.key, f)) {
        if catalog
            && ((n.key == "pitch" && !fixed("pitch"))
                || (n.key == "clearance"
                    && !fixed("clearance")
                    && !f.get("clearance").and_then(Value::as_f64).is_some_and(|v| v > 0.)))
        {
            continue;
        }
        let mut row = num_row(doc, f, ty, n);
        if catalog {
            match row.field.as_str() {
                "starts" => row.rule.at_most = Some(8.),
                "offset" | "clearance" => row.rule.at_least = Some(0.),
                "length" => row.rule.positive = true,
                _ => {}
            }
        }
        if ty == "mechanism" {
            let read = |k: &str| f.get(k).and_then(Value::as_f64);
            let value = options::drive_field(f).and_then(read);
            (row.rule.at_least, row.rule.at_most) = match row.field.as_str() {
                "min" => (None, value.or(read("max"))),
                "max" => (value.or(read("min")), None),
                "offset" | "angle" => (read("min"), read("max")),
                _ => (row.rule.at_least, row.rule.at_most),
            };
        }
        out.push(Row::Number(row));
    }
    out
}

/// The field and kind behind the Target row labelled `label` of feature `id`.
pub fn target_field(doc: &Map<String, Value>, id: &str, label: &str) -> Option<(&'static str, TargetKind)> {
    let f = features(doc).into_iter().find(|f| id_of(f) == id)?;
    targets::targets_for(type_of(f), f).into_iter().find(|t| t.label == label).map(|t| (t.field, t.kind))
}

/// The label the Number row of a feature's `key` carries, None when it has no such row.
pub fn number_label(doc: &Map<String, Value>, f: &Map<String, Value>, key: &str) -> Option<String> {
    let ty = type_of(f);
    let n = num_fields(ty, f, &crate::sketch::solve::params(doc)).into_iter().find(|n| n.key == key)?;
    Some(options::field_label(ty, key, f).map_or(n.label, crate::i18n::t))
}

fn num_row(doc: &Map<String, Value>, f: &Feature, ty: &str, n: fields::NumField) -> NumRow {
    let id = id_of(f);
    let label = options::field_label(ty, &n.key, f).map_or(n.label, crate::i18n::t);
    let own = Target::Field { feature: id.to_string(), key: n.key.clone() };
    let (cur, scale) = crate::sketch::dims::virtual_field(f, &n.key)
        .map_or((fields::read_field(f, &n.key), 1.), |(v, k)| (Some(v), k));
    let sketch_binding = (ty == "sketch").then(|| crate::sketch::dim_expr::binding(doc, id, &n.key)).flatten();
    let (value, expr, target) = match (binding(doc, id, &n.key), cur) {
        (Some((name, d)), _) => {
            let expr = d.get("expr").and_then(Value::as_str).unwrap_or_default();
            let value = d.get("value").and_then(Value::as_f64).map(|v| fields::shown_value(ty, &n.key, v));
            if is_plain_number(expr) {
                (value, None, Some(Target::Def(name.clone())))
            } else {
                (value, Some(expr.to_string()), None)
            }
        }
        (None, Some(Value::Number(v))) => {
            (v.as_f64().map(|v| fields::shown_value(ty, &n.key, v * scale)), None, Some(own))
        }
        // A field holding a parameter's name, as files from before the table were written.
        (None, Some(Value::String(name))) => {
            let v = doc.get("parameters").and_then(|p| p.get(name)).and_then(Value::as_f64);
            (Some(fields::shown_value(ty, &n.key, v.unwrap_or(0.) * scale)), Some(name.clone()), None)
        }
        (None, _) => (fields::absent_value(ty, &n.key).map(|v| fields::shown_value(ty, &n.key, v)), None, Some(own)),
    };
    let (expr, target) = match sketch_binding {
        Some((_, text)) if !is_plain_number(text) => (Some(text.to_owned()), None),
        _ => (expr, target),
    };
    NumRow { rule: fields::value_rule(ty, &n.key), field: n.key, label, kind: n.kind, value, expr, target }
}

fn feature_mut<'a>(doc: &'a mut Map<String, Value>, id: &str) -> Result<&'a mut Feature, String> {
    doc.get_mut("features")
        .and_then(Value::as_array_mut)
        .and_then(|fs| fs.iter_mut().find(|f| f.get("id").and_then(Value::as_str) == Some(id)))
        .and_then(Value::as_object_mut)
        .ok_or_else(|| format!("the document has no feature {id}"))
}

/// The patch `setOption` writes for a choice or a switch, None when the choice changes nothing.
pub fn option_patch(doc: &Map<String, Value>, id: &str, field: &str, value: &Value) -> Option<options::Patch> {
    if options::datum_choice_is_no_op(field, value) {
        return None;
    }
    let f = features(doc).into_iter().find(|f| id_of(f) == id)?;
    let ty = type_of(f);
    if ty == "thread" && matches!(field, "threadSystem" | "threadSize" | "boreAt" | "printFit") {
        let key = if field == "printFit" { "clearance" } else { "pitch" };
        if !standard::standard(f) || bound(doc, id, key) || f.get(key).is_some_and(Value::is_string) {
            return None;
        }
        return standard::patch(f, field, value);
    }
    let s = value.as_str().unwrap_or_default();
    let mut patch: options::Patch = vec![(field.to_string(), (!value.is_null()).then(|| value.clone()))];
    if ty == "patternCircular" && field == "axis" {
        patch = options::pattern_axis_patch(s)?;
    }
    if ty == "split" && field == "plane" {
        patch = options::modify::split_plane_patch(s)?;
    }
    if matches!(ty, "move" | "duplicate") && field == "copy" {
        patch = options::modify::copy_patch(value == &Value::Bool(true));
    }
    if ty == "revolve" && field == "axis" {
        patch = build_rows::revolve_axis_patch(doc, f, &features(doc), s)?;
    }
    if ty == "textOnFace" && field == "font" && s.is_empty() {
        patch = vec![(field.to_string(), None)];
    }
    if matches!(ty, "sweep" | "patternPath" | "pipe") && field == "path" && s.is_empty() {
        return None;
    }
    if matches!(ty, "patternPath" | "pipe") && field == "path" {
        patch.push(("edges".into(), None));
    }
    if ty == "patternPath" && field == "spread" && s == "distance" && f.get("spacing").is_none_or(Value::is_null) {
        patch.push(("spacing".into(), Some(json!(10))));
    }
    if ty == "mechanism" && field == "drive" && f.get("drive") != Some(value) {
        patch = options::mechanism_drive_patch(s);
    }
    if ty == "hole" {
        patch = hole::choice_patch(f, field, value, |k| binding(doc, id, k).is_some());
    }
    let no_distance2 = f.get("distance2").is_none_or(Value::is_null);
    if ty == "chamfer" && field == "chamferType" && s == "twoDistance" && no_distance2 {
        patch.push(("distance2".into(), f.get("distance").cloned()));
    }
    if ty == "pipe" && field == "hollow" {
        if bound(doc, id, "thickness") {
            return None;
        }
        patch = options::hollow_patch(f, value == &Value::Bool(true));
    }
    if ty == "extrude" && field == "thin" {
        patch = options::thin_toggle_patch(f, value == &Value::Bool(true));
    }
    Some(patch)
}

/// A choice or a switch written onto the feature: no expression path and no unit.
pub fn set_option(doc: &mut Map<String, Value>, id: &str, field: &str, value: &Value) -> Result<(), String> {
    let Some(patch) = option_patch(doc, id, field, value) else { return Ok(()) };
    let f = feature_mut(doc, id)?;
    for (k, v) in patch {
        match v {
            Some(v) => f.insert(k, v),
            None => f.remove(&k),
        };
    }
    options::canonical_mirror_plane(f);
    Ok(())
}

/// The stored value of what a row bound to the parameter `name` shows, through the feature field it drives.
fn def_stored(doc: &Map<String, Value>, name: &str, shown: f64) -> f64 {
    let t = doc.get("paramDefs").and_then(|d| d.get(name)).and_then(|d| d.get("target"));
    let s = |k: &str| t.and_then(|t| t.get(k)).and_then(Value::as_str);
    if s("kind") != Some("feature") {
        return shown;
    }
    let (Some(id), Some(field)) = (s("feature"), s("field")) else { return shown };
    features(doc).into_iter().find(|f| id_of(f) == id).map_or(shown, |f| fields::stored_value(type_of(f), field, shown))
}

/// FundaCAD 1's draftTool limit, past it the faces fold over.
const MAX_DRAFT_DEG: f64 = 60.0;
/// pressPullTool.ts MAX_PP_TAPER, just under the engine's 89 degree fold.
pub const MAX_PP_TAPER: f64 = 88.0;

fn angle_limit(ty: &str, key: &str) -> Option<f64> {
    match (ty, key) {
        ("draft", "angle") => Some(MAX_DRAFT_DEG),
        ("press-pull", "taper") => Some(MAX_PP_TAPER),
        _ => None,
    }
}

pub fn apply_edit(
    doc: &mut Map<String, Value>,
    target: &Target,
    kind: Kind,
    raw: &str,
    value: f64,
    formula: Option<&Formula>,
) -> Result<Vec<String>, String> {
    if let Target::Field { feature, key } = target {
        let sketch = crate::sketch::feature(doc, feature).is_some_and(|f| type_of(f) == "sketch");
        if sketch && (formula.is_some() || crate::sketch::dim_expr::binding(doc, feature, key).is_some()) {
            crate::sketch::dim_expr::set(doc, feature, key, raw, crate::prefs::units::Unit::Mm)?;
            return Ok(Vec::new());
        }
    }
    match formula {
        Some(formula) => binding::bind_field(doc, target, kind, formula),
        None => set_number_noting(doc, target, value),
    }
}

/// A number written where its row points: a parameter through the table, a feature field rounded to what it holds,
/// and left out again when it is the value an absent field means.
pub fn set_number(doc: &mut Map<String, Value>, target: &Target, value: f64) -> Result<(), String> {
    set_number_noting(doc, target, value).map(drop)
}

/// As `set_number`, with the names of the sketch's soft relations the new number let go.
pub fn set_number_noting(doc: &mut Map<String, Value>, target: &Target, value: f64) -> Result<Vec<String>, String> {
    let Target::Field { feature, key } = target else {
        let value = match target {
            Target::Def(name) => def_stored(doc, name, value),
            _ => value,
        };
        let mut trial = doc.clone();
        crate::document::apply(&mut trial, target, value)?;
        check_bound_angles(doc, &trial)?;
        *doc = trial;
        return Ok(crate::sketch::solve::resolve_sketches(doc));
    };
    if !value.is_finite() {
        return Err(format!("{value} is not a finite number"));
    }
    let params = crate::sketch::solve::params(doc);
    let f = feature_mut(doc, feature)?;
    let ty = type_of(f).to_string();
    if !num_fields(&ty, f, &params).iter().any(|n| &n.key == key) {
        return Err(format!("{key} is no number of {feature}"));
    }
    let mut v = fields::coerce(key, fields::stored_value(&ty, key, value));
    if ty == "fillet" && key == "profile" {
        v = ((v.clamp(-1., 1.) * 50.).round() / 50. * 100.).round() / 100.;
    }
    if let Some(limit) = angle_limit(&ty, key) {
        v = v.clamp(-limit, limit);
    }
    let left_out = fields::absent_value(&ty, key) == Some(v) && !fields::written_at_absent(&ty, key);
    let next = (!left_out).then(|| crate::document::number(v));
    let was = fields::read_field(f, key).cloned();
    if was == next {
        return Ok(Vec::new());
    }
    if !fields::write_field(f, key, next) {
        return Err(format!("the document has no {key} on {feature}"));
    }
    if ty == "sketch" {
        return Ok(crate::sketch::solve::resolve_feature(doc, feature, Some(key)));
    }
    Ok(Vec::new())
}

#[cfg(test)]
#[path = "feature_rows_tests.rs"]
mod tests;
