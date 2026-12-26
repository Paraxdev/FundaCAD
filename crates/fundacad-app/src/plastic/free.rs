use fundacad_client::Doc;
use serde_json::{Map, Value};

use super::{plain, Driver};

#[cfg(test)]
#[path = "free_tests.rs"]
mod tests;

fn defs(doc: &Doc) -> Option<&Map<String, Value>> {
    doc.get("paramDefs").and_then(Value::as_object)
}

fn expr_of<'a>(defs: &'a Map<String, Value>, name: &str) -> Option<&'a str> {
    defs.get(name)?.get("expr")?.as_str()
}

/// The plain parameters under `expr`, through any parameter that is an expression itself.
pub fn leaves(defs: &Map<String, Value>, expr: &str) -> Vec<String> {
    fn walk(defs: &Map<String, Value>, expr: &str, seen: &mut Vec<String>, out: &mut Vec<String>) {
        let Ok(node) = fundacad_core::params::parse_expr(expr) else { return };
        for name in fundacad_core::params::refs_of(&node) {
            if seen.contains(&name) {
                continue;
            }
            seen.push(name.clone());
            match expr_of(defs, &name) {
                Some(e) if plain(e) => out.push(name),
                Some(e) => walk(defs, e, seen, out),
                None => {}
            }
        }
    }
    let (mut seen, mut out) = (Vec::new(), Vec::new());
    walk(defs, expr, &mut seen, &mut out);
    out
}

fn reads(defs: &Map<String, Value>, target: &str, name: &str, x: f64) -> Result<f64, String> {
    let mut d = Doc::new();
    d.insert("paramDefs".into(), Value::Object(defs.clone()));
    fundacad_client::set_param(&mut d, name, x)?;
    d["paramDefs"][target]["value"].as_f64().ok_or_else(|| format!("no parameter {target}"))
}

pub fn slope(doc: &Doc, target: &str, name: &str) -> Option<f64> {
    let defs = defs(doc)?;
    let now = expr_of(defs, name)?.trim().parse::<f64>().ok()?;
    let step = now.abs().max(1.0) * 1e-3;
    let k = (reads(defs, target, name, now + step).ok()? - reads(defs, target, name, now).ok()?) / step;
    (k.abs() > 1e-12).then_some(k)
}

pub fn driver(doc: &Doc, target: &str, expr: &str) -> Result<Driver, String> {
    let defs = defs(doc).ok_or_else(|| format!("{target} is {expr}, change it in Parameters"))?;
    let found = leaves(defs, expr);
    let moves = |name: &String| {
        let now = expr_of(defs, name).and_then(|e| e.trim().parse::<f64>().ok()).unwrap_or(0.0);
        let step = now.abs().max(1.0) * 0.01;
        match (reads(defs, target, name, now), reads(defs, target, name, now + step)) {
            (Ok(a), Ok(b)) => (b - a).abs() > 1e-12,
            _ => false,
        }
    };
    let found: Vec<String> = found.into_iter().filter(moves).collect();
    match found.len() {
        0 => Err(format!("{target} is {expr}, which no parameter a drag can change moves")),
        1 => Ok(Driver::Free { name: found[0].clone(), target: target.into(), choices: Vec::new() }),
        _ => Ok(Driver::Free { name: found[0].clone(), target: target.into(), choices: found }),
    }
}

/// Secant steps from where `name` is now, to a millionth.
pub fn solve(doc: &Doc, target: &str, name: &str, want: f64) -> Result<f64, String> {
    let defs = defs(doc).ok_or_else(|| format!("no parameter {target}"))?;
    let now =
        expr_of(defs, name).and_then(|e| e.trim().parse::<f64>().ok()).ok_or_else(|| format!("no parameter {name}"))?;
    let miss = |x: f64| reads(defs, target, name, x).map(|v| v - want);
    let tol = 1e-9 * want.abs().max(1.0);
    let (mut x0, mut x1) = (now, now + now.abs().max(1.0) * 0.01);
    let (mut f0, mut f1) = (miss(x0)?, miss(x1)?);
    for _ in 0..50 {
        if f1.abs() <= tol {
            let x = (x1 * 1e6).round() / 1e6 + 0.0;
            return Ok(x);
        }
        if (f1 - f0).abs() < 1e-15 {
            break;
        }
        let x2 = x1 - f1 * (x1 - x0) / (f1 - f0);
        (x0, f0) = (x1, f1);
        x1 = x2;
        f1 = miss(x1)?;
    }
    Err(format!("{target} cannot reach {want} by changing {name}"))
}
