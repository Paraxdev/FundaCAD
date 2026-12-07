//! The user's elements, folders over the bodies, as document edits. FundaCAD 1 keeps them under `elements` as
//! `{id, name, parent?}` and files bodies in `bodyElement` (body id to element id), so the same two keys are written
//! here and each is dropped when it empties. An element is no geometry: nothing here changes what a rebuild makes.

use std::collections::{HashMap, HashSet};

use serde_json::{json, Map, Value};

use super::{elements_of, str_of, ElementDef};

type Doc = Map<String, Value>;

/// `e1`, `e2`, ... the first one the document does not hold.
pub fn next_element_id(elements: &[ElementDef]) -> String {
    let ids: HashSet<&str> = elements.iter().map(|e| e.id.as_str()).collect();
    let mut n = ids.len() + 1;
    while ids.contains(format!("e{n}").as_str()) {
        n += 1;
    }
    format!("e{n}")
}

/// `base`, then `base 2`, ... unique among the siblings under `parent` only, as two subassemblies may both hold a
/// "Bracket".
pub fn fresh_element_name(elements: &[ElementDef], parent: Option<&str>, base: &str) -> String {
    let taken: HashSet<String> =
        elements.iter().filter(|e| e.parent.as_deref() == parent).map(|e| e.name.to_lowercase()).collect();
    if !taken.contains(&base.to_lowercase()) {
        return base.to_string();
    }
    (2..).map(|n| format!("{base} {n}")).find(|name| !taken.contains(&name.to_lowercase())).expect("unbounded")
}

/// `id` and every element up to its root, nearest first. A cycle in a hand edited file stops at the first repeat.
pub fn ancestry_of(elements: &[ElementDef], id: &str) -> Vec<String> {
    let by_id: HashMap<&str, &ElementDef> = elements.iter().map(|e| (e.id.as_str(), e)).collect();
    let mut out: Vec<String> = Vec::new();
    let mut at = by_id.get(id).map(|e| e.id.as_str());
    while let Some(c) = at.filter(|c| !out.iter().any(|o| o == c)) {
        out.push(c.to_string());
        at = by_id[c].parent.as_deref().filter(|p| by_id.contains_key(p));
    }
    out
}

/// `id` and every element under it.
pub fn subtree_of(elements: &[ElementDef], id: &str) -> HashSet<String> {
    let mut out = HashSet::from([id.to_string()]);
    let mut grew = true;
    while grew {
        grew = false;
        for e in elements {
            if e.parent.as_ref().is_some_and(|p| out.contains(p)) && out.insert(e.id.clone()) {
                grew = true;
            }
        }
    }
    out
}

/// "Rig / Arm", what a Move to row names an element by.
pub fn element_path(elements: &[ElementDef], id: &str) -> String {
    let names: HashMap<&str, &str> = elements.iter().map(|e| (e.id.as_str(), e.name.as_str())).collect();
    let chain = ancestry_of(elements, id);
    chain.iter().rev().map(|e| names.get(e.as_str()).copied().unwrap_or(e)).collect::<Vec<_>>().join(" / ")
}

fn list_mut(doc: &mut Doc) -> Result<&mut Vec<Value>, String> {
    doc.entry("elements").or_insert_with(|| json!([])).as_array_mut().ok_or_else(|| "elements is not a list".into())
}

fn tidy(doc: &mut Doc) {
    for key in ["elements", "bodyElement"] {
        let empty = match doc.get(key) {
            Some(Value::Array(a)) => a.is_empty(),
            Some(Value::Object(m)) => m.is_empty(),
            _ => false,
        };
        if empty {
            doc.remove(key);
        }
    }
}

fn known(doc: &Doc, id: &str) -> bool {
    elements_of(doc).iter().any(|e| e.id == id)
}

/// Makes element `id` named `name` under `parent` (top level when None or gone), then files `bodies` in it.
pub fn add_element(doc: &mut Doc, id: &str, name: &str, parent: Option<&str>, bodies: &[String]) -> Result<(), String> {
    if known(doc, id) {
        return Err(format!("the document already has an element {id}"));
    }
    let parent = parent.filter(|p| known(doc, p));
    let mut e = json!({"id": id, "name": name});
    if let Some(p) = parent {
        e["parent"] = json!(p);
    }
    list_mut(doc)?.push(e);
    set_bodies_element(doc, bodies, Some(id))
}

