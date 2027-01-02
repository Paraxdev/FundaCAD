//! The document an agent edits, kept as untyped JSON so a feature type this build never heard of still round
//! trips. `paramDefs` (name -> {expr, value, unit}) is the truth; `parameters` is the name to number cache the
//! engine reads, since it has no expression evaluator.

use std::collections::{BTreeMap, BTreeSet};

use fundacad_core::body_ids::{forget_feature, join_went_stale};
use fundacad_core::params::{eval_node, is_reserved_name, parse_expr, refs_of, Expr};
use fundacad_core::schema::Feature;
use serde_json::{json, Map, Value};

#[cfg(test)]
mod tests;

pub type Doc = Map<String, Value>;

pub const FORMAT_VERSION: i64 = fundacad_core::schema::DOCUMENT_VERSION as i64;
/// A file with packed reference meshes says so with this one.
pub const READS_UP_TO: i64 = fundacad_core::schema::PACKED_MESH_VERSION as i64;

/// An edit that would leave the document unbuildable, refused before anything is written.
#[derive(Debug, Clone)]
pub struct DocumentError(pub String);

impl std::fmt::Display for DocumentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DocumentError {}

fn err<T>(message: impl Into<String>) -> Result<T, DocumentError> {
    Err(DocumentError(message.into()))
}

pub fn new_document() -> Doc {
    let mut d = Map::new();
    d.insert("version".into(), json!(FORMAT_VERSION));
    d.insert("parameters".into(), json!({}));
    d.insert("paramDefs".into(), json!({}));
    d.insert("features".into(), json!([]));
    d.insert("bodyIds".into(), json!({}));
    d
}

/// Feature types in `doc` neither the engine nor a shipped plugin knows, with how
/// many features use each, most used first. A file from a newer FundaCAD holds them.
pub fn unknown_feature_types(doc: &Doc) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for f in features(doc) {
        let Some(t) = f.get("type").and_then(Value::as_str) else { continue };
        if Feature::is_core_type(t) || crate::schema::features().contains_key(t) {
            continue;
        }
        match out.iter_mut().find(|(n, _)| n == t) {
            Some((_, c)) => *c += 1,
            None => out.push((t.to_owned(), 1)),
        }
    }
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out
}

/// The facts the app's open notice gives about a file from another version, None for one read whole.
/// Types are named by their ids, as `feature_add` and `schema` take them.
pub fn newer_file_note(doc: &Doc) -> Option<String> {
    let stamp = i64::try_from(fundacad_core::migrate::version_of(doc)).unwrap_or(i64::MAX);
    let newer = stamp > READS_UP_TO;
    let unknown = unknown_feature_types(doc);
    let total: usize = unknown.iter().map(|(_, c)| c).sum();
    let names = unknown
        .iter()
        .map(|(t, c)| if *c > 1 { format!("{t} ({c})") } else { t.clone() })
        .collect::<Vec<_>>()
        .join(", ");
    let one = total == 1;
    let (it, subject, is) = if one { ("it", "It", "is") } else { ("them", "They", "are") };
    let kept = format!("{subject} {is} kept and saved with the file. Bodies after {it} may differ.");
    let count = if one { "1 feature".to_owned() } else { format!("{total} features") };
    if newer {
        let head = format!(
            "this file is from a newer version of FundaCAD (document version {stamp}, this build reads up to {READS_UP_TO})."
        );
        if total == 0 {
            return Some(format!("{head} Anything this version does not know is kept and saved with the file."));
        }
        let was = if one { "was" } else { "were" };
        return Some(format!(
            "{head} {count} {was} not included because this version does not know {it}: {names}. {kept} Update FundaCAD to build {it}."
        ));
    }
    if total == 0 {
        return None;
    }
    // The app updates an old file when it opens it (src/document/migrate.ts),
    // MCP reads it as written, so an old feature type is not built here.
    if stamp < FORMAT_VERSION {
        return Some(format!(
            "this file is from an older version of FundaCAD (document version {stamp}), which MCP reads as written, \
             without the updates the app makes when it opens one. {count} {is} not built here: {names}. \
             Open the file in the app and save it there to update it."
        ));
    }
    Some(format!("{count} {} a plugin that is not running here: {names}. {kept}", if one { "needs" } else { "need" }))
}

/// Never claims a version above this build's. An older stamp stays, since MCP does not run the app's
/// migrations and a higher one would make the app skip them.
pub fn stamp_for_save(doc: &mut Doc) {
    if doc.get("version").and_then(Value::as_i64).is_some_and(|v| v > FORMAT_VERSION) {
        doc.insert("version".into(), json!(FORMAT_VERSION));
    }
}

/// `parameters` and `paramDefs`, added when a document arrived without them.
pub fn fill_defaults(doc: &mut Doc) {
    doc.entry("parameters").or_insert_with(|| json!({}));
    doc.entry("paramDefs").or_insert_with(|| json!({}));
}

/// What is wrong with the document's top level shape, if anything.
pub fn shape_problem(doc: &Doc) -> Option<&'static str> {
    if !doc.get("features").is_some_and(Value::is_array) {
        return Some("`features` is not a list");
    }
    if doc.get("parameters").is_some_and(|p| !p.is_object()) {
        return Some("`parameters` is not an object");
    }
    if doc.get("paramDefs").is_some_and(|p| !p.is_object()) {
        return Some("`paramDefs` is not an object");
    }
    None
}

pub fn features(doc: &Doc) -> &[Value] {
    doc.get("features").and_then(Value::as_array).map_or(&[][..], Vec::as_slice)
}

fn features_mut(doc: &mut Doc) -> &mut Vec<Value> {
    doc.entry("features").or_insert_with(|| json!([])).as_array_mut().expect("features is a list")
}

pub fn feature_ids(doc: &Doc) -> Vec<String> {
    features(doc).iter().map(|f| str_field(f, "id").unwrap_or_default().to_string()).collect()
}

fn str_field<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

pub fn find_feature<'a>(doc: &'a Doc, fid: &str) -> Option<(usize, &'a Value)> {
    features(doc).iter().enumerate().find(|(_, f)| str_field(f, "id") == Some(fid))
}

