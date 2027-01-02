//! Stable body ids. The document's `bodyIds` map remembers each id against the feature and index that made it, so
//! disabling, failing or reordering a feature leaves other ids alone. Without the map, bodies number by position.

use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;
use serde_json::Value;

/// `n` for `bodyN`, 0 for anything else.
pub fn number(bid: &str) -> u64 {
    bid.strip_prefix("body")
        .filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|d| d.parse().ok())
        .unwrap_or(0)
}

/// One assignment: the key, the id a join asked to inherit, the id given, the body a split took this one out of, and
/// for a body made from another one its `BodyIds::slot`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub key: String,
    pub inherit: Option<String>,
    pub id: String,
    pub part_of: Option<String>,
    pub slot: Option<String>,
}

#[derive(Debug, Clone)]
pub struct BodyIds {
    recorded: Option<IndexMap<String, String>>,
    /// The features `recorded` holds slots of.
    slotted: HashSet<String>,
    floor: u64,
    events: Vec<Event>,
    taken: HashSet<String>,
    top: u64,
    feature: String,
    made: usize,
    per_source: HashMap<String, usize>,
    keys: HashSet<String>,
}

impl BodyIds {
    /// `recorded` is the document's `bodyIds`, `None` for a document without one.
    pub fn new(recorded: Option<IndexMap<String, String>>) -> Self {
        let floor = recorded.iter().flat_map(|m| m.values()).map(|v| number(v)).max().unwrap_or(0);
        let slots = recorded.iter().flat_map(|m| m.keys()).filter(|k| is_slot(k));
        let slotted = slots.filter_map(|k| maker(k)).map(str::to_owned).collect();
        BodyIds {
            recorded,
            slotted,
            floor,
            events: Vec::new(),
            taken: HashSet::new(),
            top: 0,
            feature: String::new(),
            made: 0,
            per_source: HashMap::new(),
            keys: HashSet::new(),
        }
    }

    pub fn start_feature(&mut self, feature_id: &str) {
        feature_id.clone_into(&mut self.feature);
        self.made = 0;
        self.per_source.clear();
    }

    /// The key of the feature's next body: its assembly node ref when it has
    /// one, else `<featureId>:<n>`, suffixed with `#` when already used.
    pub fn key(&mut self, node_ref: Option<&str>) -> String {
        let mut key = match node_ref {
            Some(r) if !r.is_empty() => r.to_owned(),
            _ => format!("{}:{}", self.feature, self.made),
        };
        if self.keys.contains(&key) {
            key = format!("{}:{}#", self.feature, self.made);
        }
        self.made += 1;
        self.keys.insert(key.clone());
        key
    }

    /// The key of the feature's next body made from `source`, `<featureId>:<n>@<source>`. It outlives the order the
    /// sources are named in and the loss of one, which move the plain key onto another source's body.
    pub fn slot(&mut self, source: &str) -> String {
        let n = self.per_source.entry(source.to_owned()).or_default();
        let slot = format!("{}:{n}@{source}", self.feature);
        *n += 1;
        slot
    }

    pub fn has_slots(&self) -> bool {
        self.slotted.contains(&self.feature)
    }

    /// The id for `key`. A join passes the id of the body it merges into as
    /// `inherit` and keeps it, unless the map recorded a different id for it.
    pub fn assign(&mut self, key: &str, inherit: Option<&str>) -> String {
        self.assign_slot(key, None, inherit)
    }

    /// The id for a body made from another one. Its slot decides, the plain key only in a map from before slots.
    pub fn assign_slot(&mut self, key: &str, slot: Option<&str>, inherit: Option<&str>) -> String {
        let inherit = inherit.filter(|i| !i.is_empty());
        let known = slot.filter(|s| maker(s).is_some_and(|f| self.slotted.contains(f))).unwrap_or(key);
        let chosen = self.recorded.as_ref().and_then(|rec| match (inherit, rec.get(known)) {
            (Some(i), None) => Some(i.to_owned()),
            (Some(i), Some(r)) if r == i => Some(i.to_owned()),
            (_, Some(r)) if !r.is_empty() && !self.taken.contains(r) => Some(r.clone()),
            _ => None,
        });
        let id = chosen.unwrap_or_else(|| format!("body{}", self.top.max(self.floor) + 1));
        self.top = self.top.max(number(&id));
        self.taken.insert(id.clone());
        self.keys.insert(key.to_owned());
        self.keys.extend(slot.map(str::to_owned));
        let inherit = inherit.map(str::to_owned);
        self.events.push(Event {
            key: key.to_owned(),
            inherit,
            id: id.clone(),
            part_of: None,
            slot: slot.map(str::to_owned),
        });
        id
    }

