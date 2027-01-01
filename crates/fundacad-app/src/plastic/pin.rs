//! Intent after the fact: a measured size pinned as a named parameter, which from then on drives the field the size
//! came from. The field is bound to the new parameter through its model parameter, `name`, `-name`, `name / 2` or
//! `-name / 2`, and a primitive's placing move follows as an expression, so the face measured from stays put.

use fundacad_client::Doc;
use fundacad_core::params::edit;
use glam::Vec3;
use serde_json::{json, Map, Value};

use crate::i18n::{sentences::parameter_problem, t, tr};

use super::{bound, grip, number, plain, Driver, Faces, Shift, ALIGNED};

#[cfg(test)]
#[path = "pin_tests.rs"]
mod tests;

/// A face picked for a measurement.
#[derive(Clone, Copy, Debug)]
pub struct Face<'a> {
    pub body: Faces<'a>,
    pub owner: Option<&'a str>,
    /// Outward.
    pub normal: Vec3,
    pub at: Vec3,
}

/// What a pin binds: the field behind a size, read as the size times `scale`.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub driver: Driver,
    pub scale: f64,
    /// The move that keeps the face measured from in place.
    pub shift: Option<Shift>,
    /// The new parameter's name before its number.
    pub hint: String,
}

impl Target {
    /// What a face drag's grip edits, as it reads in `doc`.
    pub fn of(doc: &Doc, g: &super::Grip) -> Self {
        let driver = match &g.driver {
            Driver::Field { feature, field } => {
                number(doc, feature, field, Some(&Value::from(0))).map_or_else(|_| g.driver.clone(), |(d, _)| d)
            }
            d => d.clone(),
        };
        let scale = match field_value(doc, &driver) {
            Ok(v) if v < 0.0 && g.shift.is_none() => -1.0,
            _ => 1.0,
        };
        Self { hint: hint(doc, &driver), driver, scale, shift: g.shift.clone() }
    }

    /// The parameter already driving the size, which pinning again would only duplicate.
    pub fn driven_by(&self, doc: &Doc) -> Option<String> {
        match &self.driver {
            Driver::Field { feature, field } => {
                let expr = bound(doc, feature, field).and_then(|(_, d)| d.get("expr")?.as_str());
                expr.filter(|e| !plain(e)).map(|e| {
                    let refs = fundacad_core::params::parse_expr(e).map(|n| fundacad_core::params::refs_of(&n));
                    refs.ok().filter(|r| !r.is_empty()).map_or_else(|| e.to_string(), |r| r.join(", "))
                })
            }
            Driver::Pinned { name, .. } | Driver::Free { name, .. } => Some(name.clone()),
            Driver::Param(name) => (!is_model(doc, name)).then(|| name.clone()),
        }
    }
}

fn is_model(doc: &Doc, name: &str) -> bool {
    doc.get("paramDefs").and_then(|d| d.get(name)).is_some_and(|d| d.get("target").is_some())
}

/// The pinned parameter and scale a model parameter's expression reads, as [`expr`] writes it.
pub fn read(expr: &str) -> Option<(&str, f64)> {
    let e = expr.trim();
    let (e, sign) = match e.strip_prefix('-') {
        Some(rest) => (rest.trim_start(), -1.0),
        None => (e, 1.0),
    };
    let (name, scale) = match e.split_once('/') {
        Some((n, two)) if two.trim() == "2" => (n.trim(), 0.5),
        Some(_) => return None,
        None => (e, 1.0),
    };
    fundacad_core::params::is_ident_name(name).then_some((name, sign * scale))
}

fn expr(name: &str, scale: f64) -> String {
    let sign = if scale < 0.0 { "-" } else { "" };
    match scale.abs() == 0.5 {
        true => format!("{sign}{name} / 2"),
        false => format!("{sign}{name}"),
    }
}

/// A number as an expression writes it: tenths of a micron, no float noise.
fn spell(v: f64) -> String {
    let v = (v * 1e4).round() / 1e4 + 0.0;
    format!("{v}")
}

fn tolerance(size: f64) -> f64 {
    0.01 + size.abs() * 1e-3
}

/// The size the distance `d` between two opposite faces of one body is, when moving one of them is the only way to
/// change it: an extrude's cap against its sketch end, either cap of a symmetric extrude, opposite faces of a box or
/// the ends of a cylinder. None for faces no one field sets apart.
pub fn distance(doc: &Doc, a: &Face, b: &Face, d: f64) -> Option<Target> {
    if a.body.id != b.body.id || a.normal.dot(b.normal) > -ALIGNED {
        return None;
    }
    [(a, b), (b, a)].into_iter().find_map(|(fixed, moving)| {
        let g =
            grip(doc, moving.owner?, moving.body, moving.normal, moving.at).ok()?.from_middle(moving.normal, moving.at);
        if g.press_pull.is_some() {
            return None;
        }
        let scale = g.rate / if g.mirror.is_some() { 2.0 } else { 1.0 };
        if (g.start / scale - d).abs() > tolerance(d) {
            return None;
        }
        let same = |o: &str| grip(doc, o, fixed.body, fixed.normal, fixed.at).is_ok_and(|f| f.driver == g.driver);
        if !fixed.owner.is_some_and(|o| o == g.feature || same(o)) {
            return None;
        }
        let hint = hint(doc, &g.driver);
        Some(Target { driver: g.driver, scale, shift: g.shift, hint })
    })
}