/// `prefix` plus the lowest free number. Ids are how later features name earlier ones, so never positional. A parameter
/// may still drive a deleted feature, whose id stays taken.
pub fn next_id(doc: &Doc, prefix: &str) -> String {
    let defs = doc.get("paramDefs").and_then(Value::as_object).into_iter().flat_map(|d| d.values());
    let driven =
        defs.filter_map(|d| d.get("target")).filter_map(|t| str_field(t, "feature").or(str_field(t, "sketch")));
    let used: BTreeSet<String> = feature_ids(doc).into_iter().chain(driven.map(str::to_owned)).collect();
    let mut n = 1;
    loop {
        let candidate = format!("{prefix}{n}");
        if !used.contains(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

const PREFIXES: &[(&str, &str)] = &[
    ("sketch", "sk"),
    ("extrude", "ex"),
    ("revolve", "rev"),
    ("fillet", "fil"),
    ("chamfer", "cha"),
    ("press-pull", "pp"),
    ("box", "bx"),
    ("cylinder", "cy"),
    ("cone", "cn"),
    ("torus", "to"),
    ("sphere", "sp"),
    ("shell", "sh"),
    ("boolean", "bo"),
    ("mirror", "mir"),
    ("loft", "lo"),
    ("sweep", "sw"),
    ("pipe", "pi"),
    ("curve", "cv"),
    ("rib", "rib"),
    ("freeform", "ff"),
    ("datumPlane", "pl"),
    ("move", "mv"),
    ("duplicate", "dup"),
    ("patternCircular", "pc"),
    ("patternLinear", "pln"),
    ("patternPath", "pp"),
    ("split", "spl"),
    ("separate", "sep"),
    ("textOnFace", "txt"),
    ("hole", "ho"),
    ("mechanism", "mech"),
];

fn prefix_for(kind: &str) -> &'static str {
    PREFIXES.iter().find(|(k, _)| *k == kind).map_or("f", |(_, p)| *p)
}

pub(crate) fn is_id(s: &str) -> bool {
    let mut chars = s.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic())
        && s.len() <= 64
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// A feature can only reference what is ABOVE it, so inserting at `at` is a real operation, not a convenience.
pub fn add_feature(doc: &mut Doc, feature: &Value, at: Option<i64>) -> Result<String, DocumentError> {
    add_feature_noted(doc, feature, at).map(|(fid, _)| fid)
}

/// Notes each sketch shortcut it expanded ("polyline p became lines p_1..p_4"),
/// since the ids the agent will see are not the ones it wrote.
pub fn add_feature_noted(
    doc: &mut Doc,
    feature: &Value,
    at: Option<i64>,
) -> Result<(String, Vec<String>), DocumentError> {
    let Some(obj) = feature.as_object() else {
        return err("a feature needs a `type`");
    };
    let kind = str_field(feature, "type").unwrap_or_default();
    if kind.is_empty() {
        return err("a feature needs a `type`");
    }
    if !crate::schema::features().contains_key(kind) {
        return err(format!("unknown feature type: {kind}"));
    }
    let mut f = obj.clone();
    let fid = match f.get("id") {
        None | Some(Value::Null) => {
            let fid = next_id(doc, prefix_for(kind));
            f.insert("id".into(), json!(fid));
            fid
        }
        Some(v) => {
            let text = v.as_str().map_or_else(|| v.to_string(), str::to_string);
            if !is_id(&text) {
                return err(format!("bad feature id {}: letters, digits and _ only", py_repr(v)));
            }
            if feature_ids(doc).iter().any(|k| k == &text) {
                return err(format!("feature id '{text}' is already used"));
            }
            text
        }
    };
    canonical_mirror(&mut f);
    let notes = match crate::shortcuts::expand(&mut f, Some(&[])) {
        Ok(n) => n,
        Err(msg) => return err(msg),
    };
    if let Some(msg) = missing_fields_message(kind, &f) {
        return err(msg);
    }
    if let Some(msg) = unread_fields_message(kind, &f, |_| true) {
        return err(msg);
    }
    let f = Value::Object(f);
    forget_stale_join(doc, None, &f);
    let feats = features_mut(doc);
    match at {
        Some(at) if (at as usize) < feats.len() => {
            feats.insert(at.max(0) as usize, f);
        }
        _ => feats.push(f),
    }
    Ok((fid, notes))
}

/// A feature that became a join, or joins other targets now, loses its
/// `bodyIds` records so the merged body takes its target's id.
fn forget_stale_join(doc: &mut Doc, before: Option<&Value>, after: &Value) {
    if !join_went_stale(before, after) {
        return;
    }
    if let (Some(fid), Some(Value::Object(map))) = (str_field(after, "id"), doc.get_mut("bodyIds")) {
        forget_feature(map, fid);
    }
}

/// The keys `doc_get` hands out, the only ones `doc_set` replaces whether or not the incoming document names them.
pub const DOC_GET_KEYS: [&str; 5] = ["features", "parameters", "paramDefs", "bodyIds", "version"];

/// `doc_get` never showed the assistant the open document's other keys (stress, environment, materials,
/// overlays), so the ones `next` leaves out stay. A key `next` sets to null is cleared.
pub fn keep_unnamed_keys(open: &Doc, next: &mut Doc) {
    for (key, value) in open {
        if !DOC_GET_KEYS.contains(&key.as_str()) && !next.contains_key(key) {
            next.insert(key.clone(), value.clone());
        }
    }
    next.retain(|key, value| DOC_GET_KEYS.contains(&key.as_str()) || !value.is_null());
}

/// `forget_stale_join` for a whole document handed over in place of `before`, since `doc_get`, edit, `doc_set`
/// is an edit too. A feature `before` lacks is left alone: a new file's joins may predate the map.
pub fn forget_stale_joins(before: &Doc, after: &mut Doc) {
    let was: BTreeMap<&str, &Value> = features(before).iter().filter_map(|f| Some((str_field(f, "id")?, f))).collect();
    let now: Vec<Value> = features(after).to_vec();
    for f in &now {
        if let Some(prior) = str_field(f, "id").and_then(|id| was.get(id).copied()) {
            forget_stale_join(after, Some(prior), f);
        }
    }
}

/// A merge cannot remove a field, yet `upTo` on a press/pull and `axisEdge` on a revolve change meaning
/// by their PRESENCE: `replace` takes them off, and so does a null in a merge patch.
pub fn update_feature(doc: &mut Doc, fid: &str, patch: &Value, replace: bool) -> Result<Value, DocumentError> {
    update_feature_noted(doc, fid, patch, replace).map(|(v, _)| v)
}

/// Also notes each sketch shortcut it expanded and each bound field it gave a new value.
pub fn update_feature_noted(
    doc: &mut Doc,
    fid: &str,
    patch: &Value,
    replace: bool,
) -> Result<(Value, Vec<String>), DocumentError> {
    let Some((i, existing)) = find_feature(doc, fid) else {
        return err(missing_feature(doc, fid));
    };
    let existing = existing.clone();
    let patch = patch.as_object().cloned().unwrap_or_default();
    let sent: BTreeSet<String> = patch.keys().cloned().collect();
    let mut out = if replace {
        let mut out = patch;
        out.insert("id".into(), json!(fid));
        if !out.contains_key("type") {
            if let Some(t) = existing.get("type") {
                out.insert("type".into(), t.clone());
            }
        }
        out
    } else {
        let mut out = existing.as_object().cloned().unwrap_or_default();
        for (k, v) in patch {
            if k == "id" {
                continue;
            }
            if k == "type" && !v.as_str().is_some_and(|t| !t.is_empty()) {
                return err("a feature needs a `type`");
            }
            if v.is_null() {
                out.remove(&k);
            } else {
                out.insert(k, v);
            }
        }
        out.insert("id".into(), json!(fid));
        out
    };
    out.entry("id").or_insert_with(|| json!(fid));
    let was = str_field(&existing, "type").unwrap_or_default();
    let now = out.get("type").and_then(Value::as_str).unwrap_or_default().to_owned();
    if now != was {
        check_new_type(fid, was, &now, &out)?;
    }
    canonical_mirror(&mut out);
    // Only what this call sent: a document may carry fields from a newer build,
    // and editing another field must not refuse over them.
    let fresh = |k: &str| replace || sent.contains(k);
    let kept = existing.get("entities").and_then(Value::as_array).cloned().unwrap_or_default();
    let notes = match crate::shortcuts::expand(&mut out, fresh("entities").then_some(kept.as_slice())) {
        Ok(n) => n,
        Err(msg) => return err(msg),
    };
    if let Some(msg) = unread_fields_message(&now, &out, fresh) {
        return err(msg);
    }
    let (rebound, said) = rebind_edited_fields(doc, fid, &existing, &mut out);
    let mut notes = notes;
    notes.extend(said);
    let value = Value::Object(out);
    if rebound.is_empty() {
        forget_stale_join(doc, Some(&existing), &value);
        features_mut(doc)[i] = value.clone();
        return Ok((value, notes));
    }
    // Tried on a copy first, so a refused expression changes nothing.
    let mut next = doc.clone();
    forget_stale_join(&mut next, Some(&existing), &value);
    features_mut(&mut next)[i] = value;
    for (name, _, text) in &rebound {
        if let Some(d) = param_defs_mut(&mut next).get_mut(name).and_then(Value::as_object_mut) {
            d.insert("expr".into(), json!(text));
        }
    }
    let issues = recompute_parameters(&mut next);
    for (name, field, text) in &rebound {
        if let Some(why) = issues.get(name).filter(|w| *w != DANGLING).or_else(|| issues.get(&sketch_issue(fid))) {
            return err(format!("{fid}: {field} follows parameter {name}, and {name} = '{text}': {why}"));
        }
    }
    *doc = next;
    let value = features(doc)[i].clone();
    Ok((value, notes))
}

/// New values for fields a model parameter drives move into that parameter's expression, as the app's
/// `commitFieldExpr` does; written into the field alone, the next recompute would put them back.
/// A value the field already holds is no edit, so a `replace` echoing `doc_get` keeps every binding.
fn rebind_edited_fields(
    doc: &Doc,
    fid: &str,
    existing: &Value,
    out: &mut Map<String, Value>,
) -> (Vec<(String, String, String)>, Vec<String>) {
    use fundacad_core::params::targets::{feature_target_resolves, field_holder_mut, read_target, write_target};
    let mut rebound = Vec::new();
    let mut notes = Vec::new();
    let mut edited = [Value::Object(std::mem::take(out))];
    for (name, d) in &param_defs(doc) {
        let Some(target) = d.get("target") else {
            continue;
        };
        let part = |key: &str| target.get(key).and_then(Value::as_str);
        let of_feature = part("kind") == Some("feature");
        if part(if of_feature { "feature" } else { "sketch" }) != Some(fid) {
            continue;
        }
        let entry = part("constraint").or(part("entity")).or(part("pattern"));
        let field = part("field").unwrap_or("value");
        let field = &entry.map_or_else(|| field.to_owned(), |id| format!("{id} {field}"));
        let old = read_target(std::slice::from_ref(existing), target).cloned();
        let text = match read_target(&edited, target) {
            Some(new) if same_value(Some(new), old.as_ref()) => continue,
            Some(Value::Number(n)) => expr_text(&Value::Number(n.clone())),
            Some(Value::String(t)) => t.clone(),
            Some(_) => continue,
            None => {
                // Removed, a field the app's table lists is written straight
                // back, and any other one lets its binding go.
                if old.is_some() && feature_target_resolves(&edited, fid, field) {
                    notes.push(format!(
                        "{field} follows parameter {name}, which writes it back, param_remove {name} first to take it off"
                    ));
                }
                continue;
            }
        };
        // The field keeps its number until the recompute writes the new one,
        // since a string there is not a number the binding can resolve to.
        if !of_feature {
            write_target(&mut edited, target, old.as_ref().and_then(Value::as_f64).unwrap_or(f64::NAN));
        } else if let Some((o, (holder, key))) =
            old.zip(edited[0].as_object_mut().and_then(|f| field_holder_mut(f, field)))
        {
            holder.insert(key.to_owned(), o);
        }
        notes.push(format!("{field} follows parameter {name}, so {name} is now '{text}'"));
        rebound.push((name.clone(), field.to_owned(), text));
    }
    if let [Value::Object(f)] = &mut edited {
        *out = std::mem::take(f);
    }
    (rebound, notes)
}

fn same_value(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a.and_then(Value::as_f64), b.and_then(Value::as_f64)) {
        (Some(x), Some(y)) => x == y,
        _ => a == b,
    }
}

/// A feature whose type changes is checked as the new type straight away, since
/// a field the new type needs and does not have only fails at the next build.
fn check_new_type(fid: &str, was: &str, now: &str, f: &Map<String, Value>) -> Result<(), DocumentError> {
    let (missing, other) =
        if Feature::is_core_type(now) { core_missing_fields(f) } else { (documented_missing_fields(now, f), None) };
    if !missing.is_empty() {
        let list: Vec<String> = missing.iter().map(|k| format!("`{k}`")).collect();
        return err(format!(
            "{fid}: as a {now} it would be missing {}. Send the fields a {now} needs in the \
             same patch as the new `type` (a null removes a field the {was} had), or \
             feature_remove it and feature_add a {now} instead.",
            list.join(", ")
        ));
    }
    if let Some(why) = other {
        return err(format!("{fid}: as a {now} this feature is malformed: {why}"));
    }
    Ok(())
}

/// A missing required field, or a malformed shape for a documented plugin type, refused at `feature_add`
/// so it comes back on the call that caused it rather than one `build` later.
fn missing_fields_message(kind: &str, f: &Map<String, Value>) -> Option<String> {
    let (missing, other) =
        if Feature::is_core_type(kind) { core_missing_fields(f) } else { (documented_missing_fields(kind, f), None) };
    let label = f.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or(kind);
    match missing.as_slice() {
        [] => other.map(|why| format!("{label} is malformed: {why}")),
        [one] => Some(format!("{label} is missing the field \"{one}\"")),
        many => Some(format!(
            "{label} is missing the fields {}",
            many.iter().map(|k| format!("\"{k}\"")).collect::<Vec<_>>().join(", ")
        )),
    }
}

/// A mirror that names bodies writes its plane as `{name}`, which a build from
/// before targeted mirrors refuses instead of reflecting the active body.
fn canonical_mirror(f: &mut Map<String, Value>) {
    if f.get("type").and_then(Value::as_str) != Some("mirror") {
        return;
    }
    let names_bodies = f.get("bodies").and_then(Value::as_array).is_some_and(|b| !b.is_empty());
    if let (true, Some(Value::String(p))) = (names_bodies, f.get("plane")) {
        let named = json!({"name": p});
        f.insert("plane".into(), named);
    }
}

/// Fields a core feature does not read, those `pick` keeps: a build ignores them, so a misspelt `bodies`
/// would quietly act on the active body. Plugin features are their own business.
fn unread_fields_message(kind: &str, f: &Map<String, Value>, pick: impl Fn(&str) -> bool) -> Option<String> {
    if !Feature::is_core_type(kind) {
        return None;
    }
    let feature = serde_json::from_value::<Feature>(Value::Object(f.clone())).ok()?;
    let unread: Vec<String> =
        feature.unread_fields().into_iter().filter(|k| pick(k)).map(|k| format!("\"{k}\"")).collect();
    if unread.is_empty() {
        return None;
    }
    let known: Vec<String> = crate::schema::features()
        .get(kind)
        .and_then(|t| t.get("fields"))
        .and_then(Value::as_object)
        .map(|m| m.keys().map(|k| format!("\"{k}\"")).collect())
        .unwrap_or_default();
    let (what, it) = if unread.len() == 1 { ("field", "it") } else { ("fields", "them") };
    Some(format!(
        "a {kind} has no {what} {}, a build would ignore {it} rather than use {it}. Its fields are {}, \
         and any feature may carry \"activeWhen\" and \"name\". Call schema(\"{kind}\") for what each one means.",
        unread.join(", "),
        known.join(", ")
    ))
}

/// Every field serde says a core feature is missing, found by filling each in
/// with a stand-in until the next complaint is about something else.
fn core_missing_fields(f: &Map<String, Value>) -> (Vec<String>, Option<String>) {
    let stand_ins = || [json!(0), json!(""), json!([]), json!({}), json!([0, 0, 0]), json!("XY"), json!(false)];
    let complaint = |probe: &Map<String, Value>| match serde_json::from_value::<Feature>(Value::Object(probe.clone())) {
        Ok(Feature::Invalid(inv)) => Some(inv.error),
        Ok(_) => None,
        Err(e) => Some(e.to_string()),
    };
    let mut probe = f.clone();
    let mut missing: Vec<String> = Vec::new();
    let mut why = complaint(&probe);
    while let Some(key) = why.as_deref().and_then(missing_field) {
        if missing.contains(&key) {
            break;
        }
        missing.push(key.clone());
        why = None;
        for v in stand_ins() {
            probe.insert(key.clone(), v);
            let next = complaint(&probe);
            if next.as_deref().and_then(missing_field).is_some() || next.is_none() {
                why = next;
                break;
            }
        }
    }
    let other = if missing.is_empty() { why } else { None };
    (missing, other)
}

/// The field a serde complaint says is missing, if that is the complaint.
pub(crate) fn missing_field_of(error: &str) -> Option<String> {
    missing_field(error)
}

fn missing_field(error: &str) -> Option<String> {
    let rest = error.split("missing field `").nth(1)?;
    Some(rest[..rest.find('`')?].to_owned())
}

/// A plugin feature's fields the schema documents without `optional`.
fn documented_missing_fields(kind: &str, f: &Map<String, Value>) -> Vec<String> {
    let Some(fields) = crate::schema::features().get(kind).and_then(|t| t.get("fields")).and_then(Value::as_object)
    else {
        return Vec::new();
    };
    fields
        .iter()
        .filter(|(k, doc)| {
            *k != "see"
                && !doc.as_str().unwrap_or_default().starts_with("optional")
                && f.get(k.as_str()).map_or(true, Value::is_null)
        })
        .map(|(k, _)| k.clone())
        .collect()
}

/// Gives each `tracked` face selector without `extent` (or the older `center`) the extent its build
/// measured, which keeps its points where they are on the face from then on.
pub fn write_tracked_faces(doc: &mut Doc, tracked: &Map<String, Value>) {
    for f in features_mut(doc) {
        let extent =
            f.get("id").and_then(Value::as_str).and_then(|id| tracked.get(id)).and_then(|t| t.get("extent")).cloned();
        let Some(extent) = extent else {
            continue;
        };
        if let Some(face) = f.get_mut("face").and_then(Value::as_object_mut) {
            let bare = !face.contains_key("extent") && !face.contains_key("center");
            if face.get("by").and_then(Value::as_str) == Some("tracked") && bare {
                face.insert("extent".into(), extent);
            }
        }
    }
}

/// Also drops the model parameters bound to its fields that nothing else uses, as the app's recompute does;
/// left behind, they would take hold of the next feature given the same id.
pub fn remove_feature(doc: &mut Doc, fid: &str) -> Result<Value, DocumentError> {
    let Some((i, _)) = find_feature(doc, fid) else {
        return err(missing_feature(doc, fid));
    };
    let f = features_mut(doc).remove(i);
    recompute_parameters(doc);
    Ok(f)
}

/// A timeline position as an assistant may write it: 3, 3.0 or "3".
pub fn position(key: &str, given: &Value) -> Result<i64, DocumentError> {
    let whole = match given {
        Value::String(s) => s.trim().parse().ok(),
        v => v.as_i64().or_else(|| v.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i64)),
    };
    whole
        .ok_or_else(|| DocumentError(format!("`{key}` is a timeline position, a whole number, and {given} is not one")))
}

