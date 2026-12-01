//! FundaCAD 1's document/materials.ts: an appearance only library under the document's `materials` key, worn per
//! body through `bodyMaterial` (body id to material id), and the finish each body draws with.

#[cfg(test)]
#[path = "material_tests.rs"]
mod tests;

use std::cell::RefCell;
use std::collections::HashMap;

use serde_json::{json, Map, Value};

use super::look;

pub type Doc = Map<String, Value>;

pub const LIBRARY_KEY: &str = "materials";
pub const ASSIGN_KEY: &str = "bodyMaterial";
const FACE_KEY: &str = "faceMaterials";

/// renderPrefs.ts MAX_EMISSIVE_INTENSITY: the Emission slider's 1 lights the colour four times over.
pub const MAX_EMISSIVE_INTENSITY: f32 = 4.0;

/// materials.ts FINISH, what a body without a material and a field left out both draw with.
pub const METALNESS: f32 = 0.1;
pub const ROUGHNESS: f32 = 0.55;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Finish {
    /// sRGB.
    pub color: u32,
    pub metalness: f32,
    pub roughness: f32,
    pub opacity: f32,
    pub emissive: f32,
    pub clearcoat: f32,
    pub casts_light: bool,
}

impl Finish {
    /// materials.ts FINISH in `color`, what a body painted without a material wears.
    pub fn plain(color: u32) -> Self {
        Finish {
            color,
            metalness: METALNESS,
            roughness: ROUGHNESS,
            opacity: 1.0,
            emissive: 0.0,
            clearcoat: 0.0,
            casts_light: true,
        }
    }
}

/// The fields the Material tab edits, with their default and range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Metalness,
    Roughness,
    Emissive,
    Clearcoat,
}

impl Field {
    #[cfg(test)]
    pub const ALL: [Field; 4] = [Field::Metalness, Field::Roughness, Field::Emissive, Field::Clearcoat];

    pub fn key(self) -> &'static str {
        match self {
            Field::Metalness => "metalness",
            Field::Roughness => "roughness",
            Field::Emissive => "emissive",
            Field::Clearcoat => "clearcoat",
        }
    }

    pub fn default(self) -> f32 {
        match self {
            Field::Metalness => METALNESS,
            Field::Roughness => ROUGHNESS,
            Field::Emissive | Field::Clearcoat => 0.0,
        }
    }

    pub fn of(self, f: &Finish) -> f32 {
        match self {
            Field::Metalness => f.metalness,
            Field::Roughness => f.roughness,
            Field::Emissive => f.emissive,
            Field::Clearcoat => f.clearcoat,
        }
    }
}

/// One row of materials.ts STARTER_LIBRARY, in its normal form: a field at its default is left out.
pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub color: &'static str,
    pub fields: &'static [(&'static str, f64)],
    pub extra: &'static [(&'static str, &'static str)],
}

const fn p(
    id: &'static str,
    name: &'static str,
    color: &'static str,
    fields: &'static [(&'static str, f64)],
) -> Preset {
    Preset { id, name, color, fields, extra: &[] }
}

