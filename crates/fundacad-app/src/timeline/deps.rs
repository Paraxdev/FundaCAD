use std::collections::HashSet;

pub use fundacad_core::step_uses::{affected, body_makers, dependents, uses};
use serde_json::{Map, Value};

use super::ids;
use super::labels::name_of;
use crate::i18n::tr;

/// The features that use each feature, by index, each list in document order.
pub fn users(doc: &Map<String, Value>) -> Vec<Vec<String>> {
    let order = ids(doc);
    let uses = uses(doc);
    order
        .iter()
        .map(|id| order.iter().zip(&uses).filter(|(_, u)| u.contains(id)).map(|(g, _)| g.clone()).collect())
        .collect()
}

/// The picked features, what they use and what uses them, in document order.
pub fn related(doc: &Map<String, Value>, seeds: &[String]) -> Vec<String> {
    let order = ids(doc);
    let (uses, users) = (uses(doc), users(doc));
    let mut out: HashSet<&str> = HashSet::new();
    for (i, id) in order.iter().enumerate().filter(|(_, id)| seeds.contains(id)) {
        out.insert(id);
        out.extend(uses[i].iter().map(String::as_str));
        out.extend(users[i].iter().map(String::as_str));
    }
    order.iter().filter(|id| out.contains(id.as_str())).cloned().collect()
}

/// Whether `id` may move to index `to`. A feature stays after what it uses and before what uses it; an order the
/// document already breaks does not hold a move back.
pub fn can_move(doc: &Map<String, Value>, id: &str, to: usize) -> Result<(), String> {
    let order = ids(doc);
    let from = order.iter().position(|f| f == id).ok_or_else(|| format!("the document has no step {id}"))?;
    let mut next = order.clone();
    let moved = next.remove(from);
    next.insert(to.min(next.len()), moved);
    let at = |list: &[String], f: &str| list.iter().position(|g| g == f).unwrap_or(usize::MAX);
    let (uses, users) = (uses(doc), users(doc));
    for other in &uses[from] {
        if at(&order, other) < from && at(&next, other) > at(&next, id) {
            return Err(tr!("history.move.staysAfter", name = name_of(doc, id), other = name_of(doc, other)));
        }
    }
    for other in &users[from] {
        if at(&order, other) > from && at(&next, other) < at(&next, id) {
            return Err(tr!("history.move.staysBefore", name = name_of(doc, other), other = name_of(doc, id)));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "dependency_tests.rs"]
mod tests;