/// [`position`] where leaving it out is fine too.
pub fn position_in(entry: &Map<String, Value>, key: &str) -> Result<Option<i64>, DocumentError> {
    entry.get(key).filter(|v| !v.is_null()).map(|v| position(key, v)).transpose()
}

pub fn move_feature(doc: &mut Doc, fid: &str, to: i64) -> Result<Value, DocumentError> {
    let Some((i, _)) = find_feature(doc, fid) else {
        return err(missing_feature(doc, fid));
    };
    let feats = features_mut(doc);
    let f = feats.remove(i);
    let at = to.clamp(0, feats.len() as i64) as usize;
    feats.insert(at, f.clone());
    Ok(f)
}

fn missing_feature(doc: &Doc, fid: &str) -> String {
    let have: Vec<String> = feature_ids(doc).iter().map(|i| format!("'{i}'")).collect();
    format!("no feature '{fid}', have [{}]", have.join(", "))
}

/// Python's `{x!r}` of a JSON value, so a refusal reads the same on both servers.
fn py_repr(v: &Value) -> String {
    match v {
        Value::String(s) => format!("'{s}'"),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Null => "None".into(),
        other => other.to_string(),
    }
}

const PANEL_KEYS: &[&str] = &["control", "group", "hidden"];

fn param_defs_mut(doc: &mut Doc) -> &mut Map<String, Value> {
    doc.entry("paramDefs").or_insert_with(|| json!({})).as_object_mut().expect("paramDefs is an object")
}

