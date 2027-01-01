//! The materials of an imported mesh file, from the engine's reply into the document's library and onto the faces
//! that wear them, each picture laid by the mesh's own texture coordinates.

#[cfg(test)]
#[path = "import_looks_tests.rs"]
mod tests;

use std::collections::{HashMap, HashSet};
use std::f64::consts::{PI, TAU};

use serde_json::{json, Map, Value};

use super::import_colors::{drop_faces, object};
use super::material::{self, as_hex, Doc};
use super::material_groups::GROUP_KEY;
use super::shader_graph::GRAPH_KEY;

/// What a file's bodies wear: `worn` names a material for every face of every body in the order they were made.
#[derive(Clone, Debug, PartialEq)]
pub struct Looks {
    materials: Vec<Map<String, Value>>,
    worn: Vec<Vec<Option<usize>>>,
}

/// The nodes of one material's graph on their way.
#[derive(Default)]
struct Nodes {
    list: Vec<Value>,
    into: Map<String, Value>,
}

impl Nodes {
    fn add(&mut self, kind: &str, params: Value, links: Value) -> String {
        let id = format!("n{}", self.list.len() + 1);
        self.list.push(json!({"id": id, "type": kind, "params": params, "in": links}));
        id
    }

    fn feed(&mut self, input: &str, from: String) {
        self.into.insert(input.into(), json!(from));
    }

    fn picture(&mut self, row: &Value, use_as: &str) -> String {
        let pair = |key: &str, i: usize, other: f64| row[key][i].as_f64().unwrap_or(other);
        let repeat = row["repeat"].as_str().unwrap_or("tile");
        // A whole repeat more or less changes nothing, and a mirrored picture starts over after two.
        let shift = |v: f64| match repeat {
            "tile" => v - v.round(),
            "mirror" => v - 2.0 * (v / 2.0).round(),
            _ => v,
        };
        let turn = row["turn"].as_f64().unwrap_or(0.0);
        let all = [
            ("turn", turn - TAU * ((turn + PI) / TAU).floor(), 0.0),
            ("tilesX", pair("scale", 0, 1.0), 1.0),
            ("tilesY", pair("scale", 1, 1.0), 1.0),
            ("shiftX", shift(pair("offset", 0, 0.0)), 0.0),
            ("shiftY", shift(pair("offset", 1, 0.0)), 0.0),
        ];
        let mut params = json!({"image": row["image"], "name": row["name"], "use": use_as, "projection": "own"});
        for (key, v, plain) in all {
            if (v - plain).abs() > 1e-9 {
                params[key] = json!(v);
            }
        }
        if repeat != "tile" {
            params["repeat"] = json!(repeat);
        }
        if use_as == "asNormal" {
            params["strength"] = json!(row["strength"].as_f64().unwrap_or(1.0));
        }
        self.add("picture", params, json!({}))
    }

    /// `from` times the material's own number of `field`, which a linked input leaves unread.
    fn times(&mut self, from: String, m: &Map<String, Value>, field: &str) -> String {
        match m.get(field).and_then(Value::as_f64) {
            Some(b) if b != 1.0 => self.add("math", json!({"op": "multiply", "b": b}), json!({"a": from})),
            _ => from,
        }
    }
}

