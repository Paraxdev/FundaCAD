//! The materials of the document as a mesh file can hold them, and which triangles wear each.

use std::collections::HashMap;

use indexmap::IndexMap;
use serde_json::{Map, Value};

use super::Faceted;
use crate::import::blobstore::{self, BlobStore};
use crate::import::scene::{Material, Picture};

/// What a body looks like while its material says nothing.
pub const METALNESS: f64 = 0.1;
pub const ROUGHNESS: f64 = 0.55;

/// A body with its triangles split by material, the groups empty while it wears none.
pub struct Part {
    pub name: String,
    pub mesh: Faceted,
    pub color: Option<String>,
    pub groups: Vec<Group>,
}

/// Triangles of one body that wear `material`, by its place among the materials of the file.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub material: Option<usize>,
    pub indices: Vec<u32>,
}

/// A picture of the document by its hash.
pub fn stored(hash: &str) -> Option<Vec<u8>> {
    BlobStore::open(blobstore::default_root()).ok()?.get_bytes(hash)
}

pub fn linear(channel: u8) -> f64 {
    let c = f64::from(channel) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// `#rrggbb` as three bytes.
pub fn rgb(hex: &str) -> Option<[u8; 3]> {
    let s = hex.strip_prefix('#').filter(|s| s.len() == 6)?;
    let v = u32::from_str_radix(s, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

/// The number `key` of a material, inside what a file may hold.
pub fn number(m: &Material, key: &str, default: f64) -> f64 {
    m.fields.get(key).and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(default)
}

pub fn color(m: &Material) -> [u8; 3] {
    m.fields.get("color").and_then(Value::as_str).and_then(rgb).unwrap_or([0x80; 3])
}

/// Whether a picture that sets what `slot` names is not among the `written` ones. The number next to it only scales
/// the picture, so alone it says no more than the most there can be.
pub fn lost(m: &Material, slot: &str, written: &[&str]) -> bool {
    let drives = |p: &&Picture| p.slot == slot || (p.slot == "metalRough" && matches!(slot, "metallic" | "roughness"));
    m.pictures.iter().find(drives).is_some_and(|p| !written.contains(&p.slot))
}

/// The linear light it gives off.
pub fn light(m: &Material) -> [f64; 3] {
    let glow = m.fields.get("glow").and_then(Value::as_str).and_then(rgb).unwrap_or([0; 3]);
    glow.map(|c| linear(c) * 4.0 * number(m, "emissive", 0.0).clamp(0.0, 1.0))
}

pub struct Wardrobe<'a> {
    library: HashMap<&'a str, &'a Value>,
    bodies: Option<&'a Map<String, Value>>,
    /// The faces of every body that wear something of their own.
    faces: HashMap<&'a str, HashMap<u32, &'a str>>,
    /// Where each material of the library ended up among `materials`.
    at: HashMap<&'a str, usize>,
    pub materials: Vec<Material>,
}

impl<'a> Wardrobe<'a> {
    pub fn new(document: &'a Value) -> Self {
        let id = |m: &'a Value| m.get("id").and_then(Value::as_str);
        let library = document.get("materials").and_then(Value::as_array).into_iter().flatten();
        let mut faces: HashMap<&str, HashMap<u32, &str>> = HashMap::new();
        for (key, m) in document.get("faceMaterials").and_then(Value::as_object).into_iter().flatten() {
            if let (Some((body, face)), Some(m)) = (key.rsplit_once('#'), m.as_str()) {
                if let Ok(face) = face.parse() {
                    faces.entry(body).or_default().insert(face, m);
                }
            }
        }
        Self {
            library: library.filter_map(|m| Some((id(m)?, m))).collect(),
            bodies: document.get("bodyMaterial").and_then(Value::as_object),
            faces,
            at: HashMap::new(),
            materials: Vec::new(),
        }
    }

    fn material(&mut self, id: &str) -> Option<usize> {
        let (&id, m) = self.library.get_key_value(id)?;
        if let Some(&i) = self.at.get(id) {
            return Some(i);
        }
        self.materials.push(material(m, id));
        self.at.insert(id, self.materials.len() - 1);
        Some(self.materials.len() - 1)
    }

    pub fn groups(&mut self, body: &str, mesh: &Faceted) -> Vec<Group> {
        let own = self.bodies.and_then(|b| b.get(body)).and_then(Value::as_str).and_then(|id| self.material(id));
        let given: Vec<(u32, &str)> = self.faces.get(body).into_iter().flatten().map(|(f, m)| (*f, *m)).collect();
        let faces: HashMap<u32, usize> = given.into_iter().filter_map(|(f, m)| Some((f, self.material(m)?))).collect();
        if own.is_none() && faces.is_empty() {
            return Vec::new();
        }
        let mut groups: IndexMap<Option<usize>, Vec<u32>> = IndexMap::new();
        for (i, t) in mesh.indices.chunks_exact(3).enumerate() {
            let face = mesh.with.faces.get(i).and_then(|f| faces.get(f)).copied();
            groups.entry(face.or(own)).or_default().extend_from_slice(t);
        }
        groups.into_iter().map(|(material, indices)| Group { material, indices }).collect()
    }
}

/// The nodes of a material as the import lays them, the ones a mesh file has words for.
struct Graph<'a> {
    nodes: HashMap<&'a str, &'a Value>,
}

impl<'a> Graph<'a> {
    fn of(m: &'a Value) -> Option<(Self, &'a Value)> {
        let g = m.get("surfaceGraph")?;
        let id = |n: &'a Value| n.get("id").and_then(Value::as_str);
        let nodes = g.get("nodes")?.as_array()?.iter().filter_map(|n| Some((id(n)?, n))).collect();
        let graph = Graph { nodes };
        let out = graph.nodes.get(g.get("output")?.as_str()?)?;
        let surface = graph.from(out, "surface", "principled")?.0;
        Some((graph, surface))
    }

    /// The node of `kind` that feeds `input` of `n`, and which of its outputs does.
    fn from(&self, n: &'a Value, input: &str, kind: &str) -> Option<(&'a Value, &'a str)> {
        let link = n.get("in")?.get(input)?.as_str()?;
        let (id, socket) = link.split_once(':').unwrap_or((link, ""));
        let from = *self.nodes.get(id)?;
        (from["type"] == kind && from.get("muted") != Some(&Value::Bool(true))).then_some((from, socket))
    }

    /// The picture by the mesh's own coordinates that feeds `input` through its output `socket`.
    fn picture(&self, n: &'a Value, input: &str, socket: &str, slot: &'static str) -> Option<Picture> {
        let (p, out) = self.from(n, input, "picture")?;
        let v = p.get("params")?;
        let placed = p.get("in").and_then(Value::as_object).is_some_and(|i| !i.is_empty());
        if v.get("projection")? != "own" || out != socket || placed {
            return None;
        }
        let num = |key: &str, or: f64| v.get(key).and_then(Value::as_f64).filter(|n| n.is_finite()).unwrap_or(or);
        let name = v.get("name").and_then(Value::as_str).unwrap_or_default();
        let mut out = Picture::new(slot, v.get("image")?.as_str()?.into(), name.into());
        out.offset = [num("shiftX", 0.0), num("shiftY", 0.0)];
        out.scale = [num("tilesX", 1.0), num("tilesY", 1.0)];
        out.turn = num("turn", 0.0);
        out.strength = num("strength", 1.0);
        out.repeat = match v.get("repeat").and_then(Value::as_str) {
            Some("once") => "once",
            Some("mirror") => "mirror",
            _ => "tile",
        };
        Some(out)
    }

    /// What feeds `input` and the color it is multiplied by.
    fn tinted(&self, n: &'a Value, input: &str, slot: &'static str) -> Option<(Picture, [u8; 3])> {
        if let Some(p) = self.picture(n, input, "", slot) {
            return Some((p, [255; 3]));
        }
        let (blend, _) = self.from(n, input, "blend")?;
        let v = blend.get("params")?;
        let whole = v["mode"] == "multiply" && v["t"] == 1.0 && blend["in"].as_object().is_some_and(|i| i.len() == 1);
        let tint = v.get("bColor").and_then(Value::as_str).and_then(rgb).filter(|_| whole)?;
        Some((self.picture(blend, "a", "", slot)?, tint))
    }

    /// The node and input behind a multiplication by a number, and the number.
    fn times(&self, n: &'a Value, input: &'static str) -> (&'a Value, &'static str, f64) {
        let math = self.from(n, input, "math").map(|m| m.0);
        let math =
            math.filter(|m| m["params"]["op"] == "multiply" && m["in"].as_object().is_some_and(|i| i.len() == 1));
        match math.and_then(|m| Some((m, m["params"]["b"].as_f64()?))) {
            Some((m, b)) => (m, "a", b),
            None => (n, input, 1.0),
        }
    }
}

fn material(m: &Value, id: &str) -> Material {
    let mut out = Material::default();
    let name = m.get("name").and_then(Value::as_str).filter(|n| !n.trim().is_empty()).unwrap_or(id);
    out.name = name.into();
    out.fields = m.as_object().cloned().unwrap_or_default();
    out.fields.remove("glow");
    let base = color(&out);
    let shine = 4.0 * number(&out, "emissive", 0.0).clamp(0.0, 1.0);
    out.set("emissive", 0.0);
    let Some((g, surface)) = Graph::of(m) else {
        out.glow(base.map(linear), shine);
        return out;
    };
    if let Some((p, tint)) = g.tinted(surface, "baseColor", "baseColor") {
        out.pictures.push(p);
        out.color(tint);
    }
    let channel = |input: &'static str, socket: &str, slot: &'static str| {
        let (n, input, by) = g.times(surface, input);
        if let Some(p) = g.picture(n, input, "", slot) {
            return Some((p, by));
        }
        let (split, out) = g.from(n, input, "split")?;
        if out != socket {
            return None;
        }
        g.picture(split, "vector", "", "metalRough").map(|p| (p, by))
    };
    let rough = channel("roughness", "y", "roughness");
    let metal = channel("metallic", "z", "metallic");
    let packed = |p: &Option<(Picture, f64)>| p.as_ref().is_some_and(|p| p.0.slot == "metalRough");
    let one = packed(&rough) && rough.as_ref().map(|p| &p.0) == metal.as_ref().map(|p| &p.0);
    for (from, field) in [(&rough, "roughness"), (&metal, "metalness")] {
        let Some((p, by)) = from.as_ref().filter(|p| one || p.0.slot != "metalRough") else { continue };
        out.set(field, *by);
        if !out.pictures.contains(p) {
            out.pictures.push(p.clone());
        }
    }
    if let Some(p) = g.picture(surface, "normal", "normal", "normal") {
        out.pictures.push(p);
    } else if let Some((bump, _)) = g.from(surface, "normal", "bump") {
        out.pictures.extend(g.picture(bump, "height", "", "bump").map(|mut p| {
            p.strength = bump["params"]["strength"].as_f64().unwrap_or(1.0);
            p
        }));
    }
    if let Some((p, tint)) = g.tinted(surface, "emission", "emission") {
        out.pictures.push(p);
        out.glow(tint.map(linear), 4.0);
    } else if let Some((lamp, _)) = g.from(surface, "emission", "rgb") {
        let c = lamp["params"]["color"].as_str().and_then(rgb).unwrap_or([0; 3]);
        out.glow(c.map(linear), 4.0);
    } else {
        out.glow(base.map(linear), shine);
    }
    out
}

/// The kind of a stored picture by its first bytes, with the ending of its file.
pub fn kind(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.starts_with(b"\x89PNG") {
        Some(("image/png", "png"))
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some(("image/jpeg", "jpg"))
    } else {
        (bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP")).then_some(("image/webp", "webp"))
    }
}