pub(crate) fn replace_feature(doc: &mut Doc, i: usize, f: Value) {
    features_mut(doc)[i] = f;
}

/// Make a model parameter a plain one: what it drove is gone.
pub(crate) fn unbind_parameter(doc: &mut Doc, name: &str) {
    if let Some(Value::Object(d)) = param_defs_mut(doc).get_mut(name) {
        d.remove("target");
    }
}

pub fn param_defs(doc: &Doc) -> Map<String, Value> {
    doc.get("paramDefs").and_then(Value::as_object).cloned().unwrap_or_default()
}

/// Recomputes the whole table. `expr` is stored as written, since storing 12.5 where `hub_d/2` was meant
/// severs the link the moment hub_d changes.
/// A unit or comment left out keeps the one the parameter had, a new parameter is in mm.
pub fn set_parameter<'a>(
    doc: &mut Doc,
    name: &str,
    expr: &Value,
    unit: impl Into<Option<&'a str>>,
    comment: Option<&str>,
) -> Result<Value, DocumentError> {
    if !is_id(name) {
        return err(format!("bad parameter name '{name}'"));
    }
    if is_reserved_name(name) {
        return err(format!("'{name}' is a reserved name (a function, unit or constant)"));
    }
    let text = expr_text(expr);
    let was = doc.clone();
    let before = param_defs(doc).get(name).cloned();
    let kept = |key: &str| before.as_ref().and_then(|b| b.get(key)).and_then(Value::as_str);
    let mut def = Map::new();
    def.insert("expr".into(), json!(text));
    def.insert("value".into(), json!(0.0));
    def.insert("unit".into(), json!(unit.into().or_else(|| kept("unit")).unwrap_or("mm")));
    if let Some(c) = comment.or_else(|| kept("comment")).filter(|c| !c.is_empty()) {
        def.insert("comment".into(), json!(c));
    }
    // How the app's parameters panel edits and files this parameter, not the agent's to lose by redefining it.
    for key in PANEL_KEYS {
        if let Some(v) = before.as_ref().and_then(|b| b.get(*key)) {
            def.insert((*key).into(), v.clone());
        }
    }
    // Nor the field it drives: the app's `commitFieldExpr` changes a bound
    // parameter's expression and nothing else, so the field follows the new one.
    if let Some(t) = before.as_ref().and_then(|b| b.get("target")) {
        def.insert("target".into(), t.clone());
    }
    param_defs_mut(doc).insert(name.into(), Value::Object(def));
    let issues = recompute_parameters(doc);
    let refused = issues.get(name).filter(|w| *w != DANGLING).cloned().or_else(|| {
        let mut stuck = issues.iter().filter(|(k, _)| k.starts_with(&sketch_issue(""))).peekable();
        stuck.peek()?;
        // One that was stuck before is not this edit's doing.
        let known = recompute_parameters(&mut was.clone());
        stuck.find(|(k, _)| !known.contains_key(*k)).map(|(k, why)| format!("{k}: {why}"))
    });
    if let Some(why) = refused {
        // A refused edit that left a broken definition behind would break every LATER edit too.
        *doc = was;
        return err(format!("{name} = {}: {why}", py_repr(&json!(text))));
    }
    Ok(param_defs(doc).get(name).cloned().unwrap_or(Value::Null))
}