fn linear(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// `color` as light of `share` its brightness.
fn dimmed(color: u32, share: f64) -> String {
    let channel = |s: u32| {
        let v = linear(f64::from(color >> s & 255) / 255.0) * share.clamp(0.0, 1.0);
        let v = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
        (v * 255.0).round() as u32
    };
    format!("#{:02x}{:02x}{:02x}", channel(16), channel(8), channel(0))
}

/// A row of the reply as an entry of the library, still without an id.
fn entry(row: &Map<String, Value>) -> Map<String, Value> {
    let mut m = row.clone();
    let pictures = m.remove("pictures").and_then(|p| p.as_array().cloned()).unwrap_or_default();
    let glow = m.remove("glow").as_ref().and_then(as_hex);
    let color = m.get("color").and_then(as_hex);
    let slot = |name: &str| pictures.iter().find(|p| p["slot"] == name);
    let mut n = Nodes::default();
    if let Some(p) = slot("baseColor") {
        let mut from = n.picture(p, "asColor");
        if let Some(c) = color.filter(|c| *c != 0xffffff) {
            let tint = json!({"mode": "multiply", "t": 1.0, "bColor": format!("#{c:06x}")});
            from = n.add("blend", tint, json!({"a": from}));
        }
        n.feed("baseColor", from);
    }
    if let Some(p) = slot("metalRough") {
        let picture = n.picture(p, "asData");
        let parts = n.add("split", json!({}), json!({"vector": picture}));
        let rough = n.times(format!("{parts}:y"), &m, "roughness");
        n.feed("roughness", rough);
        let metal = n.times(format!("{parts}:z"), &m, "metalness");
        n.feed("metallic", metal);
    }
    for (name, input, field) in [("roughness", "roughness", "roughness"), ("metallic", "metallic", "metalness")] {
        if let Some(p) = slot(name) {
            let picture = n.picture(p, "asData");
            let from = n.times(picture, &m, field);
            n.feed(input, from);
        }
    }
    if let Some(p) = slot("normal") {
        let picture = n.picture(p, "asNormal");
        n.feed("normal", format!("{picture}:normal"));
    } else if let Some(p) = slot("bump") {
        let picture = n.picture(p, "asData");
        let strength = p["strength"].as_f64().unwrap_or(1.0).clamp(0.0, 1.0);
        let bump = n.add("bump", json!({"strength": strength}), json!({"height": picture}));
        n.feed("normal", bump);
    }
    if let Some(glow) = glow {
        let light = dimmed(glow, m.get("emissive").and_then(Value::as_f64).unwrap_or(0.0));
        if let Some(p) = slot("emission") {
            let picture = n.picture(p, "asColor");
            let tint = json!({"mode": "multiply", "t": 1.0, "bColor": light});
            let from = n.add("blend", tint, json!({"a": picture}));
            n.feed("emission", from);
        } else if color != Some(glow) || slot("baseColor").is_some() {
            let from = n.add("rgb", json!({"color": light}), json!({}));
            n.feed("emission", from);
        }
    }
    if !n.list.is_empty() {
        let into = std::mem::take(&mut n.into);
        n.list.push(json!({"id": "bsdf", "type": "principled", "in": into}));
        n.list.push(json!({"id": "out", "type": "output", "in": {"surface": "bsdf"}}));
        m.insert(GRAPH_KEY.into(), json!({"nodes": n.list, "output": "out"}));
    }
    m
}

impl Looks {
    pub fn of(reply: &Map<String, Value>) -> Option<Looks> {
        let rows = |key: &str| reply.get(key).and_then(Value::as_array).filter(|a| !a.is_empty());
        let materials: Vec<_> =
            rows("materials")?.iter().map(|m| m.as_object().map(entry).unwrap_or_default()).collect();
        let face = |f: &Value| f.as_u64().map(|i| i as usize).filter(|&i| i < materials.len());
        let body = |b: &Value| b.as_array().map_or_else(Vec::new, |b| b.iter().map(face).collect());
        let worn = rows("worn")?.iter().map(body).collect();
        Some(Looks { materials, worn })
    }

    /// Puts the materials on `bodies`, each by its place among the file's bodies and how many faces it has now. Faces
    /// that were counted anew take the material of most.
    pub(super) fn put(&self, doc: &mut Doc, bodies: &[(String, usize)], group: &str) {
        let worn: Vec<(&String, &Vec<Option<usize>>, bool)> =
            bodies.iter().zip(&self.worn).map(|((id, n), w)| (id, w, *n == w.len())).collect();
        let used: HashSet<usize> = worn.iter().flat_map(|w| w.1.iter().flatten().copied()).collect();
        if used.is_empty() {
            return;
        }
        let ids = self.library(doc, &used, group);
        let dressed: HashSet<&str> = worn.iter().map(|w| w.0.as_str()).collect();
        drop_faces(doc, |body, _| dressed.contains(body));
        for (body, faces, same) in worn {
            let mut tally: HashMap<Option<usize>, (usize, std::cmp::Reverse<usize>)> = HashMap::new();
            for (i, f) in faces.iter().enumerate() {
                tally.entry(*f).or_insert((0, std::cmp::Reverse(i))).0 += 1;
            }
            // A face cannot be bare on a body that wears something, so the body stays bare when one of them is.
            let bare = same && tally.contains_key(&None);
            let most = tally.iter().filter(|(m, _)| m.is_some()).max_by_key(|(_, n)| **n).and_then(|(m, _)| *m);
            let most = most.filter(|_| !bare);
            if let Some(m) = most {
                object(doc, material::ASSIGN_KEY).insert(body.clone(), json!(ids[&m]));
            }
            let faces = faces.iter().enumerate().filter(|_| same);
            for (i, m) in faces.filter_map(|(i, m)| Some((i, m.filter(|_| *m != most)?))) {
                object(doc, material::FACE_KEY).insert(material::face_key(body, i as u32), json!(ids[&m]));
            }
        }
        material::settle_library(doc);
    }

    /// The library's id of each material in `used`, the missing ones added.
    fn library(&self, doc: &mut Doc, used: &HashSet<usize>, group: &str) -> HashMap<usize, String> {
        let lib = material::library_mut(doc);
        let bare = |m: &Map<String, Value>| {
            let mut m = m.clone();
            for k in ["id", GROUP_KEY] {
                m.remove(k);
            }
            m
        };
        let mut out = HashMap::new();
        let mut taken: HashSet<String> = lib.iter().filter_map(material::id_of).map(str::to_string).collect();
        for (i, own) in self.materials.iter().enumerate().filter(|(i, _)| used.contains(i)) {
            let same = lib.iter().find(|m| m.as_object().is_some_and(|m| bare(m) == *own));
            if let Some(id) = same.and_then(material::id_of) {
                out.insert(i, id.to_string());
                continue;
            }
            let name = own.get("name").and_then(Value::as_str).unwrap_or_default();
            let name = material::fresh_name(lib, name);
            let id = material::unique_id(&material::slug_id(&name), &taken);
            taken.insert(id.clone());
            let mut m = own.clone();
            m.insert("id".into(), json!(id));
            m.insert("name".into(), json!(name));
            m.insert(GROUP_KEY.into(), json!(group));
            lib.push(Value::Object(m));
            out.insert(i, id);
        }
        out
    }
}
