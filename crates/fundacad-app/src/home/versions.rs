//! A document's saved versions and branches as FundaCAD 1 keeps them, inside the document under `versions`: the rows
//! Home's drawer and the Versions popover list, the document a version or a branch brings back, and the version a save
//! adds.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use fundacad_client::Doc;
use serde_json::{json, Map, Value};

pub use fundacad_format::summary::{Summary, VersionRow};

pub const REPO: &str = "versions";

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
    read_tree(repo, id, &HashSet::new())
}

/// The hashes version `id` keeps its features and its rest under.
fn hashes<'a>(repo: &'a Value, id: &str) -> HashSet<&'a str> {
    let tree = version(repo, id).ok().and_then(|v| v.get("tree"));
    let features = tree.and_then(|t| t.get("features")).and_then(Value::as_array).into_iter().flatten();
    features.chain(tree.and_then(|t| t.get("rest"))).filter_map(Value::as_str).collect()
}

/// `snapshot_of`, where an object in `skip` is not read. A feature then stands there with its hash for an id.
fn read_tree(repo: &Value, id: &str, skip: &HashSet<&str>) -> Result<Doc, String> {
    let v = version(repo, id)?;
    let objects = repo.get("objects").and_then(Value::as_object);
    let object = |hash: &str| objects.and_then(|o| o.get(hash)).and_then(Value::as_str);
    let tree = v.get("tree");
    let rest = tree.and_then(|t| t.get("rest")).and_then(Value::as_str).filter(|h| !skip.contains(h));
    let rest = match rest {
        Some(hash) => object(hash).ok_or_else(|| crate::i18n::tr!("versions.error.missingSettings", id = id))?,
        None => "{}",
    };
    let mut doc: Doc = serde_json::from_str(rest).map_err(|e| format!("version {id} is damaged: {e}"))?;
    let hashes = tree.and_then(|t| t.get("features")).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut features = Vec::with_capacity(hashes.len());
    for h in &hashes {
        if h.as_str().is_some_and(|h| skip.contains(h)) {
            features.push(json!({ "id": h }));
            continue;
        }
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
    fundacad_core::body_ids::settle_opened(&mut next);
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

/// Whether the document carries a history this app cannot read, one of a newer app. It is kept as it is.
pub fn unread(doc: &Doc) -> bool {
    match doc.get(REPO) {
        None | Some(Value::Null) => false,
        Some(repo) => {
            let empty = repo.as_object().is_some_and(|r| {
                r.get("versions").is_none_or(|v| v.as_array().is_some_and(Vec::is_empty))
                    && r.get("objects").is_none_or(|o| o.as_object().is_some_and(Map::is_empty))
            });
            let odd = |key: &str, ours: fn(&Value) -> bool| repo.get(key).is_some_and(|v| !v.is_null() && !ours(v));
            odd("versions", Value::is_array)
                || odd("objects", Value::is_object)
                || odd("branches", Value::is_object)
                || (!empty && live_summary(doc).versions.is_empty())
        }
    }
}

/// FundaCAD 1's `contentHash`, over UTF-16 units as JavaScript walks a string.
pub(super) fn content_hash(text: &str) -> String {
    let (mut a, mut b, mut n) = (0x811c_9dc5_u32, 0x0100_0193_u32, 0usize);
    for c in text.encode_utf16() {
        a = (a ^ u32::from(c)).wrapping_mul(0x0100_0193);
        b = b.wrapping_add(u32::from(c)).wrapping_mul(0x5bd1_e995).rotate_left(13);
        n += 1;
    }
    format!("{a:08x}{b:08x}{n:x}")
}

/// `JSON.stringify`, whose numbers have no `.0`, so both apps hash a feature the same.
pub(super) fn js_text(v: &Value) -> String {
    fn write(v: &Value, out: &mut String) {
        match v {
            Value::Number(n) if n.is_f64() => out.push_str(&js_number(n.as_f64().unwrap_or_default())),
            Value::Array(a) => {
                out.push('[');
                for (i, v) in a.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write(v, out);
                }
                out.push(']');
            }
            Value::Object(o) => {
                out.push('{');
                for (i, (k, v)) in o.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    out.push_str(&Value::from(k.as_str()).to_string());
                    out.push(':');
                    write(v, out);
                }
                out.push('}');
            }
            v => out.push_str(&v.to_string()),
        }
    }
    let mut out = String::new();
    write(v, &mut out);
    out
}

fn js_number(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    if (1e-6..1e21).contains(&v.abs()) {
        return format!("{v}");
    }
    let text = format!("{v:e}");
    match text.contains("e-") {
        true => text,
        false => text.replace('e', "e+"),
    }
}