/// Python's `str(expr)`, so a whole number arriving as JSON prints `12`, not `12.0`.
fn expr_text(expr: &Value) -> String {
    match expr {
        Value::String(s) => s.clone(),
        Value::Number(n) => match n.as_f64() {
            Some(f) if f.fract() == 0.0 && f.abs() < 1e16 => format!("{}", f as i64),
            Some(f) => format!("{f}"),
            None => n.to_string(),
        },
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        other => other.to_string(),
    }
}

pub fn remove_parameter(doc: &mut Doc, name: &str) -> Result<(), DocumentError> {
    let defs = param_defs(doc);
    if !defs.contains_key(name) {
        let mut have: Vec<String> = defs.keys().map(|k| format!("'{k}'")).collect();
        have.sort();
        return err(format!("no parameter '{name}', have [{}]", have.join(", ")));
    }
    let mut users: Vec<String> = defs
        .iter()
        .filter(|(n, d)| n.as_str() != name && safe_refs(d.get("expr")).contains(&name.to_string()))
        .map(|(n, _)| n.clone())
        .collect();
    for u in feature_users_of_param(doc, name) {
        users.push(u);
    }
    let extras = doc.get("paramExtras").cloned().unwrap_or(Value::Null);
    for c in extras.get("checks").and_then(Value::as_array).into_iter().flatten() {
        if safe_refs(c.get("expr")).contains(&name.to_string()) {
            users.push(format!("check \"{}\"", c.get("message").and_then(Value::as_str).unwrap_or("None")));
        }
    }
    for cfg in extras.get("configurations").and_then(Value::as_array).into_iter().flatten() {
        let cfg_name = cfg.get("name").and_then(Value::as_str).unwrap_or("None");
        for (p, e) in cfg.get("values").and_then(Value::as_object).into_iter().flatten() {
            if p != name && safe_refs(Some(e)).contains(&name.to_string()) {
                users.push(format!("configuration {cfg_name} . {p}"));
            }
        }
    }
    if !users.is_empty() {
        users.sort();
        return err(format!("{name} is used by {}", users.join(", ")));
    }
    param_defs_mut(doc).remove(name);
    if let Some(cfgs) =
        doc.get_mut("paramExtras").and_then(|e| e.get_mut("configurations")).and_then(Value::as_array_mut)
    {
        for cfg in cfgs {
            if let Some(vals) = cfg.get_mut("values").and_then(Value::as_object_mut) {
                vals.remove(name);
            }
        }
    }
    recompute_parameters(doc);
    Ok(())
}

