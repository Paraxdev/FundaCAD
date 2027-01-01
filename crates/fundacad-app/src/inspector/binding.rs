//! A field edit keeps the expression as well as its preview, so a change to a parameter reaches the field.

#[cfg(test)]
#[path = "binding_tests.rs"]
mod tests;

use fundacad_client::Doc;
use fundacad_core::params::{
    edit, extract_refs,
    targets::{feature_target, target_resolves},
};
use serde_json::{json, Value};

use super::{expr::Known, fields, parse, Kind, NumRow};
use crate::document::Target;
use crate::i18n::sentences::parameter_problem;
use crate::timeline::ops::CONDITION;

#[derive(Clone, Debug, PartialEq)]
pub struct Formula {
    pub name: Option<String>,
    pub expr: String,
}

pub fn parse_edit(kind: Kind, raw: &str, bare: f64, known: &Known) -> Result<(f64, Option<Formula>), String> {
    let (name, text) = match raw.trim().split_once('=') {
        Some((name, text)) if !text.starts_with('=') && !name.ends_with(['!', '<', '>']) => {
            (Some(name.trim().to_owned()), text.trim())
        }
        _ => (None, raw.trim()),
    };
    let value = super::parse_with(kind, text, bare, known)?;
    let expr = crate::i18n::read_typed(text, crate::i18n::decimal_mark()).map_err(|e| e.to_string())?;
    if parse::literal(&expr) || (name.is_none() && extract_refs(&expr).is_ok_and(|refs| refs.is_empty())) {
        return Ok((value, name.map(|name| Formula { name: Some(name), expr: value.to_string() })));
    }
    let expr = if kind == Kind::Length && bare != 1. { super::expr::in_mm(&expr, bare, known)? } else { expr };
    Ok((value, Some(Formula { name, expr })))
}

/// The field's stored units can differ from its readout, as with a fillet's profile.
pub(super) fn bind_field(doc: &mut Doc, target: &Target, kind: Kind, formula: &Formula) -> Result<Vec<String>, String> {
    let bad = || crate::i18n::t("field.problem.noExpressionHere");
    let field = match target {
        Target::Field { feature, key } => json!({"kind": "feature", "feature": feature, "field": key}),
        Target::Def(name) => doc["paramDefs"][name].get("target").cloned().ok_or_else(bad)?,
    };
    let id = field["feature"].as_str().ok_or_else(bad)?;
    let key = field["field"].as_str().ok_or_else(bad)?;
    let f = crate::tools::feature(doc, id).ok_or_else(bad)?;
    let ty = f["type"].as_str().ok_or_else(bad)?;
    let unit = match kind {
        Kind::Length => "mm",
        Kind::Angle => "deg",
        Kind::Count => "count",
    };
    let mut formula = formula.clone();
    let (scale, offset) = fields::shown_map(ty, key);
    if scale != 1. || offset != 0. {
        formula.expr = match formula.expr.parse::<f64>() {
            Ok(number) => fields::stored_value(ty, key, number).to_string(),
            Err(_) => format!("(({}) - {offset}) / {scale}", formula.expr),
        };
    }
    store_formula(doc, &field, unit, &formula)
}

/// The condition of the step `id` as someone would type it, None without one.
pub fn condition(doc: &Doc, id: &str) -> Option<String> {
    let mark = crate::i18n::decimal_mark();
    let expr = super::binding(doc, id, CONDITION).and_then(|(_, d)| d.get("expr")).and_then(Value::as_str);
    let text = match (expr, crate::tools::feature(doc, id)?.get(CONDITION)?) {
        (Some(expr), _) => expr.to_owned(),
        (None, Value::String(name)) => name.clone(),
        (None, value) => value.to_string(),
    };
    Some(crate::i18n::show_stored(&text, mark))
}

/// A typed condition, None for a blank one.
pub fn parse_condition(typed: &str) -> Result<Option<(f64, Option<Formula>)>, String> {
    let typed = typed.trim();
    (!typed.is_empty()).then(|| parse_edit(Kind::Count, typed, 1., &super::expr::known())).transpose()
}