/// What a version keeps outside the features. The cut is a view, and the geometry stays with the document.
fn rest_of(doc: &Doc) -> Doc {
    let out = ["features", REPO, "sectionView", fundacad_format::json_doc::EMBEDDED_GEOMETRY_KEY];
    doc.iter().filter(|(k, _)| !out.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect()
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a == b || a.as_f64() == b.as_f64(),
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b)),
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| same(v, w)))
        }
        _ => a == b,
    }
}

/// Whether two documents differ outside their features. What the app writes by itself is no change of the person: the
/// format number, the body names a build hands out and the numbers worked out from the parameter table.
fn settings_differ(a: &Doc, b: &Doc) -> bool {
    let table = a.contains_key("paramDefs") && b.contains_key("paramDefs");
    let ours = |k: &str| {
        matches!(k, "version" | "bodyIds" | "facePrints" | "features" | REPO | "sectionView" | "geometry")
            || (table && k == "parameters")
    };
    let empty = |v: Option<&Value>| match v {
        None | Some(Value::Null) => true,
        Some(Value::Object(o)) => o.is_empty(),
        Some(Value::Array(a)) => a.is_empty(),
        _ => false,
    };
    a.keys().chain(b.keys()).filter(|k| !ours(k)).any(|k| match (a.get(k), b.get(k)) {
        (Some(a), Some(b)) if same(a, b) => false,
        (a, b) => !(empty(a) && empty(b)),
    })
}

/// What changed from one state of the document to another, the steps by id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Diff {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub changed: Vec<String>,
    /// Anything outside the features, as parameters, materials or what is shown.
    pub settings: bool,
    /// The steps kept stand in another order.
    pub order: bool,
}

impl Diff {
    pub fn count(&self) -> usize {
        self.added.len()
            + self.removed.len()
            + self.changed.len()
            + usize::from(self.settings)
            + usize::from(self.order)
    }
}

fn diff(before: &Doc, after: &Doc) -> Diff {
    let by_id = |doc| crate::timeline::features(doc).into_iter().map(|f| (crate::timeline::id_of(f), f));
    let (was, now): (HashMap<_, _>, HashMap<_, _>) = (by_id(before).collect(), by_id(after).collect());
    let ids = |doc, keep: &dyn Fn(&str) -> bool| -> Vec<String> {
        by_id(doc).map(|(id, _)| id).filter(|id| keep(id)).map(str::to_string).collect()
    };
    let differs = |id: &str| {
        let (Some(a), Some(b)) = (was.get(id), now.get(id)) else { return false };
        a.len() != b.len() || a.iter().any(|(k, v)| !b.get(k).is_some_and(|w| same(v, w)))
    };
    Diff {
        added: ids(after, &|id| !was.contains_key(id)),
        removed: ids(before, &|id| !now.contains_key(id)),
        changed: ids(after, &differs),
        settings: settings_differ(before, after),
        order: ids(before, &|id| now.contains_key(id)) != ids(after, &|id| was.contains_key(id)),
    }
}

/// What changed in version `id` since the one it was saved after, with the two to name the steps from. An unreadable
/// one counts as empty, its Restore says why it is.
pub fn changes_in(doc: &Doc, id: &str, parent: Option<&str>) -> (Diff, Doc, Doc) {
    let read = |id: &str| doc.get(REPO).and_then(|r| snapshot_of(r, id).ok()).unwrap_or_default();
    let (now, was) = (read(id), parent.map(read).unwrap_or_default());
    let mut d = diff(&was, &now);
    d.settings &= parent.is_some();
    (d, was, now)
}

/// How much changed in version `id` as `changes_in` counts it, without reading the steps both versions share.
pub fn counts_in(doc: &Doc, id: &str, parent: Option<&str>) -> Diff {
    let Some(repo) = doc.get(REPO) else { return Diff::default() };
    let own = hashes(repo, id);
    let shared = parent.map(|p| hashes(repo, p).intersection(&own).copied().collect()).unwrap_or_default();
    let read = |id: &str| read_tree(repo, id, &shared).unwrap_or_default();
    let mut d = diff(&parent.map(read).unwrap_or_default(), &read(id));
    d.settings &= parent.is_some();
    d
}

/// What changed since the branch's newest version, None before the first one.
pub fn changes_since(doc: &Doc) -> Option<Diff> {
    let s = live_summary(doc);
    let mut head = snapshot_of(doc.get(REPO)?, s.branches.get(&s.current)?).unwrap_or_default();
    if let Err(e) = fundacad_core::migrate::migrate(&mut head) {
        log::warn!("the newest version was not brought up to date: {e}");
    }
    Some(diff(&head, doc))
}