/// True when every one of `bodies` is already filed in `element`, None being the top level.
pub fn all_filed_in(doc: &Doc, bodies: &[String], element: Option<&str>) -> bool {
    let homes = super::body_elements(doc);
    bodies.iter().all(|b| homes.get(b).filter(|e| known(doc, e)).map(String::as_str) == element)
}

/// Files `bodies` in `element`, or takes them out to the top level when None or the element is gone.
pub fn set_bodies_element(doc: &mut Doc, bodies: &[String], element: Option<&str>) -> Result<(), String> {
    let element = element.filter(|e| known(doc, e));
    let map = doc.entry("bodyElement").or_insert_with(|| json!({}));
    let map = map.as_object_mut().ok_or("bodyElement is not a map")?;
    for b in bodies {
        match element {
            Some(e) => {
                map.insert(b.clone(), json!(e));
            }
            None => {
                map.remove(b);
            }
        }
    }
    tidy(doc);
    Ok(())
}

/// Could `id` go under `parent` without landing inside itself.
pub fn can_reparent(elements: &[ElementDef], id: &str, parent: Option<&str>) -> bool {
    elements.iter().any(|e| e.id == id)
        && parent.is_none_or(|p| elements.iter().any(|e| e.id == p) && !subtree_of(elements, id).contains(p))
}

/// Moves element `id` under `parent`, None for the top level. Refused when it would go inside itself.
pub fn set_element_parent(doc: &mut Doc, id: &str, parent: Option<&str>) -> Result<(), String> {
    if !can_reparent(&elements_of(doc), id, parent) {
        return Err("an element cannot go inside itself".into());
    }
    let list = list_mut(doc)?;
    let e = list.iter_mut().find(|e| str_of(e, "id") == Some(id)).and_then(Value::as_object_mut);
    let e = e.ok_or("the element is gone")?;
    match parent {
        Some(p) => e.insert("parent".into(), json!(p)),
        None => e.remove("parent"),
    };
    Ok(())
}

/// Deletes element `id`. Its bodies and child elements move up into its own parent, as FundaCAD 1: a folder
/// delete never takes bodies with it.
pub fn remove_element(doc: &mut Doc, id: &str) -> Result<(), String> {
    let elements = elements_of(doc);
    let gone = elements.iter().find(|e| e.id == id).ok_or("the element is gone")?;
    let up = gone.parent.clone().filter(|p| p != id && elements.iter().any(|e| &e.id == p));
    let list = list_mut(doc)?;
    list.retain(|e| str_of(e, "id") != Some(id));
    for e in list.iter_mut().filter_map(Value::as_object_mut) {
        if e.get("parent").and_then(Value::as_str) == Some(id) {
            match &up {
                Some(p) => e.insert("parent".into(), json!(p)),
                None => e.remove("parent"),
            };
        }
    }
    if let Some(map) = doc.get_mut("bodyElement").and_then(Value::as_object_mut) {
        let held: Vec<String> = map.iter().filter(|(_, v)| v.as_str() == Some(id)).map(|(k, _)| k.clone()).collect();
        for b in held {
            match &up {
                Some(p) => map.insert(b, json!(p)),
                None => map.remove(&b),
            };
        }
    }
    tidy(doc);
    Ok(())
}

/// What dragged rows carry across the tree.
#[derive(Clone, Debug, PartialEq)]
pub enum Dragged {
    Bodies(Vec<String>),
    Element(String),
}

/// Where a drag lands: an element head, the Bodies head (the top level) or another body.
#[derive(Clone, Debug, PartialEq)]
pub enum DropOn {
    Element(String),
    TopLevel,
    Body(String),
}

/// Would the drop do anything. A body drag never lands on itself alone, an element never inside itself or on a body.
pub fn can_drop(elements: &[ElementDef], dragged: &Dragged, on: &DropOn) -> bool {
    match (dragged, on) {
        (Dragged::Bodies(ids), DropOn::Body(target)) => ids.iter().any(|b| b != target),
        (Dragged::Bodies(ids), _) => !ids.is_empty(),
        (Dragged::Element(id), DropOn::Element(p)) => can_reparent(elements, id, Some(p)),
        (Dragged::Element(id), DropOn::TopLevel) => can_reparent(elements, id, None),
        (Dragged::Element(_), DropOn::Body(_)) => false,
    }
}