    /// Notes that the body last given an id was split off `body`.
    pub fn part_of(&mut self, body: &str) {
        if let Some(e) = self.events.last_mut() {
            e.part_of = Some(body.to_owned());
        }
    }

    /// Each body a split made and the body it was part of, in the order they were made.
    pub fn parts(&self) -> IndexMap<String, String> {
        self.events.iter().filter_map(|e| Some((e.id.clone(), e.part_of.clone()?))).collect()
    }

    pub fn mark(&self) -> usize {
        self.events.len()
    }

    pub fn events(&self) -> &[Event] {
        &self.events
    }

    /// Replays a cached prefix under this document's map. False when the map
    /// would now number that prefix differently, so the cache cannot be used.
    pub fn restore(&mut self, events: &[Event]) -> bool {
        events.iter().all(|e| {
            let same = self.assign_slot(&e.key, e.slot.as_deref(), e.inherit.as_deref()) == e.id;
            if let Some(body) = &e.part_of {
                self.part_of(body);
            }
            same
        })
    }

    pub fn resulting_map(&self) -> IndexMap<String, String> {
        let mut out = self.recorded.clone().unwrap_or_default();
        for e in &self.events {
            out.insert(e.key.clone(), e.id.clone());
            if let Some(slot) = &e.slot {
                out.insert(slot.clone(), e.id.clone());
            }
        }
        out
    }
}

fn join_targets(f: &Value) -> Option<&Value> {
    (f.get("operation").and_then(Value::as_str) == Some("join")).then(|| f.get("targets").unwrap_or(&Value::Null))
}

