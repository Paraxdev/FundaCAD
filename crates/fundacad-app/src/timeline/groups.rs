//! History folders are consecutive runs of the same label. Editing a folder never moves a step.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value};

use super::{features, id_of, labels, ops, Feature};
use crate::i18n::t;

pub const GROUPS: &str = "historyGroups";

fn name<'a>(doc: &'a Map<String, Value>, id: &str) -> Option<&'a str> {
    doc.get(GROUPS)?.get(id)?.as_str().map(str::trim).filter(|s| !s.is_empty())
}

pub fn adjacent(doc: &Map<String, Value>, ids: &[String]) -> bool {
    if ids.is_empty() {
        return false;
    }
    let wanted: HashSet<_> = ids.iter().map(String::as_str).collect();
    let mut matched = 0;
    for f in features(doc) {
        if wanted.contains(id_of(f)) {
            matched += 1;
        } else if matched > 0 {
            break;
        }
    }
    matched == ids.len()
}

/// An empty label ungroups the selected steps. As with notes, names live outside the geometry.
pub fn assign(doc: &mut Map<String, Value>, ids: &[String], label: &str) -> Result<(), String> {
    if !adjacent(doc, ids) {
        return Err(t("history.groups.adjacent"));
    }
    let label = label.trim();
    let groups = doc.entry(GROUPS).or_insert_with(|| Value::Object(Map::new()));
    let Some(groups) = groups.as_object_mut() else { return Err(format!("{GROUPS} is not a table")) };
    for id in ids {
        if label.is_empty() {
            groups.remove(id);
        } else {
            groups.insert(id.to_owned(), label.into());
        }
    }
    if groups.is_empty() {
        doc.remove(GROUPS);
    }
    Ok(())
}

pub struct Header {
    pub title: String,
    pub members: Vec<String>,
    pub collapsed: bool,
    pub filtered: bool,
}

#[derive(Default)]
pub struct Layout {
    pub shown: HashSet<String>,
    pub nested: HashSet<String>,
    pub headers: HashMap<usize, Header>,
}

fn matches(doc: &Map<String, Value>, f: &Feature, words: &[&str], group: &str) -> bool {
    let id = id_of(f);
    let text = format!(
        "{} {} {} {} {} {}",
        id,
        labels::own_name(f).unwrap_or_default(),
        labels::type_label(f),
        f.get("type").and_then(Value::as_str).unwrap_or_default(),
        ops::note(doc, id).unwrap_or_default(),
        group
    );
    let text = text.to_lowercase();
    words.iter().all(|word| text.contains(word))
}

/// Filter in document order. Headers are keyed by the first visible member's original index.
/// Searching temporarily opens folders, and a rollback within a group keeps the marker between its steps.
pub fn layout(
    doc: &Map<String, Value>,
    related: Option<&[String]>,
    query: &str,
    folded: &HashSet<String>,
    grouping: bool,
) -> Layout {
    let all = features(doc);
    let visible = related.map(|ids| ids.iter().map(String::as_str).collect::<HashSet<_>>());
    let query = query.to_lowercase();
    let words: Vec<_> = query.split_whitespace().collect();
    let marker = doc.get("rollback").and_then(Value::as_u64).map(|r| r as usize).unwrap_or(all.len());
    let mut result = Layout::default();
    let mut start = 0;
    while start < all.len() {
        let key = id_of(all[start]);
        let group = name(doc, key);
        let mut end = start + 1;
        if group.is_some() {
            while end < all.len() && name(doc, id_of(all[end])) == group {
                end += 1;
            }
        }
        let split = start < marker && marker < end;
        let partial = visible.as_ref().is_some_and(|ids| all[start..end].iter().any(|f| !ids.contains(id_of(f))));
        let collapsed = group.is_some() && folded.contains(key) && words.is_empty() && !grouping && !split && !partial;
        let mut first = None;
        let mut count = 0;
        for (i, f) in all.iter().enumerate().take(end).skip(start) {
            let id = id_of(f);
            if visible.as_ref().is_some_and(|ids| !ids.contains(id))
                || (!words.is_empty() && !matches(doc, f, &words, group.unwrap_or_default()))
            {
                continue;
            }
            first.get_or_insert(i);
            count += 1;
            if !collapsed {
                result.shown.insert(id.to_owned());
                if group.is_some() {
                    result.nested.insert(id.to_owned());
                }
            }
        }
        if let (Some(i), Some(title)) = (first, group) {
            let members = all[start..end].iter().map(|f| id_of(f).to_owned()).collect();
            result.headers.insert(
                i,
                Header {
                    title: title.into(),
                    members,
                    collapsed,
                    filtered: count < end - start || !words.is_empty() || split || grouping,
                },
            );
        }
        start = end;
    }
    result
}

#[cfg(test)]
#[path = "groups_tests.rs"]
mod tests;
