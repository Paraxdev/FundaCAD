//! Which timeline steps use which others, read off the document as JSON so a step type this build does not know is
//! covered too.

#[cfg(test)]
#[path = "step_uses_tests.rs"]
mod tests;

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value};

type Doc = Map<String, Value>;

/// Fields that hold a word, a label or the id of something inside the step, which can read like another step's id.
/// `hiddenBodies` names what the step leaves alone.
const WORDS: [&str; 18] = [
    "id",
    "name",
    "type",
    "kind",
    "by",
    "operation",
    "op",
    "mode",
    "text",
    "font",
    "note",
    "color",
    "side",
    "curves",
    "entity",
    "group",
    "drive",
    "hiddenBodies",
];

/// The fields of a sketch that point out of it. Every other string there is one of its own curves.
const SKETCH: [&str; 3] = ["plane", "planeId", "face"];

fn steps(doc: &Doc) -> impl Iterator<Item = &Doc> {
    doc.get("features").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object)
}

fn id(f: &Doc) -> &str {
    f.get("id").and_then(Value::as_str).unwrap_or("")
}

/// The step a `bodyIds` key belongs to: `f1:0` of a body it made, `f1/3` of a part of its imported assembly.
pub fn maker(key: &str) -> Option<&str> {
    key.rsplit_once([':', '/']).map(|(f, _)| f)
}

/// Body id to the step that made it: the first in document order of the steps `bodyIds` names for it.
pub fn body_makers(doc: &Doc) -> HashMap<&str, &str> {
    let order: HashMap<&str, usize> = steps(doc).enumerate().map(|(i, f)| (id(f), i)).collect();
    let mut makers: HashMap<&str, (usize, &str)> = HashMap::new();
    for (key, body) in doc.get("bodyIds").and_then(Value::as_object).into_iter().flatten() {
        let (Some(body), Some(f)) = (body.as_str(), maker(key)) else { continue };
        let Some(&at) = order.get(f) else { continue };
        let slot = makers.entry(body).or_insert((at, f));
        if at < slot.0 {
            *slot = (at, f);
        }
    }
    makers.into_iter().map(|(b, (_, f))| (b, f)).collect()
}

/// The steps each step uses, by index, each list in document order: those it names, and the maker of each body it
/// names. A string that names a parameter is a value.
pub fn uses(doc: &Doc) -> Vec<Vec<String>> {
    let order: Vec<&str> = steps(doc).map(id).collect();
    let known: HashSet<&str> = order.iter().copied().filter(|id| !id.is_empty()).collect();
    let makers = body_makers(doc);
    let params: HashSet<&str> = ["parameters", "paramDefs"]
        .iter()
        .filter_map(|k| doc.get(*k).and_then(Value::as_object))
        .flat_map(|m| m.keys().map(String::as_str))
        .collect();
    steps(doc)
        .map(|f| {
            let mut used: HashSet<&str> = HashSet::new();
            names(f, &mut |s| {
                if params.contains(s) {
                    return;
                }
                used.extend(known.get(s).or_else(|| makers.get(s)));
            });
            used.remove(id(f));
            order.iter().filter(|id| used.contains(**id)).map(|id| (*id).to_owned()).collect()
        })
        .collect()
}

fn names<'a>(f: &'a Doc, found: &mut impl FnMut(&'a str)) {
    if f.get("type").and_then(Value::as_str) != Some("sketch") {
        return f.iter().filter(|(k, _)| !WORDS.contains(&k.as_str())).for_each(|(_, v)| walk(v, found));
    }
    SKETCH.iter().filter_map(|k| f.get(*k)).for_each(|v| walk(v, found));
    let drawn = f.get("entities").and_then(Value::as_array).into_iter().flatten();
    drawn.filter_map(|e| e.get("source")).for_each(|v| walk(v, found));
}

fn walk<'a>(v: &'a Value, found: &mut impl FnMut(&'a str)) {
    match v {
        Value::String(s) => found(s),
        Value::Array(a) => a.iter().for_each(|v| walk(v, found)),
        Value::Object(m) => {
            m.iter().filter(|(k, _)| !WORDS.contains(&k.as_str())).for_each(|(_, v)| walk(v, found));
        }
        _ => {}
    }
}

/// The steps left after deleting `gone` that use one of them, in document order.
pub fn dependents(doc: &Doc, gone: &[String]) -> Vec<String> {
    let used = uses(doc);
    let left = steps(doc).map(id).zip(&used).filter(|(id, _)| !gone.iter().any(|g| g == id));
    left.filter(|(_, u)| u.iter().any(|g| gone.contains(g))).map(|(id, _)| id.to_owned()).collect()
}

/// `dependents` and what builds on those in turn: every step that loses something it needs.
pub fn affected(doc: &Doc, gone: &[String]) -> Vec<String> {
    let used = uses(doc);
    let mut lost: HashSet<&str> = gone.iter().map(String::as_str).collect();
    let mut before = 0;
    while lost.len() > before {
        before = lost.len();
        for (id, u) in steps(doc).map(id).zip(&used) {
            if u.iter().any(|g| lost.contains(g.as_str())) {
                lost.insert(id);
            }
        }
    }
    steps(doc).map(id).filter(|id| lost.contains(id) && !gone.iter().any(|g| g == id)).map(str::to_owned).collect()
}