/// The size a round face's diameter `d` is: a cylinder's radius or a hole's diameter.
pub fn diameter(doc: &Doc, owner: Option<&str>, d: f64) -> Option<Target> {
    let owner = owner?;
    let features = doc.get("features")?.as_array()?;
    let f = features.iter().find(|f| super::id(f) == Some(owner))?;
    let (field, scale) = match super::kind(f) {
        "cylinder" => ("radius", 0.5),
        "hole" => ("diameter", 1.0),
        _ => return None,
    };
    let (driver, start) = number(doc, owner, field, f.get(field)).ok()?;
    ((start / scale - d).abs() <= tolerance(d)).then(|| Target { driver, scale, shift: None, hint: "diameter".into() })
}

fn hint(doc: &Doc, driver: &Driver) -> String {
    let field = match driver {
        Driver::Field { field, .. } => Some(field.as_str()),
        Driver::Param(name) => doc
            .get("paramDefs")
            .and_then(|d| d.get(name))
            .and_then(|d| d.get("target"))
            .and_then(|t| t.get("field"))
            .and_then(Value::as_str),
        Driver::Pinned { .. } | Driver::Free { .. } => None,
    };
    field.unwrap_or("size").into()
}

/// The first free `hint1`, `hint2` and on.
fn free_name(defs: &Map<String, Value>, hint: &str) -> String {
    (1..).map(|n| format!("{hint}{n}")).find(|n| edit::validate_name(defs, n).is_ok()).unwrap_or_default()
}

/// Pins `t` as a new parameter holding the size it has now and binds the field to it. Gives back the name.
pub fn pin(doc: &mut Doc, t: &Target) -> Result<String, String> {
    if let Some(name) = t.driven_by(doc) {
        return Err(tr!("inspect.pin.driven", name = name));
    }
    let mut trial = doc.clone();
    let had = edit::recompute(&mut doc.clone()).issues;
    let now = field_value(&trial, &t.driver)?;
    let name = free_name(&edit::table(&trial), &t.hint);
    edit::add_param(&mut trial, &name, &spell(now / t.scale), "mm")?;
    bind(&mut trial, &t.driver, &expr(&name, t.scale), now)?;
    if let Some(s) = &t.shift {
        if s.driver.param().is_some_and(|p| !is_model(&trial, p)) {
            return Err(tr!("inspect.pin.places", name = s.driver.param().unwrap_or("")));
        }
        let at = field_value(&trial, &s.driver)?;
        let base = at - s.per_value * now;
        let k = s.per_value * t.scale;
        let sign = if k < 0.0 { "-" } else { "+" };
        bind(&mut trial, &s.driver, &format!("{} {sign} {} * {name}", spell(base), spell(k.abs())), at)?;
    }
    let r = edit::recompute(&mut trial);
    if let Some((which, why)) = r.issues.into_iter().find(|(k, why)| had.get(k) != Some(why)) {
        return Err(format!("{which}: {}", parameter_problem(why)));
    }
    *doc = trial;
    Ok(name)
}

fn field_value(doc: &Doc, driver: &Driver) -> Result<f64, String> {
    match driver {
        Driver::Field { feature, field } => {
            let f = doc
                .get("features")
                .and_then(Value::as_array)
                .and_then(|fs| fs.iter().find(|f| super::id(f) == Some(feature)).and_then(|f| f.get(field.as_str())));
            Ok(number(doc, feature, field, f.or(Some(&Value::from(0))))?.1)
        }
        Driver::Param(name) | Driver::Pinned { name, .. } | Driver::Free { target: name, .. } => {
            let v = doc.get("paramDefs").and_then(|d| d.get(name)).and_then(|d| d.get("value"));
            v.and_then(Value::as_f64).ok_or_else(|| format!("no parameter {name}"))
        }
    }
}

/// Makes the field `driver` writes read `expr`: its model parameter takes the expression, or a new one is made.
fn bind(doc: &mut Doc, driver: &Driver, e: &str, now: f64) -> Result<(), String> {
    let (feature, field) = match driver {
        Driver::Field { feature, field } => (feature.clone(), field.clone()),
        Driver::Param(model) if is_model(doc, model) => {
            return edit::set_param_expr(doc, model, e).map(drop).map_err(parameter_problem);
        }
        _ => return Err(t("inspect.pin.already")),
    };
    if let Some((model, def)) = bound(doc, &feature, &field) {
        let model = model.clone();
        if !def.get("expr").and_then(Value::as_str).is_some_and(plain) {
            return Err(tr!("inspect.pin.follows", feature = feature, field = field));
        }
        return edit::set_param_expr(doc, &model, e).map(drop).map_err(parameter_problem);
    }
    let mut defs = edit::table(doc);
    let model = edit::next_d_name(&defs);
    let def = json!({
        "expr": e,
        "value": now,
        "unit": "mm",
        "target": {"kind": "feature", "feature": feature, "field": field},
    });
    defs.insert(model, def);
    doc.insert("paramDefs".into(), Value::Object(defs));
    Ok(())
}
