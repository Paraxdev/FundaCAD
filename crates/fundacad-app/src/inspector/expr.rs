//! Arithmetic, functions and parameter names in a typed value, read by the same evaluator as a parameter's formula.

#[cfg(test)]
#[path = "expr_tests.rs"]
mod tests;

use std::cell::RefCell;
use std::rc::Rc;

use fundacad_core::params::{eval_node, parse_expr, refs_of, BinOp, Expr};
use serde_json::{Map, Value};

use super::bare_lengths::{self, Reader};
use super::Kind;
use crate::i18n;

/// The parameters a typed value may name.
#[derive(Default)]
pub struct Known {
    parameters: Option<Value>,
    defs: Option<Value>,
}

thread_local! {
    static KNOWN: RefCell<Rc<Known>> = RefCell::default();
}

impl Known {
    pub fn of(doc: Option<&Map<String, Value>>) -> Self {
        let part = |key: &str| doc.and_then(|d| d.get(key)).cloned();
        Known { parameters: part("parameters"), defs: part("paramDefs") }
    }

    /// Every parameter with its value, in the document's order.
    pub fn values(&self) -> Vec<(&str, f64)> {
        let all = self.parameters.as_ref().and_then(Value::as_object);
        all.into_iter().flatten().filter_map(|(k, v)| Some((k.as_str(), v.as_f64()?))).collect()
    }

    /// The unit a parameter was given, None when it says nothing of one.
    pub fn unit(&self, name: &str) -> Option<&str> {
        self.defs.as_ref()?.get(name)?.get("unit")?.as_str()
    }

    fn dimension(&self, name: &str, kind: Kind) -> bare_lengths::Dim {
        match self.unit(name) {
            _ if self.parameters.as_ref().and_then(|p| p.get(name)).and_then(Value::as_f64).is_none() => {
                bare_lengths::PLAIN
            }
            None if kind != Kind::Length => bare_lengths::PLAIN,
            None | Some("mm") => bare_lengths::LENGTH,
            Some("deg") => bare_lengths::ANGLE,
            Some(_) => bare_lengths::PLAIN,
        }
    }
}

/// Makes `doc`'s parameters the ones typed values may name.
pub fn know(doc: Option<&Map<String, Value>>) {
    let part = |key: &str| doc.and_then(|d| d.get(key));
    KNOWN.with_borrow_mut(|k| {
        if k.parameters.as_ref() != part("parameters") || k.defs.as_ref() != part("paramDefs") {
            *k = Rc::new(Known::of(doc));
        }
    });
}

pub fn known() -> Rc<Known> {
    KNOWN.with_borrow(Rc::clone)
}

/// Only the bare lengths in a formula need conversion. A multiplier such as the 2 in width * 2 stays unitless.
pub(super) fn in_mm(text: &str, bare: f64, known: &Known) -> Result<String, String> {
    let source = parse_expr(text).map_err(|e| i18n::sentences::parameter_problem(e.message))?;
    let named = known.values();
    let dim = |name: &str| known.dimension(name, Kind::Length);
    let value = |e: &Expr| eval_node(e, &named[..]).ok();
    let converted = Reader { bare, dim: &dim, value: &value }
        .in_mm(source.clone())
        .ok_or_else(|| i18n::t("viewport.edgeLen.notLength"))?;
    Ok(if converted == source { text.to_owned() } else { spell(&converted) })
}

fn spell(expr: &Expr) -> String {
    match expr {
        Expr::Num { v, unit: None } => v.to_string(),
        Expr::Num { v, unit: Some("deg" | "rad") } => format!("{v} deg"),
        Expr::Num { v, unit: Some(_) } => format!("{v} mm"),
        Expr::Ref(name) => name.clone(),
        Expr::Call { name, args } => format!("{name}({})", args.iter().map(spell).collect::<Vec<_>>().join("; ")),
        Expr::Neg(e) => format!("(-({}))", spell(e)),
        Expr::Not(e) => format!("!({})", spell(e)),
        Expr::Bin { op, l, r } => {
            let op = match op {
                BinOp::Add => "+",
                BinOp::Sub => "-",
                BinOp::Mul => "*",
                BinOp::Div => "/",
                BinOp::Pow => "^",
                BinOp::Lt => "<",
                BinOp::Le => "<=",
                BinOp::Gt => ">",
                BinOp::Ge => ">=",
                BinOp::Eq => "==",
                BinOp::Ne => "!=",
                BinOp::And => "&&",
                BinOp::Or => "||",
            };
            format!("({} {op} {})", spell(l), spell(r))
        }
    }
}

/// `plain` in mm, degrees or as a count, a bare length one of `bare` mm. None when it is no expression, else the value
/// or why it does not come to one of `kind`.
pub(super) fn value(kind: Kind, plain: &str, bare: f64, known: &Known) -> Option<Result<f64, String>> {
    let named = known.values();
    let mut parsed = parse_expr(plain).ok()?;
    let has = |name: &str| named.iter().any(|(n, _)| *n == name);
    let dim = |name: &str| known.dimension(name, kind);
    let of = |e: &Expr| eval_node(e, &named[..]).ok();
    if kind == Kind::Length {
        // A parameter without a definition may be a count or an angle, in mm nothing depends on which.
        let loose = bare == 1. && refs_of(&parsed).iter().any(|n| has(n) && known.unit(n).is_none());
        if !loose {
            match (Reader { bare, dim: &dim, value: &of }).in_mm(parsed) {
                Some(whole) => parsed = whole,
                None => return Some(Err(i18n::t("viewport.edgeLen.notLength"))),
            }
        }
    } else {
        let reader = Reader { bare: 1., dim: &dim, value: &of };
        if !reader.comes_to(parsed.clone(), kind == Kind::Angle) {
            let why = if kind == Kind::Angle { "field.problem.notMeasurement" } else { "field.problem.unitless" };
            return Some(Err(i18n::t(why)));
        }
    }
    let v = of(&parsed)?;
    Some(if v.is_finite() { Ok(v) } else { Err(i18n::t("field.problem.notFinite")) })
}