pub const STARTER: [Preset; 19] = [
    p("m-aluminium", "Aluminium", "#b8bcc0", &[("metalness", 0.9), ("roughness", 0.35)]),
    p("m-steel", "Steel", "#8f959b", &[("metalness", 0.95), ("roughness", 0.28)]),
    p("m-brass", "Brass", "#c9a227", &[("metalness", 0.9), ("roughness", 0.3)]),
    p("m-copper", "Copper", "#b06a3b", &[("metalness", 0.95), ("roughness", 0.25)]),
    p("m-gold", "Gold", "#d4af37", &[("metalness", 1.0), ("roughness", 0.22)]),
    p("m-chrome", "Chrome", "#e8ecf0", &[("metalness", 1.0), ("roughness", 0.03)]),
    p("m-titanium", "Titanium", "#9a9ea3", &[("metalness", 0.9), ("roughness", 0.42)]),
    p("m-carpaint", "Car paint, red", "#a51321", &[("metalness", 0.55), ("roughness", 0.38), ("clearcoat", 1.0)]),
    p("m-ceramic", "Ceramic, glazed", "#eceae4", &[("metalness", 0.0), ("roughness", 0.32), ("clearcoat", 1.0)]),
    p("m-plastic-white", "Plastic, white", "#e8e8e8", &[("metalness", 0.02), ("roughness", 0.6)]),
    p("m-plastic-black", "Plastic, black", "#232323", &[("metalness", 0.02), ("roughness", 0.5)]),
    p("m-rubber", "Rubber", "#1d1f22", &[("metalness", 0.0), ("roughness", 0.95)]),
    p("m-wood", "Wood", "#9a6b3f", &[("metalness", 0.0), ("roughness", 0.8)]),
    p("m-glass", "Glass", "#cfe4ee", &[("metalness", 0.0), ("roughness", 0.05), ("opacity", 0.25)]),
    p("m-glass-frosted", "Glass, frosted", "#e6eef2", &[("metalness", 0.0), ("roughness", 0.5), ("opacity", 0.3)]),
    Preset {
        id: "m-glass-tinted",
        name: "Glass, tinted",
        color: "#d8efe6",
        fields: &[("metalness", 0.0), ("roughness", 0.05), ("opacity", 0.2)],
        extra: &[("attenuationColor", "#2a8f6a"), ("attenuationDistance", "20")],
    },
    p(
        "m-diamond",
        "Diamond",
        "#f4f8fb",
        &[("metalness", 0.0), ("roughness", 0.0), ("opacity", 0.1), ("ior", 2.42), ("dispersion", 5.0)],
    ),
    p("m-acrylic", "Acrylic, clear", "#dfeaf0", &[("metalness", 0.0), ("roughness", 0.15), ("opacity", 0.45)]),
    p("m-emitter", "Indicator, lit", "#42e07a", &[("metalness", 0.0), ("roughness", 0.4), ("emissive", 0.8)]),
];

fn number(v: f64) -> Value {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        json!(v as i64)
    } else {
        json!(v)
    }
}

impl Preset {
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("id".into(), json!(self.id));
        m.insert("name".into(), json!(self.name));
        m.insert("color".into(), json!(self.color));
        for (k, v) in self.fields {
            m.insert((*k).into(), number(*v));
        }
        for (k, v) in self.extra {
            let v = v.parse::<f64>().map_or_else(|_| json!(v), number);
            m.insert((*k).into(), v);
        }
        Value::Object(m)
    }
}

pub fn starter_json() -> Vec<Value> {
    STARTER.iter().map(Preset::to_json).collect()
}

/// materials.ts asHex: `#rgb`, `rgb` and `#rrggbb` in any case, as a library file typed by hand has them.
pub fn as_hex(raw: &Value) -> Option<u32> {
    let t = raw.as_str()?.trim();
    let t = t.strip_prefix('#').unwrap_or(t);
    if !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    match t.len() {
        3 => {
            let v = u32::from_str_radix(t, 16).ok()?;
            let (r, g, b) = ((v >> 8) & 0xf, (v >> 4) & 0xf, v & 0xf);
            Some((r * 17) << 16 | (g * 17) << 8 | b * 17)
        }
        6 => u32::from_str_radix(t, 16).ok(),
        _ => None,
    }
}

fn unit(m: &Map<String, Value>, key: &str, default: f32) -> f32 {
    m.get(key).and_then(Value::as_f64).filter(|v| v.is_finite()).map_or(default, |v| (v as f32).clamp(0.0, 1.0))
}

/// materials.ts finishOf, None for an entry without a usable colour, which assigns but changes nothing.
pub fn finish_of(m: &Value) -> Option<Finish> {
    let m = m.as_object()?;
    let color = ["color", "colour", "hex"].iter().find_map(|k| m.get(*k).and_then(as_hex))?;
    Some(Finish {
        color,
        metalness: unit(m, "metalness", METALNESS),
        roughness: unit(m, "roughness", ROUGHNESS),
        opacity: unit(m, "opacity", 1.0),
        emissive: unit(m, "emissive", 0.0),
        clearcoat: unit(m, "clearcoat", 0.0),
        casts_light: m.get("castsLight").and_then(Value::as_bool).unwrap_or(true),
    })
}

