//! Sketch dimensions that follow a parameter in the document.

#[cfg(test)]
#[path = "dim_expr_tests.rs"]
mod tests;

use fundacad_client::Doc;
use fundacad_core::params::{edit, targets};
use serde_json::{json, Value};

use super::Editor;
use crate::i18n::{t, tr};
use crate::inspector::{self, expr::Known, Formula, Kind};
use crate::prefs::units::Unit;

fn target(sketch: &str, key: &str) -> Option<Value> {
    let mut parts = key.splitn(3, '.');
    let (list, id, field) = (parts.next()?, parts.next()?, parts.next()?);
    match (list, field) {
        ("constraints", "value") => Some(json!({"kind": "constraint", "sketch": sketch, "constraint": id})),
        ("entities", _) => Some(json!({"kind": "entity", "sketch": sketch, "entity": id, "field": field})),
        _ => None,
    }
}

pub fn binding<'a>(doc: &'a Doc, sketch: &str, key: &str) -> Option<(&'a str, &'a str)> {
    let defs = edit::defs_of(doc)?;
    let wanted = target(sketch, key)?;
    defs.iter()
        .find_map(|(name, def)| (def.get("target")? == &wanted).then_some((name.as_str(), def.get("expr")?.as_str()?)))
}

/// A line length, rectangle side or circle diameter is held by a dimensional constraint.
fn driving_key(editor: &mut Editor, key: &str) -> String {
    let Some((id, field)) = key.strip_prefix("entities.").and_then(|s| s.rsplit_once('.')) else {
        return key.to_owned();
    };
    let entity = editor.entities.iter().find(|e| e["id"] == id);
    let shape = match (entity.and_then(|e| e["type"].as_str()), field) {
        (Some("circle"), "diameter") | (Some("line"), "length") => id.to_owned(),
        (Some("rectangle"), "width") => format!("{id}~0"),
        (Some("rectangle"), "height") => format!("{id}~1"),
        _ => return key.to_owned(),
    };
    let _ = editor.dimension(&shape);
    editor.dim_ask.take().map_or_else(|| key.to_owned(), |d| d.key)
}

pub fn set(doc: &mut Doc, sketch: &str, key: &str, text: &str, unit: Unit) -> Result<(), String> {
    let bad = || t("field.problem.noExpressionHere");
    let mut editor = Editor::open(doc, sketch).ok_or_else(bad)?;
    let dim = editor.dims(0.).into_iter().find(|d| d.key == key).ok_or_else(bad)?;
    if dim.driven {
        return Err(t("sketch.dim.hint.driven"));
    }
    if let Some(name) = dim.expr {
        return Err(tr!("sketch.problem.boundParameter", name = name));
    }
    let bound = binding(doc, sketch, key);
    if let Some((_, expr)) = bound.filter(|(_, e)| super::annot::is_formula(Some(e))) {
        if crate::i18n::show_stored(expr, crate::i18n::decimal_mark()) == text.trim() {
            return Ok(());
        }
    }
    let kind = if dim.angle { Kind::Angle } else { Kind::Length };
    let bare = if dim.angle { 1. } else { unit.to_mm(1.) };
    let (value, formula) = inspector::parse_edit(kind, text, bare, &Known::of(Some(doc)))?;
    let formula = formula.or_else(|| bound.map(|_| Formula { name: None, expr: value.to_string() }));
    let Some(formula) = formula else {
        editor.set_dim(key, value)?;
        return super::write(doc, sketch, &editor.entities, &editor.constraints);
    };
    // A legacy line can have parameter-driven endpoints even though its measured length has no stored field.
    if let Some(id) = key.strip_prefix("entities.").and_then(|s| s.strip_suffix(".length")) {
        let entity = editor.entities.iter().find(|e| e["id"] == id);
        if let Some(name) = ["x1", "y1", "x2", "y2"].iter().find_map(|k| entity?.get(*k)?.as_str()) {
            return Err(tr!("sketch.problem.boundParameter", name = name));
        }
    }
    let key = driving_key(&mut editor, key);
    let target = target(sketch, &key).ok_or_else(|| t("field.problem.noExpressionHere"))?;
    editor.set_dim(&key, value)?;
    let mut trial = doc.clone();
    super::write(&mut trial, sketch, &editor.entities, &editor.constraints)?;
    if !targets::target_resolves(crate::tools::features(&trial), &target) {
        return Err(t("field.problem.noExpressionHere"));
    }
    inspector::store_formula(&mut trial, &target, if dim.angle { "deg" } else { "mm" }, &formula)?;
    *doc = trial;
    Ok(())
}
