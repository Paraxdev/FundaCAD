//! Materials made of others: a librarymaterial node brings another one of the document in by its id.

use std::collections::HashSet;

use serde_json::Value;

use crate::materials;
use crate::materials_doc::Material;

fn library_nodes(m: &Material) -> impl Iterator<Item = &Value> {
    let nodes = m.get("surfaceGraph").and_then(|g| g.get("nodes")).and_then(Value::as_array);
    nodes.into_iter().flatten().filter(|n| n["type"] == "librarymaterial")
}

fn named(m: &Material) -> impl Iterator<Item = &str> {
    library_nodes(m).filter_map(|n| n["params"]["material"].as_str())
}

/// Why the material cannot be brought in as it says, `lib` holding it already.
pub fn fault(m: &Material, lib: &[Material]) -> Option<String> {
    let own = m.get("id").and_then(Value::as_str).unwrap_or_default();
    let starter = materials::starter();
    for n in library_nodes(m) {
        let node = n["id"].as_str().unwrap_or_default();
        let Some(id) = n["params"]["material"].as_str().filter(|id| !id.is_empty()) else {
            return Some(format!("{node} needs material, the id of the material it brings in"));
        };
        let held = lib.iter().any(|m| m["id"] == id) || starter.iter().any(|m| m["id"] == id);
        if !held && !n["params"]["last"].is_object() {
            return Some(format!("{node} brings in {id}, which is not in this document, material_list shows the ids"));
        }
        if reaches(lib, id, own) {
            return Some(format!("{node} brings in {id}, which is made with {own} itself"));
        }
    }
    None
}

fn reaches(lib: &[Material], from: &str, target: &str) -> bool {
    let mut seen = HashSet::new();
    let mut next = vec![from];
    while let Some(id) = next.pop() {
        if id == target {
            return true;
        }
        if seen.insert(id) {
            next.extend(lib.iter().filter(|m| m["id"] == id).flat_map(named));
        }
    }
    false
}

/// Keeps the looks of the materials about to leave the library in the nodes that bring them in, as the app does.
pub fn keep_last(lib: &mut [Material], gone: &HashSet<&str>) {
    for _ in 0..gone.len().min(8) {
        let going: Vec<Material> =
            lib.iter().filter(|m| m["id"].as_str().is_some_and(|id| gone.contains(id))).cloned().collect();
        for m in lib.iter_mut() {
            if let Some(graph) = m.get_mut("surfaceGraph") {
                keep(graph, &going);
            }
        }
    }
}

fn keep(graph: &mut Value, going: &[Material]) {
    let nodes = graph.get_mut("nodes").and_then(Value::as_array_mut);
    for n in nodes.into_iter().flatten().filter(|n| n["type"] == "librarymaterial") {
        let Some(params) = n.get_mut("params").and_then(Value::as_object_mut) else { continue };
        let gone = going.iter().find(|g| params.get("material") == g.get("id"));
        if let Some(gone) = gone {
            params.insert("last".into(), Value::Object(gone.clone()));
        } else if let Some(inner) = params.get_mut("last").and_then(|m| m.get_mut("surfaceGraph")) {
            keep(inner, going);
        }
    }
}