/// materials.ts isShiny over the fields drawn here, what lets the path tracer's bloom run below its threshold.
pub fn is_shiny(f: &Finish) -> bool {
    f.emissive > 0.0 || f.metalness >= 0.5 || f.roughness < 0.3 || f.clearcoat > 0.0 || f.opacity < 1.0
}

pub fn id_of(m: &Value) -> Option<&str> {
    m.get("id").and_then(Value::as_str)
}

pub fn name_of(m: &Value) -> &str {
    m.get("name").and_then(Value::as_str).filter(|n| !n.trim().is_empty()).or_else(|| id_of(m)).unwrap_or("")
}

/// The document's library, the starter set while the document holds none, as store.ts reads an empty list.
pub fn library(doc: Option<&Doc>) -> Vec<Value> {
    let held = doc.and_then(|d| d.get(LIBRARY_KEY)).and_then(Value::as_array);
    let list: Vec<Value> = held.into_iter().flatten().filter(|m| id_of(m).is_some()).cloned().collect();
    if list.is_empty() {
        starter_json()
    } else {
        list
    }
}

/// store.ts bodyMaterialOf: an assignment naming a material that is gone is the same as none.
pub fn body_material(doc: &Doc, body: &str) -> Option<String> {
    let id = doc.get(ASSIGN_KEY)?.get(body)?.as_str()?;
    library(Some(doc)).iter().any(|m| id_of(m) == Some(id)).then(|| id.to_string())
}

/// Every body that wears a material with a usable colour, by body id.
pub fn finishes(doc: &Doc) -> HashMap<String, Finish> {
    let Some(assigned) = doc.get(ASSIGN_KEY).and_then(Value::as_object) else { return HashMap::new() };
    let lib = library(Some(doc));
    let by_id: HashMap<&str, Finish> = lib.iter().filter_map(|m| Some((id_of(m)?, finish_of(m)?))).collect();
    assigned.iter().filter_map(|(body, id)| Some((body.clone(), *by_id.get(id.as_str()?)?))).collect()
}

/// store.ts toJSON: the library is written while a body or face wears one or it differs from the starter set.
fn settle_library(doc: &mut Doc) {
    if doc.get(ASSIGN_KEY).and_then(Value::as_object).is_some_and(Map::is_empty) {
        doc.remove(ASSIGN_KEY);
    }
    let worn = |k: &str| doc.get(k).and_then(Value::as_object).is_some_and(|m| !m.is_empty());
    let default = doc.get(LIBRARY_KEY).and_then(Value::as_array).is_some_and(|l| *l == starter_json());
    if default && !(worn(ASSIGN_KEY) || worn(FACE_KEY)) {
        doc.remove(LIBRARY_KEY);
    }
}

fn library_mut(doc: &mut Doc) -> &mut Vec<Value> {
    let held = doc.get(LIBRARY_KEY).and_then(Value::as_array);
    if !held.is_some_and(|l| l.iter().any(|m| id_of(m).is_some())) {
        doc.insert(LIBRARY_KEY.into(), Value::Array(starter_json()));
    }
    doc.get_mut(LIBRARY_KEY).and_then(Value::as_array_mut).expect("just written")
}

/// store.ts setBodiesMaterial: `material` None, or one not in the library, takes the bodies' material off.
pub fn assign(doc: &mut Doc, bodies: &[String], material: Option<&str>) {
    let target = material.filter(|id| library(Some(doc)).iter().any(|m| id_of(m) == Some(id)));
    if target.is_some() {
        library_mut(doc);
    }
    if !doc.get(ASSIGN_KEY).is_some_and(Value::is_object) {
        doc.insert(ASSIGN_KEY.into(), Value::Object(Map::new()));
    }
    let map = doc.get_mut(ASSIGN_KEY).and_then(Value::as_object_mut).expect("just written");
    for b in bodies {
        match target {
            Some(id) => map.insert(b.clone(), json!(id)),
            None => map.remove(b),
        };
    }
    settle_library(doc);
}