/// Mirrors the numeric-field detection of `validate`, so a field that is never a number
/// (an id, a body name that happens to match) is never taken for a usage.
fn feature_users_of_param(doc: &Doc, name: &str) -> Vec<String> {
    let mut users = Vec::new();
    for f in features(doc) {
        let Some(obj) = f.as_object() else { continue };
        let fid = str_field(f, "id").unwrap_or_default();
        let kind = str_field(f, "type").unwrap_or_default();
        for (k, v) in obj {
            if v.as_str().is_none() {
                continue;
            }
            if holds_text(kind, k) {
                continue;
            }
            if safe_refs(Some(v)).contains(name) {
                users.push(format!("{fid}.{k}"));
                break;
            }
        }
    }
    users
}

fn safe_refs(src: Option<&Value>) -> BTreeSet<String> {
    src.and_then(Value::as_str)
        .and_then(|s| parse_expr(s).ok())
        .map(|n| refs_of(&n).into_iter().collect())
        .unwrap_or_default()
}

/// Why a parameter that other parameters use keeps a target that has gone.
pub const DANGLING: &str = "its dimension or feature no longer exists";

/// The GC half of the app's `recompute`: a parameter bound to a field that no longer resolves is deleted,
/// or named when another parameter uses it. Sketch targets are left to the app, which solves sketches.
fn forget_dangling_bindings(doc: &mut Doc) -> Vec<String> {
    let defs = param_defs(doc);
    let used: BTreeSet<String> =
        defs.values().flat_map(|d| safe_refs(d.get("expr"))).filter(|r| defs.contains_key(r)).collect();
    let mut kept = Vec::new();
    for (name, d) in &defs {
        let Some((feature, field)) = fundacad_core::params::targets::feature_target(d) else {
            continue;
        };
        if fundacad_core::params::targets::feature_target_resolves(features(doc), feature, field) {
            continue;
        }
        if used.contains(name) {
            kept.push(name.clone());
        } else {
            param_defs_mut(doc).remove(name);
        }
    }
    kept
}

struct Table(BTreeMap<String, f64>);

impl fundacad_core::params::Scope for Table {
    fn get(&self, name: &str) -> Option<f64> {
        self.0.get(name).copied()
    }
}

/// Evaluates in dependency order, writes bound fields and the cache, and returns {name: why} for failures.
/// Iterative rather than a topological sort, so what is left unresolved IS the cycle, every member named.
/// A broken definition keeps its last good value, as in the frontend, so a mid edit state keeps its geometry.
pub fn recompute_parameters(doc: &mut Doc) -> BTreeMap<String, String> {
    let dangling = forget_dangling_bindings(doc);
    let defs = param_defs(doc);
    let mut issues: BTreeMap<String, String> = BTreeMap::new();
    let mut nodes: BTreeMap<String, Option<Expr>> = BTreeMap::new();
    for (name, d) in &defs {
        let src = d.get("expr").and_then(Value::as_str).unwrap_or("");
        match parse_expr(src) {
            Ok(node) => {
                nodes.insert(name.clone(), Some(node));
            }
            Err(e) => {
                nodes.insert(name.clone(), None);
                issues.insert(name.clone(), e.message);
            }
        }
    }

    let mut cache = Table(BTreeMap::new());
    let mut values: BTreeMap<String, f64> = BTreeMap::new();
    let mut pending: BTreeSet<String> = nodes.iter().filter(|(_, n)| n.is_some()).map(|(k, _)| k.clone()).collect();

    while !pending.is_empty() {
        let mut progressed = false;
        for name in pending.iter().cloned().collect::<Vec<_>>() {
            let node = nodes[&name].as_ref().expect("pending nodes parsed");
            if !refs_of(node)
                .iter()
                .all(|r| cache.0.contains_key(r) || fundacad_core::params::parse::constant(r).is_some())
            {
                continue;
            }
            match eval_node(node, &cache) {
                Err(e) => {
                    issues.insert(name.clone(), e.message);
                }
                Ok(v) if v.is_nan() || v.is_infinite() => {
                    issues.insert(name.clone(), "does not evaluate to a finite number".into());
                }
                Ok(v) => {
                    cache.0.insert(name.clone(), v);
                    values.insert(name.clone(), v);
                }
            }
            pending.remove(&name);
            progressed = true;
            break;
        }
        if !progressed {
            for name in &pending {
                let node = nodes[name].as_ref().expect("pending nodes parsed");
                let unknown: BTreeSet<String> = refs_of(node)
                    .into_iter()
                    .filter(|r| !defs.contains_key(r) && fundacad_core::params::parse::constant(r).is_none())
                    .collect();
                issues.insert(
                    name.clone(),
                    if unknown.is_empty() {
                        "is part of a reference cycle".into()
                    } else {
                        format!("unknown parameter {}", unknown.into_iter().collect::<Vec<_>>().join(", "))
                    },
                );
            }
            break;
        }
    }

    // Broken definitions keep their last value, so the cache the engine reads
    // is always complete.
    let mut cached: BTreeMap<String, f64> = cache.0;
    for (name, d) in &defs {
        cached.entry(name.clone()).or_insert_with(|| d.get("value").and_then(Value::as_f64).unwrap_or(0.0));
    }

    {
        let defs_mut = param_defs_mut(doc);
        for (name, v) in &values {
            if let Some(d) = defs_mut.get_mut(name).and_then(Value::as_object_mut) {
                d.insert("value".into(), json!(v));
            }
        }
    }
    for name in dangling {
        issues.entry(name).or_insert_with(|| DANGLING.into());
    }
    let mut table = Map::new();
    for (k, v) in &cached {
        table.insert(k.clone(), json!(v));
    }
    doc.insert("parameters".into(), Value::Object(table));
    issues.extend(write_bound_fields(doc));
    issues
}

