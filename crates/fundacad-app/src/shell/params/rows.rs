//! The rows the Parameters panel lists, read from the document as ParamsDialog.vue reads them.

use fundacad_core::params::{edit, targets::target_resolves};
use serde_json::{Map, Value};

use super::super::history::format_value;
use crate::document::meta;
use crate::i18n::{sentences::parameter_problem, t, tr};

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub name: String,
    pub expr: String,
    pub value: String,
    pub unit: String,
    pub comment: String,
    /// What a model parameter's target is, None on a user parameter.
    pub drives: Option<String>,
    /// Why the value is a stale cache.
    pub issue: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rows {
    pub user: Vec<Row>,
    pub model: Vec<Row>,
}

impl Rows {
    pub fn find(&self, name: &str) -> Option<&Row> {
        self.user.iter().chain(&self.model).find(|r| r.name == name)
    }
}

/// A value in its unit: lengths in mm, angles in degrees, counts plain.
pub fn value_text(value: f64, unit: &str) -> String {
    let v = format_value(value);
    match unit {
        "deg" => format!("{v}\u{b0}"),
        "count" => v,
        _ => format!("{v} mm"),
    }
}

fn feature<'a>(doc: &'a Map<String, Value>, id: &str) -> Option<&'a Map<String, Value>> {
    let all = doc.get("features").and_then(Value::as_array)?;
    all.iter().filter_map(Value::as_object).find(|f| f.get("id").and_then(Value::as_str) == Some(id))
}

fn feature_name(doc: &Map<String, Value>, id: &str) -> String {
    match feature(doc, id) {
        Some(f) => format!("{} {id}", meta(f).1),
        None => id.to_owned(),
    }
}

/// A field of a step as its settings label it.
fn step_field(doc: &Map<String, Value>, id: &str, field: &str) -> String {
    let label = feature(doc, id).and_then(|f| crate::inspector::number_label(doc, f, field));
    format!("{} \u{b7} {}", feature_name(doc, id), label.unwrap_or_else(|| field.to_owned()))
}

/// A field of a sketch's shape or pattern. A coordinate keeps its letter.
fn sketch_field(field: &str) -> String {
    match field {
        "angle" => t("field.angle"),
        "boxWidth" | "width" => t("field.width"),
        "count" => t("field.count"),
        "countX" => t("field.countX"),
        "countY" => t("field.countY"),
        "diameter" => t("field.diameter"),
        "height" => t("field.height"),
        "radius" => t("field.radius"),
        "rings" => t("sketch.pattern.rings"),
        "sides" => t("sketch.dim.sides"),
        "spacing" => t("field.spacing"),
        "spacingX" => t("field.spacingX"),
        "spacingY" => t("field.spacingY"),
        other => other.to_owned(),
    }
}

/// What a target drives, in the words of the Vue panel.
fn drives(doc: &Map<String, Value>, target: &Value) -> String {
    let s = |k: &str| target.get(k).and_then(Value::as_str).unwrap_or_default();
    match s("kind") {
        "feature" => step_field(doc, s("feature"), s("field")),
        "constraint" => tr!("params.drives.dimension", feature = feature_name(doc, s("sketch"))),
        "entity" => {
            tr!("params.drives.field", field = sketch_field(s("field")), feature = feature_name(doc, s("sketch")))
        }
        "pattern" => {
            tr!("params.drives.pattern", field = sketch_field(s("field")), feature = feature_name(doc, s("sketch")))
        }
        other => other.to_owned(),
    }
}

/// Why `name` cannot be deleted while other things read it.
pub fn delete_refusal(doc: &Map<String, Value>, name: &str) -> Option<String> {
    let said = |r: &edit::Reference| match r {
        edit::Reference::Param(name) => name.clone(),
        edit::Reference::Check(message) => tr!("params.reference.check", message = message),
        edit::Reference::Configuration { name, param } => {
            tr!("params.reference.configuration", name = name, param = param)
        }
        edit::Reference::Step { id, field, .. } => step_field(doc, id, field),
        edit::Reference::Shape { sketch, field, .. } => {
            tr!("params.drives.field", field = sketch_field(field), feature = feature_name(doc, sketch))
        }
    };
    let refs: Vec<String> = edit::references_to(doc, name).iter().map(said).collect();
    (!refs.is_empty()).then(|| tr!("params.referencedBy", name = name, refs = refs.join(", ")))
}

pub fn rows(doc: &Map<String, Value>) -> Rows {
    let defs = edit::table(doc);
    let mut trial = doc.clone();
    if !trial.contains_key("paramDefs") {
        trial.insert("paramDefs".into(), Value::Object(defs.clone()));
    }
    let issues = edit::recompute(&mut trial).issues;
    let features = doc.get("features").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    let mut out = Rows::default();
    for (name, d) in &defs {
        let s = |k: &str| d.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
        let target = d.get("target");
        let row = Row {
            name: name.clone(),
            expr: s("expr"),
            value: value_text(d.get("value").and_then(Value::as_f64).unwrap_or(0.), &s("unit")),
            unit: s("unit"),
            comment: s("comment"),
            drives: target.map(|t| drives(doc, t)),
            issue: issues
                .get(name)
                .cloned()
                .or_else(|| target.filter(|t| !target_resolves(features, t)).map(|_| edit::TARGET_GONE.to_owned()))
                .map(parameter_problem),
        };
        if target.is_some() {
            out.model.push(row);
        } else {
            out.user.push(row);
        }
    }
    out
}

#[cfg(test)]
#[path = "rows_tests.rs"]
mod tests;