/// Adds what `doc` holds as the newest version of its branch. False when nothing changed since the last one. A history
/// of a newer app is an error, it is never written over.
pub fn commit(doc: &mut Doc, message: &str, time: u64) -> Result<bool, String> {
    if unread(doc) {
        return Err(crate::i18n::t("versions.note.newer"));
    }
    if changes_since(doc).is_some_and(|d| d.count() == 0) {
        return Ok(false);
    }
    let s = live_summary(doc);
    let parent = s.branches.get(&s.current).cloned();
    let rest = js_text(&Value::Object(rest_of(doc)));
    let features: Vec<String> =
        doc.get("features").and_then(Value::as_array).into_iter().flatten().map(js_text).collect();
    let hashes: Vec<String> = features.iter().map(|f| content_hash(f)).collect();
    let rest_hash = content_hash(&rest);
    let id = content_hash(&format!(
        "{}|{}|{time}|{message}|{rest_hash}|{}",
        parent.as_deref().unwrap_or_default(),
        s.current,
        hashes.join(",")
    ));
    let version = json!({
        "id": id, "parent": parent, "branch": s.current, "message": message, "time": time,
        "tree": { "features": hashes, "rest": rest_hash },
    });
    if !doc.get(REPO).is_some_and(Value::is_object) {
        doc.insert(REPO.into(), json!({}));
    }
    let repo = doc.get_mut(REPO).and_then(Value::as_object_mut).expect("set above");
    let mut part = |key: &str, empty: Value| {
        let slot = repo.entry(key).or_insert_with(|| empty.clone());
        if std::mem::discriminant(slot) != std::mem::discriminant(&empty) {
            *slot = empty;
        }
        slot.take()
    };
    let (mut objects, mut versions, mut branches) =
        (part("objects", json!({})), part("versions", json!([])), part("branches", json!({})));
    let known = objects.as_object_mut().expect("an object");
    for (hash, text) in hashes.iter().zip(features).chain([(&rest_hash, rest)]) {
        known.entry(hash.as_str()).or_insert(Value::String(text));
    }
    versions.as_array_mut().expect("a list").push(version);
    branches[s.current.as_str()] = json!(id);
    repo.extend([
        ("objects".to_string(), objects),
        ("versions".to_string(), versions),
        ("branches".to_string(), branches),
        ("current".to_string(), json!(s.current)),
    ]);
    Ok(true)
}

/// The name a new branch gets, or why it cannot have it.
pub fn branch_name(s: &Summary, typed: &str) -> Result<String, String> {
    let name = typed.split_whitespace().collect::<Vec<_>>().join("-");
    if name.is_empty() {
        return Err(crate::i18n::t("versions.error.needsName"));
    }
    if s.branches.contains_key(&name) {
        return Err(crate::i18n::tr!("versions.error.branchExists", name = &name));
    }
    Ok(name)
}

/// Starts branch `name` at version `from` and moves `doc` onto it.
pub fn start_branch(doc: &mut Doc, name: &str, from: &str) -> Result<(), String> {
    if !doc.get(REPO).and_then(|r| r.get("branches")).is_some_and(Value::is_object) {
        return Err(format!("no version {from}"));
    }
    restore(doc, from)?;
    if let Some(repo) = doc.get_mut(REPO) {
        repo["branches"][name] = json!(from);
        repo["current"] = json!(name);
    }
    Ok(())
}

/// Puts the document back to `step`, one `lighten` made.
pub fn put_back(doc: &mut Doc, step: &Doc) {
    let mut step = step.clone();
    carry_history(&mut step, doc);
    *doc = step;
}

/// `doc` for a list of undo steps: the history goes along once, with the document, and a step holds only the branch
/// it was on.
pub fn lighten(doc: &mut Doc) {
    if let Some(repo) = doc.get_mut(REPO).filter(|r| r.is_object()) {
        let current = repo.get("current").cloned().unwrap_or_default();
        *repo = json!({ "current": current });
    }
}

/// A step made by `lighten` with the history `now` holds, so an undo never takes a saved version away.
pub fn carry_history(step: &mut Doc, now: &Doc) {
    let was = step.get(REPO).and_then(|r| r.get("current")).cloned();
    let Some(mut repo) = now.get(REPO).cloned() else {
        step.shift_remove(REPO);
        return;
    };
    let known = |b: &Value| b.as_str().is_some_and(|b| repo.get("branches").is_some_and(|all| all.get(b).is_some()));
    if let Some(current) = was.filter(known) {
        repo["current"] = current;
    }
    step.insert(REPO.into(), repo);
}

/// Gives `doc` the history of `had` when it holds less of it, as a document kept from before a version was saved does.
pub fn keep_history(doc: &mut Doc, had: &Doc) {
    let size = |d: &Doc, key: &str| match d.get(REPO).and_then(|r| r.get(key)) {
        None => 0,
        Some(Value::Array(list)) => list.len(),
        Some(Value::Object(map)) => map.len(),
        Some(_) => 1,
    };
    let known = had.get(REPO).and_then(Value::as_object);
    if known.is_some_and(|r| r.keys().any(|k| size(doc, k) < size(had, k))) {
        carry_history(doc, had);
    }
}
