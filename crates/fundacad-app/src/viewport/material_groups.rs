//! The groups a library's materials stand in.

#[cfg(test)]
#[path = "material_groups_tests.rs"]
mod tests;

use serde_json::{json, Value};

use super::material::{self, Doc};

pub const GROUP_KEY: &str = "group";
/// The groups of the shipped materials, in the order they are shown and named in the app's language.
pub const SHIPPED: [&str; 11] =
    ["metal", "print", "resin", "plastic", "composite", "paint", "glass", "wood", "stone", "soft", "effect"];

pub fn group_of(m: &Value) -> Option<&str> {
    m.get(GROUP_KEY).and_then(Value::as_str).map(str::trim).filter(|g| !g.is_empty())
}

/// `list` by group: the ones in none, then the user's own groups as they first come up, then the shipped ones.
pub fn grouped<'a>(list: &[&'a Value]) -> Vec<(Option<&'a str>, Vec<&'a Value>)> {
    let mut out: Vec<(Option<&str>, Vec<&Value>)> = Vec::new();
    for m in list {
        let g = group_of(m);
        match out.iter_mut().find(|(k, _)| *k == g) {
            Some((_, of)) => of.push(m),
            None => out.push((g, vec![m])),
        }
    }
    out.sort_by_key(|(g, _)| match g {
        None => 0,
        Some(g) => SHIPPED.iter().position(|s| s == g).map_or(1, |i| i + 2),
    });
    out
}

/// Every group of `list` in the order [`grouped`] shows them.
pub fn names(list: &[Value]) -> Vec<String> {
    let rows: Vec<&Value> = list.iter().collect();
    grouped(&rows).into_iter().filter_map(|(g, _)| g.map(str::to_string)).collect()
}

pub fn members(list: &[Value], group: Option<&str>) -> Vec<String> {
    list.iter().filter(|m| group_of(m) == group).filter_map(material::id_of).map(str::to_string).collect()
}

/// Puts `ids` into `group`, or takes them out of theirs.
pub fn set_group(doc: &mut Doc, ids: &[String], group: Option<&str>) {
    let group = group.map(str::trim).filter(|g| !g.is_empty());
    material::edit_rows(doc, ids, |m| match group {
        Some(g) => {
            m.insert(GROUP_KEY.into(), json!(g));
        }
        None => {
            m.remove(GROUP_KEY);
        }
    });
}

/// Renames a group, which joins it to one that has the name. `None` dissolves it.
pub fn rename_group(doc: &mut Doc, group: &str, to: Option<&str>) {
    let ids = members(&material::library(Some(doc)), Some(group));
    set_group(doc, &ids, to);
}

/// `base`, or `base 2` and on when a group has that name.
pub fn fresh_name(list: &[Value], base: &str) -> String {
    let taken: Vec<String> = names(list).iter().map(|g| g.to_lowercase()).collect();
    let free = |n: &String| !taken.contains(&n.to_lowercase());
    std::iter::once(base.to_string()).chain((2..).map(|i| format!("{base} {i}"))).find(free).unwrap_or_default()
}
