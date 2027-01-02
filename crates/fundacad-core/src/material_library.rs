//! The materials that ship with the app, and how a document that holds the set of an earlier release takes them up.

use std::collections::HashSet;
use std::sync::OnceLock;

use serde_json::{json, Map, Value};

type Doc = Map<String, Value>;

const LIBRARY_KEY: &str = "materials";
const ASSIGN_KEY: &str = "bodyMaterial";
const FACE_KEY: &str = "faceMaterials";

/// Which release's set a stored library was grown to, so a shipped material the user deleted stays deleted.
pub const SET_KEY: &str = "materialsSet";
pub const SET: u64 = 5;

/// How many of [`retired`] the sets 1 to 4 had. The first is FundaCAD 1's, which wrote no mark.
pub const RETIRED_LENS: [usize; 4] = [22, 33, 36, 60];
/// The British names of files older than the American ones.
const OLD_NAMES: [(&str, &str); 3] =
    [("m-aluminium", "Aluminium"), ("m-aluminium-brushed", "Aluminium, brushed"), ("m-felt", "Felt, grey")];

fn rows(text: &str) -> Vec<Value> {
    let mut file: Value = serde_json::from_str(text).expect("a set of materials is JSON");
    serde_json::from_value(file["materials"].take()).expect("a set of materials is a list")
}

/// Written by tools/materials/build.py.
pub fn shipped() -> &'static [Value] {
    static SET: OnceLock<Vec<Value>> = OnceLock::new();
    SET.get_or_init(|| {
        let mut set = rows(include_str!("../assets/materials/shipped.fmat"));
        let filaments = rows(include_str!("../../../plugins/filaments.fmat"));
        let at = set.iter().position(|m| m["group"] == "print").expect("the sintered parts");
        set.splice(at..at, filaments);
        set
    })
}

/// The materials of the sets before this one, which older documents wear and mix by their ids.
pub fn retired() -> &'static [Value] {
    static SET: OnceLock<Vec<Value>> = OnceLock::new();
    SET.get_or_init(|| rows(include_str!("../assets/materials/retired.json")))
}

/// The clear materials as the MCP server of FundaCAD 1 wrote them into its starter set.
fn first_glasses() -> &'static [Value] {
    static SET: OnceLock<Vec<Value>> = OnceLock::new();
    SET.get_or_init(|| {
        serde_json::from_value(json!([
            {"id":"m-glass","name":"Glass","color":"#cfe4ee","metalness":0,"roughness":0.05,"opacity":0.25},
            {"id":"m-glass-frosted","name":"Glass, frosted","color":"#e6eef2","metalness":0,"roughness":0.5,"opacity":0.3},
            {"id":"m-glass-tinted","name":"Glass, tinted","color":"#d8efe6","metalness":0,"roughness":0.05,"opacity":0.2,
             "attenuationColor":"#2a8f6a","attenuationDistance":20},
            {"id":"m-diamond","name":"Diamond","color":"#f4f8fb","metalness":0,"roughness":0,"opacity":0.1,"ior":2.42,
             "dispersion":5},
            {"id":"m-acrylic","name":"Acrylic, clear","color":"#dfeaf0","metalness":0,"roughness":0.15,"opacity":0.45}
        ]))
        .expect("a list")
    })
}

fn id_of(m: &Value) -> Option<&str> {
    m.get("id").and_then(Value::as_str)
}

pub fn built_in(id: &str) -> Option<&'static Value> {
    shipped().iter().chain(retired()).find(|m| id_of(m) == Some(id))
}

/// Whether `m` is a retired material as it came, which sets 1 and 2 had without their graphs.
fn untouched(m: &Value) -> bool {
    let Some(old) = retired().iter().find(|r| id_of(r) == id_of(m)) else { return false };
    if m == old || first_glasses().contains(m) {
        return true;
    }
    let mut old = old.clone();
    if m.get("surfaceGraph").is_none() {
        old.as_object_mut().expect("a material is an object").remove("surfaceGraph");
    }
    if let Some((_, name)) = OLD_NAMES.iter().find(|(id, _)| id_of(m) == Some(id)) {
        if m.get("name") == Some(&json!(name)) {
            old["name"] = json!(name);
        }
    }
    *m == old
}

/// The materials a body or a face wears.
fn worn(doc: &Doc) -> HashSet<&str> {
    let of = |key: &str| doc.get(key).and_then(Value::as_object).into_iter().flat_map(|m| m.values());
    of(ASSIGN_KEY).chain(of(FACE_KEY)).filter_map(Value::as_str).collect()
}

/// The library `doc` offers.
pub fn of(doc: Option<&Doc>) -> Vec<Value> {
    rows_of(doc).into_iter().cloned().collect()
}

/// [`of`] without copying the materials.
pub fn rows_of(doc: Option<&Doc>) -> Vec<&Value> {
    let Some(doc) = doc else { return shipped().iter().collect() };
    let held = doc.get(LIBRARY_KEY).and_then(Value::as_array).into_iter().flatten();
    let mut list: Vec<&Value> = held.filter(|m| id_of(m).is_some()).collect();
    if list.is_empty() {
        let worn = worn(doc);
        let old = retired().iter().filter(|m| id_of(m).is_some_and(|id| worn.contains(id)));
        return shipped().iter().chain(old).collect();
    }
    let set = doc.get(SET_KEY).and_then(Value::as_u64).unwrap_or(1).max(1);
    if set < SET && stands_for_its_set(&list, set as usize) {
        let worn = worn(doc);
        list.retain(|m| id_of(m).is_some_and(|id| worn.contains(id)) || !untouched(m));
        let has: HashSet<&str> = list.iter().filter_map(|m| id_of(m)).collect();
        list.extend(shipped().iter().filter(|s| id_of(s).is_some_and(|id| !has.contains(id))));
    }
    list
}

/// Whether a stored library is the whole set of its time with a few edits, not a selection someone made.
fn stands_for_its_set(list: &[&Value], set: usize) -> bool {
    let had = &retired()[..RETIRED_LENS[set - 1]];
    let ids: HashSet<&str> = list.iter().filter_map(|m| id_of(m)).collect();
    let holds = had.iter().filter(|r| id_of(r).is_some_and(|id| ids.contains(id))).count();
    holds * 2 > had.len()
}