/// The drop as one edit. Bodies dropped on a body join its element, or when it has none a new element `new_id`
/// named `new_name` takes the target and them together, FC1's way to group two parts by dragging one onto the other.
pub fn drop_edit(
    doc: &mut Doc,
    dragged: &Dragged,
    on: &DropOn,
    (new_id, new_name): (&str, &str),
) -> Result<(), String> {
    if !can_drop(&elements_of(doc), dragged, on) {
        return Err("nothing to move there".into());
    }
    match (dragged, on) {
        (Dragged::Bodies(ids), DropOn::Element(e)) => set_bodies_element(doc, ids, Some(e)),
        (Dragged::Bodies(ids), DropOn::TopLevel) => set_bodies_element(doc, ids, None),
        (Dragged::Bodies(ids), DropOn::Body(target)) => {
            let ids: Vec<String> = ids.iter().filter(|b| *b != target).cloned().collect();
            let held = super::body_elements(doc).get(target).cloned().filter(|e| known(doc, e));
            match held {
                Some(e) => set_bodies_element(doc, &ids, Some(&e)),
                None => {
                    let mut all = vec![target.clone()];
                    all.extend(ids);
                    add_element(doc, new_id, new_name, None, &all)
                }
            }
        }
        (Dragged::Element(id), DropOn::Element(p)) => set_element_parent(doc, id, Some(p)),
        (Dragged::Element(id), DropOn::TopLevel) => set_element_parent(doc, id, None),
        (Dragged::Element(_), DropOn::Body(_)) => Err("an element cannot go on a body".into()),
    }
}

/// Deletes the rows `keys` as one edit: `b:` bodies through one Remove Body step at the rollback marker, `e:`
/// elements as `remove_element`, and the steps behind feature rows as History deletes them. Other keys are skipped.
pub fn delete_rows(doc: &mut Doc, keys: &[String]) -> Result<(), String> {
    let (steps, bodies, elements) = delete_targets(keys);
    if steps.is_empty() && bodies.is_empty() && elements.is_empty() {
        return Err("nothing to delete".into());
    }
    // Taken before the steps go, so the removeBody never reuses a deleted step's id.
    let remove_id = crate::tools::next_id(doc);
    let mut bodies = bodies;
    if !steps.is_empty() {
        let before = doc.clone();
        crate::timeline::ops::delete(doc, &steps)?;
        bodies.retain(|b| !made_only_by(&before, b, &steps));
    }
    for e in &elements {
        if known(doc, e) {
            remove_element(doc, e)?;
        }
    }
    if !bodies.is_empty() {
        crate::tools::insert(doc, json!({"id": remove_id, "type": "removeBody", "bodies": bodies}))?;
    }
    Ok(())
}

/// True when every step `bodyIds` names as making `body` is among `gone`, so deleting them already took the body.
fn made_only_by(doc: &Doc, body: &str, gone: &[String]) -> bool {
    let mut makers = doc
        .get("bodyIds")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter(|(_, b)| b.as_str() == Some(body))
        .filter_map(|(key, _)| key.rsplit_once(':').map(|(f, _)| f))
        .peekable();
    makers.peek().is_some() && makers.all(|f| gone.iter().any(|g| g == f))
}

/// The step ids, body ids and element ids behind `keys`.
pub fn delete_targets(keys: &[String]) -> (Vec<String>, Vec<String>, Vec<String>) {
    let (mut steps, mut bodies, mut elements) = (Vec::new(), Vec::new(), Vec::new());
    for k in keys {
        let Some((prefix, id)) = k.split_once(':') else { continue };
        let into = match prefix {
            "b" => &mut bodies,
            "e" => &mut elements,
            "p" | "d" | "j" | "m" | "s" => &mut steps,
            _ => continue,
        };
        if !id.is_empty() && !into.iter().any(|x: &String| x == id) {
            into.push(id.to_string());
        }
    }
    (steps, bodies, elements)
}

#[cfg(test)]
#[path = "elements_tests.rs"]
mod tests;