/// No parameter writes the field any more, and the one that did goes unless something else reads it.
pub fn unbind(doc: &mut Doc, id: &str, key: &str) -> Result<(), String> {
    let Some(name) = super::binding(doc, id, key).map(|(name, _)| name.clone()) else { return Ok(()) };
    if let Some(def) = doc["paramDefs"][&name].as_object_mut() {
        def.remove("target");
    }
    if edit::delete_blockers(doc, &name).is_none() {
        edit::delete_param(doc, &name)?;
    }
    Ok(())
}

/// Writes the number or formula that skips the step while it is 0. None removes it, with the parameter behind it
/// unless something else reads that.
pub fn set_condition(doc: &mut Doc, id: &str, edit: Option<&(f64, Option<Formula>)>) -> Result<(), String> {
    let mut trial = doc.clone();
    if let Some((value, Some(formula))) = edit {
        super::feature_mut(&mut trial, id)?.insert(CONDITION.into(), crate::document::number(*value));
        let target = Target::Field { feature: id.into(), key: CONDITION.into() };
        bind_field(&mut trial, &target, Kind::Count, formula)?;
    } else {
        unbind(&mut trial, id, CONDITION)?;
        let f = super::feature_mut(&mut trial, id)?;
        match edit {
            Some((value, _)) => f.insert(CONDITION.into(), crate::document::number(*value)),
            None => f.remove(CONDITION),
        };
    }
    *doc = trial;
    Ok(())
}

impl NumRow {
    pub fn parse_edit(&self, raw: &str) -> Result<(f64, Option<Formula>), String> {
        let (value, formula) = parse_edit(self.kind, raw, 1., &super::expr::known())?;
        if let Some(why) = super::value_problem(&self.label, self.rule, value) {
            return Err(why);
        }
        Ok((value, formula))
    }
}

/// The parameter table writes all its targets at once. Check only new or changed angles so older files remain editable.
pub fn check_bound_angles(before: &Doc, after: &Doc) -> Result<(), String> {
    let Some(defs) = edit::defs_of(after) else { return Ok(()) };
    for (id, key) in defs.values().filter_map(feature_target) {
        let Some(f) = crate::tools::feature(after, id) else { continue };
        let Some(limit) = super::angle_limit(f["type"].as_str().unwrap_or_default(), key) else { continue };
        let Some(value) = f[key].as_f64() else { continue };
        if value.abs() <= limit {
            continue;
        }
        let prior = crate::tools::feature(before, id).and_then(|f| f[key].as_f64());
        if prior == Some(value) && super::bound(before, id, key) {
            continue;
        }
        let label = crate::i18n::t(if key == "angle" { "field.angle" } else { "field.taper" });
        let rule = fields::Rule { at_least: Some(-limit), at_most: Some(limit), ..Default::default() };
        if let Some(why) = super::value_problem(&label, rule, value) {
            return Err(why);
        }
    }
    Ok(())
}

/// Commit only after the name, expression and target all check out. An older binding keeps its place and metadata.
pub fn store_formula(doc: &mut Doc, target: &Value, unit: &str, formula: &Formula) -> Result<Vec<String>, String> {
    if !target_resolves(crate::tools::features(doc), target) {
        return Err(parameter_problem(edit::TARGET_GONE.to_owned()));
    }
    let mut trial = doc.clone();
    let mut defs = edit::table(doc);
    let existing = defs.iter().find(|(_, d)| d.get("target") == Some(target)).map(|(n, _)| n.clone());
    let name = formula.name.clone().or_else(|| existing.clone()).unwrap_or_else(|| edit::next_d_name(&defs));
    if let Some(old) = existing {
        if old != name {
            edit::rename_param(&mut trial, &old, &name).map_err(parameter_problem)?;
        }
    } else {
        if formula.name.is_some() {
            edit::validate_name(&defs, &name).map_err(parameter_problem)?;
        }
        defs.insert(name.clone(), json!({"unit": unit, "target": target, "expr": "0", "value": 0}));
        trial.insert("paramDefs".into(), Value::Object(defs));
    }
    let changes = edit::set_param_expr(&mut trial, &name, &formula.expr).map_err(parameter_problem)?;
    if let Some(why) = changes.issues.get(&name) {
        return Err(parameter_problem(why.clone()));
    }
    check_bound_angles(doc, &trial)?;
    let released = crate::sketch::solve::resolve_changed(&mut trial, &changes.sketches)?;
    *doc = trial;
    Ok(released)
}