/// Whether `key` is one `BodyIds::key` gave a body of `feature_id`.
pub fn is_feature_key(key: &str, feature_id: &str) -> bool {
    key.strip_prefix(feature_id)
        .and_then(|rest| rest.strip_prefix(':'))
        .map(|n| n.split_once('@').map_or(n, |(n, _)| n).trim_end_matches('#'))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Whether an edit from `before` (None for a new feature) to `after` leaves the map's record of `after` stale: it
/// now joins targets it did not join before. `assign` prefers a join's own record over the id it inherits, so a
/// former new body turned join would keep its old id instead of its target's unless the record goes with the edit.
pub fn join_went_stale(before: Option<&Value>, after: &Value) -> bool {
    match join_targets(after) {
        Some(now) => before.and_then(join_targets) != Some(now),
        None => false,
    }
}

/// Gives a document handed over whole, not opened from a file, an empty `bodyIds` map when it has none, true when
/// it did. Without one it numbers like a file saved before the map existed, where a join took a fresh id.
pub fn ensure_map(doc: &mut serde_json::Map<String, Value>) -> bool {
    if doc.get("bodyIds").is_some_and(Value::is_object) {
        return false;
    }
    doc.insert("bodyIds".into(), Value::Object(serde_json::Map::new()));
    true
}

/// Settles how a document read from a file numbers its bodies when it has no `bodyIds`. Every app that wrote
/// version 10 wrote the map too, so there a script left it out and the document numbers as a new one. An older
/// one gets a null, which keeps a save before its first build from reading as the former.
pub fn settle_opened(doc: &mut serde_json::Map<String, Value>) {
    if doc.contains_key("bodyIds") {
        return;
    }
    let scripted = crate::migrate::version_of(doc) >= 10;
    doc.insert("bodyIds".into(), if scripted { Value::Object(serde_json::Map::new()) } else { Value::Null });
}

/// Drops every record of `feature_id` from a `bodyIds` map, true when any went.
pub fn forget_feature(map: &mut serde_json::Map<String, Value>, feature_id: &str) -> bool {
    let n = map.len();
    map.retain(|k, _| !is_feature_key(k, feature_id));
    map.len() != n
}

fn is_slot(key: &str) -> bool {
    key.rsplit_once(':')
        .and_then(|(_, n)| n.split_once('@'))
        .is_some_and(|(n, source)| !source.is_empty() && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The feature a `bodyIds` key belongs to, `<id>:<n>` or `<id>/<node>` for a part of an imported assembly.
pub fn maker(key: &str) -> Option<&str> {
    key.split_once('/').or_else(|| key.rsplit_once(':')).map(|(f, _)| f)
}

/// Whether two documents differ in nothing but the map, which builds write and no person edits.
pub fn same_but_map(a: &serde_json::Map<String, Value>, b: &serde_json::Map<String, Value>) -> bool {
    let n = |d: &serde_json::Map<String, Value>| d.len() - usize::from(d.contains_key("bodyIds"));
    n(a) == n(b) && a.iter().all(|(k, v)| k == "bodyIds" || b.get(k) == Some(v))
}

fn by_id(features: &[Value]) -> HashMap<&str, &Value> {
    features.iter().filter_map(|f| Some((f.get("id")?.as_str()?, f))).collect()
}

fn features(doc: &serde_json::Map<String, Value>) -> &[Value] {
    doc.get("features").and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// Takes `known`, the map a build of the features `then` answered, into `doc`, which may have been edited since.
/// Records of a feature that is gone or joins other targets now stay as `doc` has them.
pub fn learn(doc: &mut serde_json::Map<String, Value>, known: &serde_json::Map<String, Value>, then: &[Value]) {
    // A partial map switches a legacy document to join inheritance before its later bodies have ids.
    if !doc.get("bodyIds").is_some_and(Value::is_object) && then != features(doc) {
        return;
    }
    take(doc, known, then, true);
}

fn take(
    doc: &mut serde_json::Map<String, Value>,
    known: &serde_json::Map<String, Value>,
    then: &[Value],
    replace: bool,
) {
    let then = by_id(then);
    let alike: HashSet<&str> = by_id(features(doc))
        .into_iter()
        .filter(|(id, now)| then.get(id).is_some_and(|was| join_targets(was) == join_targets(now)))
        .map(|(id, _)| id)
        .collect();
    let held = doc.get("bodyIds").and_then(Value::as_object);
    let news: Vec<(String, Value)> = known
        .iter()
        .filter(|(k, _)| maker(k).is_some_and(|f| alike.contains(f)))
        .filter(|(k, v)| match held.and_then(|h| h.get(*k)) {
            Some(own) => replace && own != *v,
            None => true,
        })
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if news.is_empty() {
        return;
    }
    ensure_map(doc);
    if let Some(map) = doc.get_mut("bodyIds").and_then(Value::as_object_mut) {
        map.extend(news);
    }
}

/// Settles the map after an edit from `before`. A document put back whole brings an older map along, so what was
/// learned since is added to it, and a feature that joins other targets now loses the record it had before.
pub fn settle_edit(before: &serde_json::Map<String, Value>, doc: &mut serde_json::Map<String, Value>) {
    let Some(known) = before.get("bodyIds").and_then(Value::as_object) else { return };
    // An older document that was put in place numbers by place, see `settle_opened`.
    if doc.get("bodyIds").is_some_and(Value::is_null) {
        return;
    }
    let was = by_id(features(before));
    let stale: HashSet<String> = by_id(features(doc))
        .into_iter()
        .filter(|(id, now)| join_went_stale(was.get(id).copied(), now))
        .map(|(id, _)| id.to_owned())
        .collect();
    if let Some(map) = doc.get_mut("bodyIds").and_then(Value::as_object_mut).filter(|_| !stale.is_empty()) {
        map.retain(|k, v| known.get(k) != Some(v) || !stale.iter().any(|f| is_feature_key(k, f)));
    }
    take(doc, known, features(before), false);
}
