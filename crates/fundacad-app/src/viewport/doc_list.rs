//! A list of objects with an `id` in the document, such as the saved cameras: an entry is written over the stored one,
//! so the keys and the entries a newer version wrote stay.

use fundacad_client::Doc;
use serde_json::{Map, Value};

pub(super) fn id_of(v: &Value) -> Option<&str> {
    v.get("id").and_then(Value::as_str)
}

pub(super) fn entries<'a>(doc: Option<&'a Doc>, key: &str) -> impl Iterator<Item = &'a Value> {
    doc.and_then(|d| d.get(key)).and_then(Value::as_array).into_iter().flatten()
}

/// The lowest number whose id, `prefix` and the number, no entry has yet.
pub(super) fn fresh_number(doc: Option<&Doc>, key: &str, prefix: &str) -> usize {
    let have: Vec<&str> = entries(doc, key).filter_map(id_of).collect();
    (1..).find(|n| !have.contains(&format!("{prefix}{n}").as_str())).expect("unbounded")
}

/// Writes `fresh` over the entry with its id, or adds it at the end. The keys in `optional` go unless `fresh` has them.
pub(super) fn put(doc: &mut Doc, key: &str, fresh: Map<String, Value>, optional: &[&str]) {
    if !doc.get(key).is_some_and(Value::is_array) {
        doc.insert(key.into(), Value::Array(vec![]));
    }
    let list = doc.get_mut(key).and_then(Value::as_array_mut).expect("just written");
    match list.iter_mut().find(|v| id_of(v).is_some() && v.get("id") == fresh.get("id")) {
        Some(Value::Object(old)) => {
            for k in optional {
                old.shift_remove(*k);
            }
            old.extend(fresh);
        }
        _ => list.push(Value::Object(fresh)),
    }
}

pub(super) fn rename(doc: &mut Doc, key: &str, id: &str, name: &str) {
    let list = doc.get_mut(key).and_then(Value::as_array_mut);
    if let Some(v) = list.into_iter().flatten().find(|v| id_of(v) == Some(id)) {
        v["name"] = name.into();
    }
}

/// Takes the entry out, and the list with its last one.
pub(super) fn remove(doc: &mut Doc, key: &str, id: &str) {
    let Some(list) = doc.get_mut(key).and_then(Value::as_array_mut) else { return };
    list.retain(|v| id_of(v) != Some(id));
    if list.is_empty() {
        doc.shift_remove(key);
    }
}