/// materials.ts normalizeMaterial's omit when default: a field set back to its default leaves the entry.
pub fn set_field(doc: &mut Doc, material: &str, field: Field, value: f32) -> Result<(), String> {
    let lib = library_mut(doc);
    let m = lib.iter_mut().find(|m| id_of(m) == Some(material)).and_then(Value::as_object_mut);
    let m = m.ok_or("the material is gone")?;
    let v = (f64::from(value.clamp(0.0, 1.0)) * 100.0).round() / 100.0;
    if (v - f64::from(field.default())).abs() < 1e-6 {
        m.remove(field.key());
    } else {
        m.insert(field.key().into(), number(v));
    }
    settle_library(doc);
    Ok(())
}

/// The body uniform's two material rows: linear colour with w 1 when it wears one, then metalness, roughness,
/// emission already times [`MAX_EMISSIVE_INTENSITY`] and clearcoat. Zero rows draw the plain body.
pub fn gpu(f: Option<&Finish>) -> [[f32; 4]; 2] {
    match f {
        None => [[0.0; 4]; 2],
        Some(f) => {
            let [r, g, b, _] = look::linear(f.color, 1.0);
            [[r, g, b, 1.0], [f.metalness, f.roughness, f.emissive * MAX_EMISSIVE_INTENSITY, f.clearcoat]]
        }
    }
}

/// GlowMask's rule: only a face with Emission blooms in the realtime view.
pub fn glows(rows: &[[f32; 4]; 2]) -> bool {
    rows[0][3] > 0.5 && rows[1][2] > 0.0
}

#[derive(Default)]
struct Cache {
    library: Option<Value>,
    assigned: Option<Value>,
    slots: Option<Value>,
    palette: Option<Value>,
    ids: Vec<String>,
    out: Vec<Option<Finish>>,
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::new(Cache::default());
}

/// The finish of each body in `ids` in its [`paint`](super::paint), read again only when the library, the
/// assignments, the slots or the bodies change.
pub fn per_body<'a>(doc: Option<&Doc>, ids: impl Iterator<Item = &'a str>) -> Vec<Option<Finish>> {
    let ids: Vec<&str> = ids.collect();
    let key = |k: &str| doc.and_then(|d| d.get(k));
    let (library, assigned) = (key(LIBRARY_KEY), key(ASSIGN_KEY));
    let (slots, palette) = (key(super::paint::COLORS_KEY), key(super::paint::PALETTE_KEY));
    CACHE.with_borrow_mut(|c| {
        let same = c.library.as_ref() == library
            && c.assigned.as_ref() == assigned
            && c.slots.as_ref() == slots
            && c.palette.as_ref() == palette
            && c.ids.iter().eq(ids.iter());
        if !same {
            let worn = doc.map(finishes).unwrap_or_default();
            c.out = ids.iter().map(|id| super::paint::shown(doc, &worn, id)).collect();
            c.library = library.cloned();
            c.assigned = assigned.cloned();
            c.slots = slots.cloned();
            c.palette = palette.cloned();
            c.ids = ids.iter().map(|s| s.to_string()).collect();
        }
        c.out.clone()
    })
}

/// materials.ts finishLabel's words, as `render.mat.finish.*` keys: the surface, then the kind when it has one.
pub fn finish_label(f: &Finish) -> (&'static str, Option<&'static str>) {
    let gloss = if f.roughness <= 0.18 {
        "glossy"
    } else if f.roughness <= 0.45 {
        "satin"
    } else {
        "matte"
    };
    let kind = if f.emissive > 0.0 {
        Some("lit")
    } else if f.opacity < 1.0 {
        Some("transparent")
    } else if f.metalness >= 0.5 {
        Some("metallic")
    } else {
        None
    };
    (gloss, kind)
}

impl super::Viewport {
    /// Each scene body's finish, in scene order.
    pub(super) fn body_finishes(&self) -> Vec<Option<Finish>> {
        per_body(self.doc(), self.scene.bodies.iter().map(|b| b.source.id.as_str()))
    }
}
