//! Soft relations, the ones a snap implied while drawing: kept while they hold, let go when an edit would break them.

use std::collections::HashSet;

use serde_json::Value;

use crate::compile::{constraint_index_of, SolvePass};
use crate::model::Constraint;
use crate::solver::SolveError;

pub type Run<'a> = &'a dyn Fn(&[usize]) -> Result<SolvePass, SolveError>;

pub fn is_soft(c: &Value) -> bool {
    c.get("soft").and_then(Value::as_bool) == Some(true)
}

/// `cs` with the ones in `mask` left out of the solve, every index kept.
pub fn without(cs: &[Constraint], mask: &[usize]) -> Vec<Constraint> {
    cs.iter().enumerate().map(|(i, c)| if mask.contains(&i) { Constraint::Unknown } else { c.clone() }).collect()
}

pub fn holds(p: &SolvePass) -> bool {
    p.ok && p.conflicts.is_empty()
}

/// The first mask whose solve holds, with that solve.
pub fn first_holding(
    masks: Vec<Vec<usize>>,
    run: Run<'_>,
    accept: &dyn Fn(&SolvePass) -> bool,
) -> Option<(SolvePass, Vec<usize>)> {
    let mut tried: Vec<Vec<usize>> = Vec::new();
    for m in masks.into_iter().filter(|m| !m.is_empty()) {
        if tried.contains(&m) {
            continue;
        }
        if let Ok(p) = run(&m) {
            if holds(&p) && accept(&p) {
                return Some((p, m));
            }
        }
        tried.push(m);
    }
    None
}

/// The shapes a constraint names, a rectangle edge as its rectangle.
fn shapes_of(c: &Value) -> impl Iterator<Item = &str> {
    let named = c.as_object().into_iter().flatten().filter(|(k, _)| !matches!(k.as_str(), "type" | "id" | "value"));
    named.filter_map(|(_, v)| v.as_str()).map(|s| s.split('~').next().unwrap_or(s))
}

/// Lets go of the soft relations a failing solve blames, else of those on the same shapes, else of all. The pass that
/// holds and what it let go of, or `pass` itself when none does.
pub fn let_go(pass: SolvePass, cs: &[Value], run: Run<'_>) -> (SolvePass, Vec<usize>) {
    let soft: Vec<usize> = cs.iter().enumerate().filter(|(_, c)| is_soft(c)).map(|(i, _)| i).collect();
    if soft.is_empty() || holds(&pass) {
        return (pass, Vec::new());
    }
    let blamed: HashSet<usize> =
        pass.conflicts.iter().chain(&pass.over_defined).filter_map(|k| constraint_index_of(k)).collect();
    let shapes: HashSet<&str> = blamed.iter().filter_map(|&i| cs.get(i)).flat_map(shapes_of).collect();
    let first = soft.iter().copied().filter(|i| blamed.contains(i)).collect();
    let near = soft.iter().copied().filter(|&i| shapes_of(&cs[i]).any(|s| shapes.contains(s))).collect();
    first_holding(vec![first, near, soft], run, &|_| true).unwrap_or((pass, Vec::new()))
}
