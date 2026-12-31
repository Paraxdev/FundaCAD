//! Solves a sketch as the document stores it, for an edit made without the app's sketcher.

use fundacad_core::schema::sketch::SketchEntity;
use serde_json::Value;

use crate::{dimensions::size_turned, resolve_entities, soft, solve_keeping_axes, write_back, Constraint, Entity};

/// `params` is the document's evaluated table. After an error the feature may be left half written.
pub fn solve(feature: &mut Value, params: &Value) -> Result<(), String> {
    let Some(raw_constraints) = feature.get("constraints") else { return Ok(()) };
    let relations = raw_constraints.as_array().cloned().unwrap_or_default();
    let constraints: Vec<Constraint> = serde_json::from_value(raw_constraints.clone()).map_err(|e| e.to_string())?;
    if constraints.is_empty() {
        return Ok(());
    }
    if constraints.iter().any(|c| matches!(c, Constraint::Unknown)) {
        return Err("cannot solve a sketch with an unrecognized constraint".into());
    }
    let raw = feature.get_mut("entities").and_then(Value::as_array_mut).ok_or("missing sketch entities")?;
    let docs: Vec<SketchEntity> =
        raw.iter().map(|e| serde_json::from_value(e.clone())).collect::<Result<_, _>>().map_err(|e| e.to_string())?;
    let initial = resolve_entities(&docs, &|name| params.get(name)?.as_f64());
    let mut prepared = initial.clone();
    size_turned(&mut prepared, raw, &constraints);
    let run = |mask: &[usize]| solve_keeping_axes(&prepared, &soft::without(&constraints, mask), None);
    let pass = run(&[]).map_err(|e| e.to_string())?;
    let (pass, released) = soft::let_go(pass, &relations, &run);
    if !pass.ok || !pass.conflicts.is_empty() {
        return Err(format!("cannot satisfy the sketch constraints {:?}", pass.conflicts));
    }
    if raw.len() != docs.len() || docs.len() != initial.len() || initial.len() != pass.entities.len() {
        return Err("the sketch solver returned a different number of entities".into());
    }
    for (((raw, doc), before), after) in raw.iter_mut().zip(&docs).zip(&initial).zip(&pass.entities) {
        if raw.get("id").and_then(Value::as_str) != doc.id()
            || doc.id().is_some_and(|id| id != before.id())
            || before.id() != after.id()
        {
            return Err("the sketch solver returned entities in an unexpected order".into());
        }
        let same_shape = match (before, after) {
            (Entity::Spline { points: a, .. }, Entity::Spline { points: b, .. }) => a.len() == b.len(),
            (Entity::Bspline { poles: a, .. }, Entity::Bspline { poles: b, .. }) => a.len() == b.len(),
            _ => std::mem::discriminant(before) == std::mem::discriminant(after),
        };
        if !same_shape {
            return Err(format!("the sketch solver changed the type or control-point count of {}", before.id()));
        }
        if before == after {
            continue;
        }
        let numbers = |e| serde_json::to_value(write_back(doc, e)).map_err(|e| e.to_string());
        patch_coordinates(raw, &numbers(before)?, &numbers(after)?)?;
    }
    if let Some(list) = feature.get_mut("constraints").and_then(Value::as_array_mut) {
        let mut at = 0..;
        list.retain(|_| !at.next().is_some_and(|i| released.contains(&i)));
    }
    Ok(())
}

/// Copy only changed solver coordinates, preserving names and extra data even inside spline points.
fn patch_coordinates(raw: &mut Value, before: &Value, after: &Value) -> Result<(), String> {
    if before == after {
        return Ok(());
    }
    match after {
        Value::Object(o) => {
            let raw = raw.as_object_mut().ok_or("expected an entity or a control point")?;
            for (key, next) in o {
                if before.get(key) != Some(next) {
                    patch_coordinates(raw.entry(key).or_insert(Value::Null), &before[key], next)?;
                }
            }
        }
        Value::Array(a) => {
            let raw = raw.as_array_mut().ok_or("expected a list of control points")?;
            let old = before.as_array().ok_or("missing original control points")?;
            if raw.len() != a.len() || old.len() != a.len() {
                return Err("the sketch solver returned a different number of control points".into());
            }
            for ((point, previous), next) in raw.iter_mut().zip(old).zip(a) {
                patch_coordinates(point, previous, next)?;
            }
        }
        Value::Number(_) if raw.is_string() => {
            let close = before.as_f64().zip(after.as_f64()).is_some_and(|(a, b)| (a - b).abs() <= 1e-8);
            if !close {
                return Err(format!("the solve would move the parameter-bound coordinate {raw}"));
            }
        }
        Value::Number(_) => *raw = after.clone(),
        _ => return Err("the sketch solver returned an invalid coordinate".into()),
    }
    Ok(())
}
