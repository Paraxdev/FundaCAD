//! A document's saved versions and branches as FundaCAD 1 keeps them, inside the document under `versions`: the rows
//! Home's drawer lists, and the document a version or a branch brings back.

use std::path::Path;

use fundacad_client::Doc;
use serde_json::Value;

pub use fundacad_format::summary::{Summary, VersionRow};

const REPO: &str = "versions";

/// The open document's history in the shape a closed file's summary has.
pub fn live_summary(doc: &Doc) -> Summary {
    fundacad_format::summary::summary_of_repo(doc.get(REPO))
}

/// Newest first, following parents from the branch's newest version, as the Versions panel lists them.
pub fn branch_log<'a>(s: &'a Summary, branch: &str) -> Vec<&'a VersionRow> {
    let mut out: Vec<&VersionRow> = Vec::new();
    let find = |id: &str| s.versions.iter().find(|v| v.id == id);
    let mut next = s.branches.get(branch).and_then(|id| find(id));
    while let Some(v) = next.filter(|v| !out.iter().any(|o| o.id == v.id)) {
        out.push(v);
        next = v.parent.as_deref().and_then(find);
    }
    out
}

/// The current branch first, then the others by name.
pub fn branch_names(s: &Summary) -> Vec<String> {
    let mut rest: Vec<String> = s.branches.keys().filter(|b| **b != s.current).cloned().collect();
    rest.sort_by_key(|b| b.to_lowercase());
    if s.branches.contains_key(&s.current) {
        rest.insert(0, s.current.clone());
    }
    rest
}

/// The title of a copy opened at a version, safe as a file name.
pub fn copy_name(path: &Path, message: &str) -> String {
    let what = match message.trim() {
        "" => "copy",
        m => m,
    };
    let name = format!("{} ({what})", super::list::display_name(path));
    let safe: String =
        name.chars().filter(|c| !matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|')).collect();
    safe.chars().take(60).collect::<String>().trim().to_string()
}

fn version<'a>(repo: &'a Value, id: &str) -> Result<&'a Value, String> {
    repo.get(REPO)
        .and_then(Value::as_array)
        .and_then(|vs| vs.iter().find(|v| v.get("id").and_then(Value::as_str) == Some(id)))
        .ok_or_else(|| format!("no version {id}"))
}

/// The version's message, empty when there is no such version.
pub fn message_of(doc: &Doc, id: &str) -> String {
    doc.get(REPO)
        .and_then(|r| version(r, id).ok())
        .and_then(|v| v.get("message"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// The document as version `id` saved it, without the history: its `rest` object with the features put back in order.
pub fn snapshot_of(repo: &Value, id: &str) -> Result<Doc, String> {
    let v = version(repo, id)?;
    let objects = repo.get("objects").and_then(Value::as_object);
    let object = |hash: &str| objects.and_then(|o| o.get(hash)).and_then(Value::as_str);
    let tree = v.get("tree");
    let rest = tree.and_then(|t| t.get("rest")).and_then(Value::as_str).and_then(object).unwrap_or("{}");
    let mut doc: Doc = serde_json::from_str(rest).map_err(|e| format!("version {id} is damaged: {e}"))?;
    let hashes = tree.and_then(|t| t.get("features")).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut features = Vec::with_capacity(hashes.len());
    for h in &hashes {
        let text = h.as_str().and_then(object).ok_or_else(|| format!("version {id} is missing a feature"))?;
        features.push(serde_json::from_str(text).map_err(|e| format!("version {id} is damaged: {e}"))?);
    }
    doc.insert("features".into(), Value::Array(features));
    doc.remove(REPO);
    Ok(doc)
}

/// Puts version `id` in place of what `doc` holds, its history kept, as FundaCAD 1's `restoreVersion` does. Imported
/// geometry the version does not carry stays, it may still be referenced.
pub fn restore(doc: &mut Doc, id: &str) -> Result<(), String> {
    let repo = doc.get(REPO).ok_or_else(|| format!("no version {id}"))?;
    let mut next = snapshot_of(repo, id)?;
    fundacad_core::migrate::migrate(&mut next).map_err(|e| e.to_string())?;
    let (repo, geometry) = (doc.remove(REPO), doc.remove("geometry"));
    *doc = next;
    if let Some(repo) = repo {
        doc.insert(REPO.into(), repo);
    }
    if let Some(geometry) = geometry {
        doc.entry("geometry").or_insert(geometry);
    }
    Ok(())
}

/// Moves `doc` onto branch `name` and brings back its newest version.
pub fn switch_branch(doc: &mut Doc, name: &str) -> Result<(), String> {
    let head = doc
        .get(REPO)
        .and_then(|r| r.get("branches"))
        .and_then(|b| b.get(name))
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| format!("no branch called {name}"))?;
    restore(doc, &head)?;
    if let Some(repo) = doc.get_mut(REPO).and_then(Value::as_object_mut) {
        repo.insert("current".into(), Value::String(name.into()));
    }
    Ok(())
}

/// The branch the open document is on, as its summary works it out.
pub fn current_branch(doc: &Doc) -> String {
    live_summary(doc).current
}