/// A field the app has bound moves only by this write; without it a parameter edit or an interference sweep
/// rebuilds the pose the app last saved. A sketch is solved again, and one that cannot take its new dimensions stays
/// as it was, named in the reply as `sketch <id>`, which no parameter can be called.
fn write_bound_fields(doc: &mut Doc) -> BTreeMap<String, String> {
    use fundacad_core::params::targets::{read_target, write_target};
    let mut issues = BTreeMap::new();
    let defs = param_defs(doc);
    let params = doc.get("parameters").cloned().unwrap_or_default();
    let Some(features) = doc.get_mut("features").and_then(Value::as_array_mut) else {
        return issues;
    };
    let mut before: BTreeMap<usize, Value> = BTreeMap::new();
    for d in defs.values() {
        let (Some(target), Some(value)) = (d.get("target"), d.get("value").and_then(Value::as_f64)) else {
            continue;
        };
        let sketch = target.get("sketch").and_then(Value::as_str);
        let moves = || read_target(features, target).is_some_and(|now| now.as_f64() != Some(value));
        if let Some(at) = sketch.and_then(|id| features.iter().position(|f| str_field(f, "id") == Some(id))) {
            if !before.contains_key(&at) && moves() {
                before.insert(at, features[at].clone());
            }
        }
        write_target(features, target, value);
    }
    for (at, was) in before {
        let sketch = &mut features[at];
        if *sketch == was {
            continue;
        }
        if let Err(why) = fundacad_sketch::feature::solve(sketch, &params) {
            issues.insert(sketch_issue(str_field(&was, "id").unwrap_or_default()), why);
            *sketch = was;
        }
    }
    issues
}

fn sketch_issue(id: &str) -> String {
    format!("sketch {id}")
}

/// What a path may name: the curves of a sketch or a curve in space.
const PATH: &str = "sketch or curve";

/// A feature field naming another feature, and what it must name, "" for any type.
const REFERENCE_FIELDS: &[(&str, &[(&str, &str)])] = &[
    ("extrude", &[("sketch", "sketch")]),
    ("revolve", &[("sketch", "sketch")]),
    ("sweep", &[("profile", "sketch"), ("path", PATH)]),
    ("pipe", &[("path", PATH)]),
    ("rib", &[("sketch", "sketch")]),
    ("loft", &[("sketches", "sketch")]),
    ("split", &[("cutters", "sketch")]),
    ("patternLinear", &[("features", "")]),
    ("patternCircular", &[("features", "")]),
    ("patternPath", &[("path", PATH), ("features", "")]),
    ("patternRect", &[("features", "")]),
];

/// Fields that hold a string which is never a number: an id, a mode, a hash.
const NOT_NUMERIC: &[&str] = &[
    "id",
    "type",
    "name",
    "operation",
    "sketch",
    "profile",
    "path",
    "body",
    "target",
    "keep",
    "axis",
    "text",
    "planeId",
    "plane",
    "format",
    "geom",
    "source",
    "moving",
    "mode",
    "color",
    "continuity",
    "sizeType",
    "chamferType",
    "datum",
    "brep",
    "plugin",
    "stamp",
    "holeType",
    "standard",
    "size",
    "fit",
    "extent",
    "direction",
];

/// Text that is never a parameter name: an id, a mode, a plugin's text option (`roof: "pointed"`).
/// The schema decides per type by whether the field's doc says `Num` (`size` is "M3" on a hole and mm
/// on an elephantFootChamfer); only an undocumented field falls back to `NOT_NUMERIC`.
fn holds_text(kind: &str, field: &str) -> bool {
    match crate::schema::features()
        .get(kind)
        .and_then(|t| t.get("fields"))
        .and_then(|f| f.get(field))
        .and_then(Value::as_str)
    {
        Some(doc) => !doc.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == "Num"),
        None => NOT_NUMERIC.contains(&field),
    }
}

/// Not a gate: a caller may still build, but each entry is a rebuild error that would otherwise
/// arrive later with less context.
pub fn validate(doc: &mut Doc) -> Vec<String> {
    let mut problems = Vec::new();
    // Before the snapshot, since it writes bound fields: the checks below read
    // the fields as the build will.
    let param_issues = recompute_parameters(doc);
    let feats: Vec<Value> = features(doc).to_vec();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut by_id: BTreeMap<String, usize> = BTreeMap::new();
    for (i, f) in feats.iter().enumerate() {
        let fid = str_field(f, "id").unwrap_or_default();
        if fid.is_empty() {
            problems.push(format!("feature #{i} ({}) has no id", json_or_none(f.get("type"))));
            continue;
        }
        if seen.contains(fid) {
            problems.push(format!("duplicate feature id '{fid}'"));
        }
        seen.insert(fid.into());
        by_id.insert(fid.into(), i);
        if str_field(f, "type").unwrap_or_default().is_empty() {
            problems.push(format!("feature '{fid}' has no type"));
        }
    }

    for (i, f) in feats.iter().enumerate() {
        let kind = str_field(f, "type").unwrap_or_default();
        let Some((_, fields)) = REFERENCE_FIELDS.iter().find(|(k, _)| *k == kind) else {
            continue;
        };
        for (field, want) in *fields {
            let Some(val) = f.get(*field).filter(|v| !v.is_null()) else {
                continue;
            };
            let refs: Vec<&Value> = match val.as_array() {
                Some(list) => list.iter().collect(),
                None => vec![val],
            };
            for r in refs {
                let name = match r {
                    Value::Object(o) => o.get("sketch").and_then(Value::as_str),
                    Value::String(s) => Some(s.as_str()),
                    _ => None,
                };
                let Some(name) = name else { continue };
                let fid = str_field(f, "id").unwrap_or_default();
                match by_id.get(name) {
                    None => problems.push(format!("{fid}: {field} names '{name}', which is not in the document")),
                    Some(&j) if j > i => problems.push(format!(
                        "{fid}: {field} names '{name}', which comes AFTER it in the timeline \
                         (a feature can only use what is above it)"
                    )),
                    Some(&j) => {
                        let got = str_field(&feats[j], "type").unwrap_or_default();
                        let fits = if *want == PATH { ["sketch", "curve"].contains(&got) } else { got == *want };
                        if !want.is_empty() && !fits {
                            problems.push(format!("{fid}: {field} names '{name}', which is a {got} and not a {want}"));
                        }
                    }
                }
            }
        }
    }

    // A circular pattern's axis is X, Y, Z, a line, or {datum} naming a datum
    // axis. Never a bare id, which a build from before datum axes reads as Z.
    for (i, f) in feats.iter().enumerate() {
        if str_field(f, "type") != Some("patternCircular") {
            continue;
        }
        let fid = str_field(f, "id").unwrap_or_default();
        let axis = f.get("axis");
        if let Some(name) = axis.and_then(Value::as_str) {
            if f.get("axisRef").is_some_and(|r| !r.is_null()) {
                problems.push(format!(
                    "{fid}: with axisRef, axis must be the line it resolves to, {{\"origin\": [x, y, z], \"dir\": [x, y, z]}}, not '{name}'"
                ));
            } else if !["X", "Y", "Z"].contains(&name) {
                problems.push(format!(
                    "{fid}: axis '{name}' is not X, Y or Z; a datum axis is {{\"datum\": \"{name}\"}}, a placed line {{\"origin\": [x, y, z], \"dir\": [x, y, z]}}"
                ));
            }
            continue;
        }
        let Some(name) = axis.and_then(|a| a.get("datum")).and_then(Value::as_str) else {
            continue;
        };
        match by_id.get(name) {
            None => problems.push(format!(
                "{fid}: axis {{\"datum\": \"{name}\"}} names no datumAxis in the document"
            )),
            Some(&j) if j > i => problems.push(format!(
                "{fid}: axis names '{name}', which comes AFTER it in the timeline (a feature can only use what is above it)"
            )),
            Some(&j) => {
                let got = str_field(&feats[j], "type").unwrap_or_default();
                if got != "datumAxis" {
                    problems.push(format!("{fid}: axis names '{name}', which is a {got} and not a datumAxis"));
                }
            }
        }
    }

    // A revolve's axis is X, Y, Z or a line. The build reads any other name as
    // Z, so a datum axis id there spins about the wrong axis without a word.
    for f in &feats {
        if str_field(f, "type") != Some("revolve") {
            continue;
        }
        if let Some(name) = f.get("axis").and_then(Value::as_str).filter(|a| !["X", "Y", "Z"].contains(a)) {
            let fid = str_field(f, "id").unwrap_or_default();
            problems.push(format!(
                "{fid}: axis '{name}' is not X, Y or Z, and a revolve reads any other name as Z. Give the line itself, {{\"origin\": [x, y, z], \"dir\": [x, y, z]}}"
            ));
        }
    }

    for (name, why) in param_issues {
        let what = if name.starts_with(&sketch_issue("")) { "" } else { "parameter " };
        problems.push(format!("{what}{name}: {why}"));
    }
    problems.extend(press_pull_label_problems(doc, &feats));

    // A string in a numeric field must name a parameter, or the engine refuses it
    // as a red feature with no clue which field.
    let params: BTreeSet<String> =
        doc.get("parameters").and_then(Value::as_object).map(|p| p.keys().cloned().collect()).unwrap_or_default();
    for f in &feats {
        let fid = str_field(f, "id").unwrap_or_default();
        let Some(obj) = f.as_object() else { continue };
        let kind = str_field(f, "type").unwrap_or_default();
        for (k, v) in obj {
            let Some(text) = v.as_str() else { continue };
            // An import's `geom` (a blob hash) and `source` (its file) are never numbers;
            // without this every import reports problems on a document that builds.
            if holds_text(kind, k) || params.contains(text) {
                continue;
            }
            // An EXPRESSION in a field gets its own message, since it looks like it should work: the app evaluates
            // expressions in the parameter table, and the engine resolves only a bare NAME.
            let refs: BTreeSet<String> =
                parse_expr(text).ok().map(|n| refs_of(&n).into_iter().collect()).unwrap_or_default();
            if !refs.is_empty() && refs.iter().all(|r| params.contains(r)) {
                problems.push(format!(
                    "{fid}: {k} is the expression '{text}'. A field takes a number or a \
                     parameter NAME, never an expression, define a parameter for it \
                     (param_set) and put its name in {k}."
                ));
            } else {
                let known = if params.is_empty() {
                    "none".to_string()
                } else {
                    format!("[{}]", params.iter().map(|p| format!("'{p}'")).collect::<Vec<_>>().join(", "))
                };
                problems.push(format!(
                    "{fid}: {k} is the string '{text}', which is not a parameter, known \
                     parameters are {known}"
                ));
            }
        }
    }
    problems
}

/// A press-pull's `operation` is only a label for the sign of `distance`, so one
/// that disagrees with the sign reads as a request the build never acts on.
fn press_pull_label_problems(doc: &Doc, feats: &[Value]) -> Vec<String> {
    let params = doc.get("parameters").and_then(Value::as_object);
    let mut problems = Vec::new();
    for f in feats {
        if str_field(f, "type") != Some("press-pull") {
            continue;
        }
        let Some(op) = str_field(f, "operation") else { continue };
        let dist = match f.get("distance") {
            Some(Value::String(name)) => params.and_then(|p| p.get(name)).and_then(Value::as_f64),
            Some(v) => v.as_f64(),
            None => None,
        };
        let Some(d) = dist.filter(|d| *d != 0.0) else { continue };
        let signed = if d > 0.0 { "join" } else { "cut" };
        if op != signed {
            let fid = str_field(f, "id").unwrap_or_default();
            problems.push(format!(
                "{fid}: operation is '{op}' but distance {d} makes this push a {signed}. On a \
                 press-pull `operation` is only a label for the sign of `distance`: flip the \
                 sign, or set `mode` to '{op}' to sweep the face into a prism and combine it that way"
            ));
        }
    }
    problems
}

fn json_or_none(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => "None".into(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    }
}
