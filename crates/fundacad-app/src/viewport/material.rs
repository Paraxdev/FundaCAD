//! FundaCAD 1's document/materials.ts: an appearance only library under the document's `materials` key, worn per
//! body through `bodyMaterial` (body id to material id), and the finish each body draws with.

#[cfg(test)]
#[path = "material_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "material_library_tests.rs"]
mod library_tests;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use serde_json::{json, Map, Value};

use super::{look, material_library};

pub type Doc = Map<String, Value>;

pub const LIBRARY_KEY: &str = "materials";
pub const ASSIGN_KEY: &str = "bodyMaterial";
pub const FACE_KEY: &str = "faceMaterials";
/// Where FundaCAD 1 last found each dressed face, kept by key beside [`FACE_KEY`].
pub const PRINTS_KEY: &str = "facePrints";
/// faceMaterials.ts FACE_KEY_SEP.
const FACE_SEP: char = '#';

/// renderPrefs.ts MAX_EMISSIVE_INTENSITY: the Emission slider's 1 lights the colour four times over.
pub const MAX_EMISSIVE_INTENSITY: f32 = 4.0;

/// materials.ts FINISH, what a body without a material and a field left out both draw with.
pub const METALNESS: f32 = 0.1;
pub const ROUGHNESS: f32 = 0.55;

/// The surface a body wears, its fields named after the Material node's inputs so a node graph can feed them by name.
/// The document keeps FundaCAD 1's keys for the fields it had (see [`Field::key`]), the newer ones are the sockets in
/// camelCase.
#[derive(Clone, Debug, PartialEq)]
pub struct Finish {
    /// sRGB, also the Emission Color.
    pub base_color: u32,
    pub metallic: f32,
    /// Shared by the specular and transmission lobes.
    pub roughness: f32,
    pub ior: f32,
    pub transmission_weight: f32,
    /// What light inside a transmissive solid is tinted to after `absorption_distance`, sRGB. 0 distance absorbs none.
    pub absorption_color: u32,
    pub absorption_distance: f32,
    /// How far the IOR spreads per colour in a transmissive solid, 0 for none.
    pub dispersion: f32,
    pub thin_walled: bool,
    pub subsurface_weight: f32,
    /// Per channel, times `subsurface_scale`, in model units.
    pub subsurface_radius: [f32; 3],
    pub subsurface_scale: f32,
    /// Which way light goes on under the surface, 1 forward and -1 back.
    pub subsurface_direction: f32,
    pub coat_weight: f32,
    pub coat_roughness: f32,
    pub coat_ior: f32,
    /// How far under the coat's face the surface lies, in mm.
    pub coat_thickness: f32,
    /// What the coat leaves of light that goes straight in and out of it, sRGB.
    pub coat_color: u32,
    /// The highlight of a surface that is no metal, its strength and its color.
    pub specular_weight: f32,
    pub specular_color: u32,
    /// How far the highlight is stretched, and the turn of the stretch in degrees.
    pub anisotropy: f32,
    pub anisotropy_rotation: f32,
    pub sheen_weight: f32,
    pub sheen_roughness: f32,
    /// None follows the base color, see [`sheen_color`].
    pub sheen_color: Option<u32>,
    /// How chalky the color is lit.
    pub diffuse_roughness: f32,
    /// Times the base colour, 0 to [`MAX_EMISSIVE_INTENSITY`].
    pub emission_strength: f32,
    /// A thin film under the coat, in nm, 0 for none, and its index of refraction.
    pub film_thickness: f32,
    pub film_ior: f32,
    pub alpha: f32,
    pub casts_light: bool,
    /// The node graph's program for the renderers with the wear drawn over it, empty when the material has neither.
    pub graph: super::shader_program::Program,
}

pub const IOR: f32 = 1.5;
pub use fundacad_tracer::material::FILM_IOR;
/// The default scatter radius per channel, red reaching furthest.
pub const SUBSURFACE_RADIUS: [f32; 3] = [1.0, 0.2, 0.1];
pub const SUBSURFACE_SCALE: f32 = 0.05;
pub use fundacad_tracer::lobes::{COAT_IOR, SHEEN_ROUGHNESS};

impl Finish {
    /// The finish with the mean of what its graph drives, by which a body counts as glass, as an emitter and by how
    /// much. The shaders put the graph's own value back at every point.
    pub fn averaged(&self) -> std::borrow::Cow<'_, Finish> {
        use super::shader_mean as mean;
        use std::borrow::Cow;
        let driven = self.graph.1;
        if driven.is_empty() {
            return Cow::Borrowed(self);
        }
        let mut f = self.clone();
        if let Some([t, ..]) = driven.mean(mean::TRANSMISSION) {
            f.transmission_weight = t;
        }
        if f.absorption_distance <= 0.0 && [mean::TINT, mean::TINT_DEPTH].iter().any(|s| driven.mean(*s).is_some()) {
            f.absorption_distance = TINT_DEPTH as f32;
        }
        if let Some([s, ..]) = driven.mean(mean::SUBSURFACE) {
            f.subsurface_weight = s;
        }
        if let Some([e, ..]) = driven.mean(mean::EMISSION) {
            f.emission_strength = e;
        }
        if let Some(glow) = driven.mean(mean::GLOW) {
            let lum = |[r, g, b]: [f32; 3]| 0.2126 * r + 0.7152 * g + 0.0722 * b;
            let [r, g, b, _] = look::linear(f.base_color, 1.0);
            f.emission_strength = lum(glow) / lum([r, g, b]).max(0.02);
        }
        for (slot, to) in [
            (mean::COAT, &mut f.coat_weight),
            (mean::SHEEN, &mut f.sheen_weight),
            (mean::ANISOTROPY, &mut f.anisotropy),
            (mean::CHALK, &mut f.diffuse_roughness),
            (mean::COAT_ROUGH, &mut f.coat_roughness),
        ] {
            if let Some([v, ..]) = driven.mean(slot) {
                *to = v;
            }
        }
        Cow::Owned(f)
    }

    /// materials.ts FINISH in `color`, what a body painted without a material wears.
    pub fn plain(color: u32) -> Self {
        Finish {
            base_color: color,
            metallic: METALNESS,
            roughness: ROUGHNESS,
            ior: IOR,
            transmission_weight: 0.0,
            absorption_color: 0xffffff,
            absorption_distance: 0.0,
            thin_walled: false,
            subsurface_weight: 0.0,
            subsurface_radius: SUBSURFACE_RADIUS,
            subsurface_scale: SUBSURFACE_SCALE,
            subsurface_direction: 0.0,
            coat_weight: 0.0,
            coat_roughness: 0.0,
            coat_ior: COAT_IOR,
            coat_thickness: 0.0,
            coat_color: 0xffffff,
            specular_weight: 1.0,
            specular_color: 0xffffff,
            anisotropy: 0.0,
            anisotropy_rotation: 0.0,
            sheen_weight: 0.0,
            sheen_roughness: SHEEN_ROUGHNESS,
            sheen_color: None,
            diffuse_roughness: 0.0,
            film_thickness: 0.0,
            film_ior: FILM_IOR,
            emission_strength: 0.0,
            alpha: 1.0,
            casts_light: true,
            dispersion: 0.0,
            graph: Default::default(),
        }
    }
}

/// The fields the Material tab edits, with their default and range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Metallic,
    Roughness,
    Transmission,
    Ior,
    Subsurface,
    Emission,
    Coat,
    CoatRoughness,
    Film,
    FilmIor,
    Dispersion,
    DiffuseRoughness,
    SubsurfaceScale,
    SubsurfaceDirection,
    Specular,
    Anisotropy,
    AnisotropyRotation,
    Sheen,
    SheenRoughness,
    CoatIor,
    CoatThickness,
}

impl Field {
    #[cfg(test)]
    pub const ALL: [Field; 21] = [
        Field::Metallic,
        Field::Roughness,
        Field::Transmission,
        Field::Ior,
        Field::Subsurface,
        Field::Emission,
        Field::Coat,
        Field::CoatRoughness,
        Field::Film,
        Field::FilmIor,
        Field::Dispersion,
        Field::DiffuseRoughness,
        Field::SubsurfaceScale,
        Field::SubsurfaceDirection,
        Field::Specular,
        Field::Anisotropy,
        Field::AnisotropyRotation,
        Field::Sheen,
        Field::SheenRoughness,
        Field::CoatIor,
        Field::CoatThickness,
    ];

    /// The document key.
    pub fn key(self) -> &'static str {
        match self {
            Field::Metallic => "metalness",
            Field::Roughness => "roughness",
            Field::Transmission => "transmissionWeight",
            Field::Ior => "ior",
            Field::Subsurface => "subsurfaceWeight",
            Field::Emission => "emissive",
            Field::Coat => "clearcoat",
            Field::CoatRoughness => "clearcoatRoughness",
            Field::Film => "iridescenceThickness",
            Field::FilmIor => "iridescenceIor",
            Field::Dispersion => "dispersion",
            Field::DiffuseRoughness => "diffuseRoughness",
            Field::SubsurfaceScale => "subsurfaceScale",
            Field::SubsurfaceDirection => "subsurfaceDirection",
            Field::Specular => "specularIntensity",
            Field::Anisotropy => "anisotropy",
            Field::AnisotropyRotation => "anisotropyRotation",
            Field::Sheen => "sheen",
            Field::SheenRoughness => "sheenRoughness",
            Field::CoatIor => "clearcoatIor",
            Field::CoatThickness => "clearcoatThickness",
        }
    }

    /// The Material node input it feeds.
    pub fn socket(self) -> &'static str {
        match self {
            Field::Metallic => "Metallic",
            Field::Roughness => "Roughness",
            Field::Transmission => "Transmission Weight",
            Field::Ior => "IOR",
            Field::Subsurface => "Subsurface Weight",
            Field::Emission => "Emission Strength",
            Field::Coat => "Coat Weight",
            Field::CoatRoughness => "Coat Roughness",
            Field::Film => "Thin Film Thickness",
            Field::FilmIor => "Thin Film IOR",
            Field::Dispersion => "Dispersion",
            Field::DiffuseRoughness => "Diffuse Roughness",
            Field::SubsurfaceScale => "Subsurface Scale",
            Field::SubsurfaceDirection => "Subsurface Anisotropy",
            Field::Specular => "Specular Weight",
            Field::Anisotropy => "Anisotropic",
            Field::AnisotropyRotation => "Anisotropic Rotation",
            Field::Sheen => "Sheen Weight",
            Field::SheenRoughness => "Sheen Roughness",
            Field::CoatIor => "Coat IOR",
            Field::CoatThickness => "Coat Thickness",
        }
    }

    pub fn default(self) -> f32 {
        match self {
            Field::Metallic => METALNESS,
            Field::Roughness => ROUGHNESS,
            Field::Ior => IOR,
            Field::FilmIor => FILM_IOR,
            Field::CoatIor => COAT_IOR,
            Field::SubsurfaceScale => SUBSURFACE_SCALE,
            Field::SheenRoughness => SHEEN_ROUGHNESS,
            Field::Specular => 1.0,
            Field::Transmission
            | Field::Subsurface
            | Field::Emission
            | Field::Coat
            | Field::CoatRoughness
            | Field::CoatThickness
            | Field::Film
            | Field::Dispersion
            | Field::DiffuseRoughness
            | Field::SubsurfaceDirection
            | Field::Anisotropy
            | Field::AnisotropyRotation
            | Field::Sheen => 0.0,
        }
    }

    /// What the document holds, the Emission slider's 0 to 1 included.
    pub fn range(self) -> (f32, f32) {
        match self {
            Field::Ior | Field::FilmIor | Field::CoatIor => (1.0, 2.5),
            Field::SubsurfaceScale => (0.01, 20.0),
            Field::SubsurfaceDirection => (-1.0, 1.0),
            Field::AnisotropyRotation => (0.0, 180.0),
            Field::Film => (0.0, 1000.0),
            Field::Dispersion | Field::CoatThickness => (0.0, 10.0),
            _ => (0.0, 1.0),
        }
    }

    pub fn of(self, f: &Finish) -> f32 {
        match self {
            Field::Metallic => f.metallic,
            Field::Roughness => f.roughness,
            Field::Transmission => f.transmission_weight,
            Field::Ior => f.ior,
            Field::Subsurface => f.subsurface_weight,
            Field::Emission => f.emission_strength / MAX_EMISSIVE_INTENSITY,
            Field::Coat => f.coat_weight,
            Field::CoatRoughness => f.coat_roughness,
            Field::Film => f.film_thickness,
            Field::FilmIor => f.film_ior,
            Field::Dispersion => f.dispersion,
            Field::DiffuseRoughness => f.diffuse_roughness,
            Field::SubsurfaceScale => f.subsurface_scale,
            Field::SubsurfaceDirection => f.subsurface_direction,
            Field::Specular => f.specular_weight,
            Field::Anisotropy => f.anisotropy,
            Field::AnisotropyRotation => f.anisotropy_rotation,
            Field::Sheen => f.sheen_weight,
            Field::SheenRoughness => f.sheen_roughness,
            Field::CoatIor => f.coat_ior,
            Field::CoatThickness => f.coat_thickness,
        }
    }
}

/// The switches of the Material tab, on or off in the document under [`Flag::key`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flag {
    /// The glass is a sheet with no inside.
    ThinWall,
    CastsLight,
}

impl Flag {
    pub fn key(self) -> &'static str {
        match self {
            Flag::ThinWall => "thinWalled",
            Flag::CastsLight => "castsLight",
        }
    }

    pub fn default(self) -> bool {
        self == Flag::CastsLight
    }

    pub fn of(self, f: &Finish) -> bool {
        match self {
            Flag::ThinWall => f.thin_walled,
            Flag::CastsLight => f.casts_light,
        }
    }

    fn read(self, m: &Map<String, Value>) -> bool {
        m.get(self.key()).and_then(Value::as_bool).unwrap_or(self.default())
    }
}

pub(super) fn number(v: f64) -> Value {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        json!(v as i64)
    } else {
        json!(v)
    }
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
    ranged(m, key, default, (0.0, 1.0))
}

pub(super) fn ranged(m: &Map<String, Value>, key: &str, default: f32, (lo, hi): (f32, f32)) -> f32 {
    m.get(key).and_then(Value::as_f64).filter(|v| v.is_finite()).map_or(default, |v| (v as f32).clamp(lo, hi))
}

fn radius(m: &Map<String, Value>) -> [f32; 3] {
    let Some(r) = m.get("subsurfaceRadius").and_then(Value::as_array).filter(|r| r.len() == 3) else {
        return SUBSURFACE_RADIUS;
    };
    let mut out = SUBSURFACE_RADIUS;
    for (o, v) in out.iter_mut().zip(r) {
        if let Some(v) = v.as_f64().filter(|v| v.is_finite() && *v > 0.0) {
            *o = v as f32;
        }
    }
    out
}

/// The starter glasses FundaCAD 1 drew see through with `opacity`, which a document may still hold. Without a
/// `transmissionWeight` they read as the glass they stand for.
const LEGACY_GLASS: [&str; 5] = ["m-glass", "m-glass-frosted", "m-glass-tinted", "m-diamond", "m-acrylic"];

/// The program of `id`'s stored graph, compiled again only when the graph is another one than at the last call, as
/// the panel reads every finish of the library several times a frame.
fn program_of(id: &str, graph: &Value) -> super::shader_program::Program {
    type Seen = HashMap<String, (Value, u64, super::shader_program::Program)>;
    let pictures = super::pictures::revision();
    thread_local! {
        static SEEN: std::cell::RefCell<Seen> = Default::default();
    }
    SEEN.with_borrow_mut(|seen| {
        if let Some((g, at, p)) = seen.get(id) {
            if g == graph && *at == pictures {
                return p.clone();
            }
        }
        let p = super::shader_graph::Graph::of_json(graph).map(|g| super::shader_program::compile(&g));
        let p = p.unwrap_or_default();
        seen.insert(id.to_string(), (graph.clone(), pictures, p.clone()));
        p
    })
}

/// The mixes compiled so far by id: the entry, the entries it brings in, and what came of them.
type Mixes = HashMap<String, (Value, Vec<Value>, u64, Finish)>;

/// materials.ts finishOf, None for an entry without a usable color, which assigns but changes nothing. `lib` holds the
/// materials its graph may bring in.
pub fn finish_in(m: &Value, lib: &[Value]) -> Option<Finish> {
    let f = unworn_in(m, lib)?;
    let graph = super::wear::Wear::of(m.as_object()?).over(f.graph);
    Some(Finish { graph, ..f })
}

/// [`finish_in`] before the entry's own wear.
fn unworn_in(m: &Value, lib: &[Value]) -> Option<Finish> {
    use super::shader_graph::{Graph, GRAPH_KEY};
    use super::shader_program::blend;
    let own = own_finish(m)?;
    let id = id_of(m).unwrap_or_default();
    if !blend::mixes(m) && super::shader_graph::legacy_flakes(m.get("flakes")).is_none() {
        let graph = m.get(GRAPH_KEY).map(|g| program_of(id, g)).unwrap_or_default();
        return Some(Finish { graph, ..own });
    }
    thread_local! {
        static SEEN: std::cell::RefCell<Mixes> = Default::default();
    }
    let (parts, pictures) = (blend::parts(m, lib), super::pictures::revision());
    SEEN.with_borrow_mut(|seen| {
        if let Some((was, had, at, f)) = seen.get(id) {
            if was == m && *had == parts && *at == pictures {
                return Some(f.clone());
            }
        }
        let g = Graph::of_material(m);
        let mixed = blend::Whole::new(id, &g, &own, lib).draw();
        let f = mixed.map_or_else(|| Finish { graph: super::shader_program::compile(&g), ..own }, |d| d.0);
        seen.insert(id.to_string(), (m.clone(), parts, pictures, f.clone()));
        Some(f)
    })
}

/// [`finish_in`] a library that holds nothing else.
#[cfg(test)]
pub fn finish_of(m: &Value) -> Option<Finish> {
    finish_in(m, &[])
}

/// The entry's fields without its graph.
pub fn own_finish(m: &Value) -> Option<Finish> {
    let id = id_of(m);
    let m = m.as_object()?;
    let color = ["color", "colour", "hex"].iter().find_map(|k| m.get(*k).and_then(as_hex))?;
    let mut alpha = unit(m, "opacity", 1.0);
    let mut transmission = unit(m, Field::Transmission.key(), 0.0);
    let legacy_glass = id.is_some_and(|id| LEGACY_GLASS.contains(&id)) && !m.contains_key(Field::Transmission.key());
    if legacy_glass && alpha < 1.0 {
        transmission = 1.0;
        alpha = 1.0;
    }
    let own = |f: Field| ranged(m, f.key(), f.default(), f.range());
    let held = |c: Colour| m.get(c.key()).and_then(as_hex);
    Some(Finish {
        base_color: color,
        metallic: unit(m, Field::Metallic.key(), METALNESS),
        roughness: unit(m, Field::Roughness.key(), ROUGHNESS),
        ior: ranged(m, Field::Ior.key(), IOR, Field::Ior.range()),
        transmission_weight: transmission,
        absorption_color: m.get("attenuationColor").and_then(as_hex).unwrap_or(0xffffff),
        absorption_distance: ranged(m, "attenuationDistance", 0.0, (0.0, f32::MAX)),
        thin_walled: Flag::ThinWall.read(m),
        subsurface_weight: unit(m, Field::Subsurface.key(), 0.0),
        subsurface_radius: radius(m),
        subsurface_scale: ranged(m, "subsurfaceScale", SUBSURFACE_SCALE, (0.0, f32::MAX)),
        coat_weight: unit(m, Field::Coat.key(), 0.0),
        subsurface_direction: own(Field::SubsurfaceDirection),
        coat_roughness: unit(m, Field::CoatRoughness.key(), 0.0),
        coat_ior: own(Field::CoatIor),
        coat_thickness: own(Field::CoatThickness),
        coat_color: held(Colour::Coat).unwrap_or(0xffffff),
        specular_weight: own(Field::Specular),
        specular_color: held(Colour::Highlight).unwrap_or(0xffffff),
        anisotropy: own(Field::Anisotropy),
        anisotropy_rotation: own(Field::AnisotropyRotation),
        sheen_weight: own(Field::Sheen),
        sheen_roughness: own(Field::SheenRoughness),
        sheen_color: held(Colour::Sheen),
        diffuse_roughness: own(Field::DiffuseRoughness),
        film_thickness: ranged(m, Field::Film.key(), 0.0, Field::Film.range()),
        film_ior: ranged(m, Field::FilmIor.key(), FILM_IOR, Field::FilmIor.range()),
        emission_strength: unit(m, Field::Emission.key(), 0.0) * MAX_EMISSIVE_INTENSITY,
        alpha,
        casts_light: Flag::CastsLight.read(m),
        dispersion: ranged(m, Field::Dispersion.key(), 0.0, Field::Dispersion.range()),
        graph: Default::default(),
    })
}

/// materials.ts isShiny over the fields drawn here, what lets the path tracer's bloom run below its threshold.
pub fn is_shiny(f: &Finish) -> bool {
    let f = f.averaged();
    f.emission_strength > 0.0
        || f.metallic >= 0.5
        || f.roughness < 0.3
        || f.coat_weight > 0.0
        || f.alpha < 1.0
        || f.transmission_weight > 0.0
}

pub fn id_of(m: &Value) -> Option<&str> {
    m.get("id").and_then(Value::as_str)
}

pub fn name_of(m: &Value) -> &str {
    m.get("name").and_then(Value::as_str).filter(|n| !n.trim().is_empty()).or_else(|| id_of(m)).unwrap_or("")
}

/// The document's library, the starter set while the document holds none, as store.ts reads an empty list.
pub fn library(doc: Option<&Doc>) -> Vec<Value> {
    material_library::of(doc)
}

/// One material of the library, read without copying the others.
pub fn entry(doc: Option<&Doc>, id: &str) -> Option<Value> {
    let held = doc.and_then(|d| d.get(LIBRARY_KEY)).and_then(Value::as_array);
    let found = held.into_iter().flatten().find(|m| id_of(m) == Some(id)).cloned();
    found.or_else(|| material_library::rows_of(doc).into_iter().find(|m| id_of(m) == Some(id)).cloned())
}

pub fn holds(doc: &Doc, id: &str) -> bool {
    material_library::rows_of(Some(doc)).iter().any(|m| id_of(m) == Some(id))
}

/// What the bodies and faces of a document wear, for asking about many of them.
pub struct Worn<'a> {
    doc: &'a Doc,
    held: HashSet<&'a str>,
}

impl<'a> Worn<'a> {
    pub fn new(doc: &'a Doc) -> Self {
        Self { doc, held: material_library::rows_of(Some(doc)).into_iter().filter_map(id_of).collect() }
    }

    pub fn body(&self, body: &str) -> Option<&'a str> {
        assigned(self.doc, body).filter(|id| self.held.contains(id))
    }

    pub fn face(&self, body: &str, face: u32) -> Option<&'a str> {
        assigned_face(self.doc, body, face).filter(|id| self.held.contains(id))
    }
}

fn assigned<'a>(doc: &'a Doc, body: &str) -> Option<&'a str> {
    doc.get(ASSIGN_KEY)?.get(body)?.as_str()
}

fn assigned_face<'a>(doc: &'a Doc, body: &str, face: u32) -> Option<&'a str> {
    doc.get(FACE_KEY)?.get(face_key(body, face))?.as_str()
}

/// store.ts bodyMaterialOf: an assignment naming a material that is gone is the same as none.
pub fn body_material(doc: &Doc, body: &str) -> Option<String> {
    assigned(doc, body).filter(|id| holds(doc, id)).map(str::to_string)
}

/// Every body that wears a material with a usable colour, by body id.
pub fn finishes(doc: &Doc) -> HashMap<String, Finish> {
    let Some(assigned) = doc.get(ASSIGN_KEY).and_then(Value::as_object) else { return HashMap::new() };
    let lib = library(Some(doc));
    let by_id: HashMap<&str, Finish> = lib.iter().filter_map(|m| Some((id_of(m)?, finish_in(m, &lib)?))).collect();
    assigned.iter().filter_map(|(body, id)| Some((body.clone(), by_id.get(id.as_str()?)?.clone()))).collect()
}

/// store.ts toJSON: the library is written while a body or face wears one or it differs from the starter set.
pub(super) fn settle_library(doc: &mut Doc) {
    for k in [ASSIGN_KEY, FACE_KEY, PRINTS_KEY] {
        if doc.get(k).and_then(Value::as_object).is_some_and(Map::is_empty) {
            doc.remove(k);
        }
    }
    let worn = |k: &str| doc.get(k).and_then(Value::as_object).is_some_and(|m| !m.is_empty());
    let default = doc.get(LIBRARY_KEY).and_then(Value::as_array).is_some_and(|l| l == material_library::shipped());
    if default && !(worn(ASSIGN_KEY) || worn(FACE_KEY)) {
        doc.remove(LIBRARY_KEY);
    }
    if !doc.contains_key(LIBRARY_KEY) {
        doc.remove(material_library::SET_KEY);
    }
}

/// Note: call it before a use is dropped too. A retired material is only offered while something wears it, until the
/// library is written.
pub(super) fn library_mut(doc: &mut Doc) -> &mut Vec<Value> {
    let list = library(Some(doc));
    doc.insert(LIBRARY_KEY.into(), Value::Array(list));
    doc.insert(material_library::SET_KEY.into(), json!(material_library::SET));
    doc.get_mut(LIBRARY_KEY).and_then(Value::as_array_mut).expect("just written")
}

/// Changes the entries `ids` in one go.
pub(super) fn edit_rows(doc: &mut Doc, ids: &[String], f: impl Fn(&mut Map<String, Value>)) {
    let picked = |m: &Value| id_of(m).is_some_and(|id| ids.iter().any(|x| x == id));
    library_mut(doc).iter_mut().filter(|m| picked(m)).filter_map(Value::as_object_mut).for_each(f);
    settle_library(doc);
}

/// store.ts setBodiesMaterial: `material` None, or one not in the library, takes the bodies' material off.
pub fn assign(doc: &mut Doc, bodies: &[String], material: Option<&str>) {
    let target = material.filter(|id| holds(doc, id));
    library_mut(doc);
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

pub fn face_key(body: &str, face: u32) -> String {
    format!("{body}{FACE_SEP}{face}")
}

/// faceMaterials.ts parseFaceKey: tolerant of a hand edited file, a key without a whole face number is no face.
pub fn parse_face_key(key: &str) -> Option<(&str, u32)> {
    let (body, face) = key.rsplit_once(FACE_SEP)?;
    if body.is_empty() || face.is_empty() || !face.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((body, face.parse().ok()?))
}

/// store.ts faceMaterialId: the material a face wears of its own, None for one gone from the library.
pub fn face_material(doc: &Doc, body: &str, face: u32) -> Option<String> {
    assigned_face(doc, body, face).filter(|id| holds(doc, id)).map(str::to_string)
}

/// store.ts setFacesMaterial: `material` None, or one not in the library, takes the faces' own material off so they
/// wear their body's again. A face given a new material drops the print FundaCAD 1 found its old one at.
pub fn assign_faces(doc: &mut Doc, faces: &[(String, u32)], material: Option<&str>) {
    let target = material.filter(|id| holds(doc, id));
    library_mut(doc);
    if !doc.get(FACE_KEY).is_some_and(Value::is_object) {
        doc.insert(FACE_KEY.into(), Value::Object(Map::new()));
    }
    for (body, face) in faces {
        let key = face_key(body, *face);
        let map = doc.get_mut(FACE_KEY).and_then(Value::as_object_mut).expect("just written");
        let changed = match target {
            Some(id) => map.insert(key.clone(), json!(id)).is_none_or(|old| old != json!(id)),
            None => map.remove(&key).is_some(),
        };
        if let Some(prints) = doc.get_mut(PRINTS_KEY).and_then(Value::as_object_mut).filter(|_| changed) {
            prints.remove(&key);
        }
    }
    settle_library(doc);
}

/// store.ts faceMaterialCount, summed over `bodies`: whether clearing faces is worth offering.
pub fn face_material_count(doc: &Doc, bodies: &[String]) -> usize {
    let Some(map) = doc.get(FACE_KEY).and_then(Value::as_object) else { return 0 };
    map.keys().filter_map(|k| parse_face_key(k)).filter(|(b, _)| bodies.iter().any(|x| x == b)).count()
}

/// store.ts clearFaceMaterials: every face of `bodies` wears its body's material again.
pub fn clear_faces(doc: &mut Doc, bodies: &[String]) {
    let faces: Vec<(String, u32)> = doc
        .get(FACE_KEY)
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|m| m.keys())
        .filter_map(|k| parse_face_key(k))
        .filter(|(b, _)| bodies.iter().any(|x| x == b))
        .map(|(b, f)| (b.to_string(), f))
        .collect();
    if !faces.is_empty() {
        assign_faces(doc, &faces, None);
    }
}

/// materials.ts normalizeMaterial's omit when default: a field set back to its default leaves the entry.
pub fn set_field(doc: &mut Doc, material: &str, field: Field, value: f32) -> Result<(), String> {
    let m = entry_mut(doc, material)?;
    let legacy = m.get("id").and_then(Value::as_str).is_some_and(|id| LEGACY_GLASS.contains(&id));
    let (lo, hi) = field.range();
    let v = (f64::from(value.clamp(lo, hi)) * 100.0).round() / 100.0;
    if (v - f64::from(field.default())).abs() < 1e-6 && !(legacy && field == Field::Transmission) {
        m.remove(field.key());
    } else {
        m.insert(field.key().into(), number(v));
    }
    settle_library(doc);
    Ok(())
}

/// The colour store.ts addMaterial gives a blank material.
pub const NEW_COLOUR: &str = "#9aa7b4";

/// The file suffix of a material library. FundaCAD 1 wrote the same under `fcmat.json`.
pub const LIBRARY_FILE_EXT: &str = fundacad_client::transfer::files::MATERIAL_EXT;

/// materials.ts slugId.
pub fn slug_id(name: &str) -> String {
    let mut slug = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_matches('-');
    format!("m-{}", if slug.is_empty() { "material" } else { slug })
}

/// materials.ts uniqueId.
pub fn unique_id(id: &str, taken: &HashSet<String>) -> String {
    if !taken.contains(id) {
        return id.to_string();
    }
    (2..).map(|n| format!("{id}-{n}")).find(|next| !taken.contains(next)).expect("unbounded")
}

/// materials.ts freshMaterialName: `base`, or `base 2` and on when a material is already named so, in any case.
pub fn fresh_name(library: &[Value], base: &str) -> String {
    let taken: Vec<String> = library.iter().map(|m| name_of(m).to_lowercase()).collect();
    if !taken.contains(&base.to_lowercase()) {
        return base.to_string();
    }
    (2..).map(|n| format!("{base} {n}")).find(|n| !taken.contains(&n.to_lowercase())).expect("unbounded")
}

/// store.ts addMaterial's entry: `seed`'s fields under `name`, with an id made fresh from the name. A seed without a
/// usable colour takes [`NEW_COLOUR`].
pub fn new_entry(doc: Option<&Doc>, seed: Option<&Value>, name: &str) -> Value {
    let mut m = seed.and_then(Value::as_object).cloned().unwrap_or_default();
    m.remove("id");
    m.remove(IMPORT_ID);
    m.insert("name".into(), json!(name));
    if !["color", "colour", "hex"].iter().any(|k| m.get(*k).and_then(as_hex).is_some()) {
        m.insert("color".into(), json!(NEW_COLOUR));
    }
    let lib = material_library::rows_of(doc);
    let taken: HashSet<String> = lib.into_iter().filter_map(id_of).map(str::to_string).collect();
    let mut out = Map::new();
    out.insert("id".into(), json!(unique_id(&slug_id(name), &taken)));
    out.extend(m);
    Value::Object(out)
}

/// Adds an entry [`new_entry`] made, refused when its id is taken by then.
pub fn add(doc: &mut Doc, entry: &Value) -> Result<(), String> {
    let id = id_of(entry).ok_or("a material needs an id")?;
    let lib = library_mut(doc);
    if lib.iter().any(|m| id_of(m) == Some(id)) {
        return Err("the material id is taken".into());
    }
    lib.push(entry.clone());
    settle_library(doc);
    Ok(())
}

/// RenderMaterials.vue set('name'): a blank name changes nothing.
pub fn rename(doc: &mut Doc, material: &str, name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("a material needs a name".into());
    }
    entry_mut(doc, material)?.insert("name".into(), json!(name));
    settle_library(doc);
    Ok(())
}

/// store.ts dropMaterialUses: bodies and faces wearing one of `ids` wear nothing of their own again.
fn drop_uses(doc: &mut Doc, ids: &[String]) {
    let gone = |v: &Value| v.as_str().is_some_and(|id| ids.iter().any(|x| x == id));
    if let Some(map) = doc.get_mut(ASSIGN_KEY).and_then(Value::as_object_mut) {
        map.retain(|_, v| !gone(v));
    }
    let mut faces: Vec<String> = Vec::new();
    if let Some(map) = doc.get_mut(FACE_KEY).and_then(Value::as_object_mut) {
        faces = map.iter().filter(|(_, v)| gone(v)).map(|(k, _)| k.clone()).collect();
        map.retain(|k, _| !faces.contains(k));
    }
    if let Some(prints) = doc.get_mut(PRINTS_KEY).and_then(Value::as_object_mut) {
        prints.retain(|k, _| !faces.contains(k));
    }
}

/// store.ts removeMaterials: what wears one goes back to the default grey.
pub fn remove(doc: &mut Doc, ids: &[String]) {
    if !library(Some(doc)).iter().any(|m| id_of(m).is_some_and(|id| ids.iter().any(|x| x == id))) {
        return;
    }
    let lib = library_mut(doc);
    super::shader_program::blend::keep_last(lib, ids);
    lib.retain(|m| !id_of(m).is_some_and(|id| ids.iter().any(|x| x == id)));
    drop_uses(doc, ids);
    settle_library(doc);
}

/// store.ts unassignMaterials: the materials stay in the library.
pub fn unassign(doc: &mut Doc, ids: &[String]) {
    library_mut(doc);
    drop_uses(doc, ids);
    settle_library(doc);
}

/// The source id of a material given a different id on import, local to this document.
const IMPORT_ID: &str = "importedMaterialId";

/// `incoming` as [`import`] takes it into `library`, and how many of them write over the material they came from. That
/// one has the id and the name, an id alone is no proof, since it is made of the name a material was first given: any
/// other gets an id of its own, also in the graphs of the file that bring it in.
pub fn placed(library: &[Value], incoming: &[Value]) -> (Vec<Value>, usize) {
    let held: HashMap<&str, &Value> = library.iter().filter_map(|m| Some((id_of(m)?, m))).collect();
    let mut taken: HashSet<String> = library.iter().chain(incoming).filter_map(id_of).map(str::to_string).collect();
    let taken_by_file: HashSet<_> = incoming.iter().filter_map(id_of).collect();
    let mut moved: HashMap<String, String> = HashMap::new();
    let mut updated = 0;
    for m in incoming {
        let Some((id, old)) = id_of(m).and_then(|id| Some((id, held.get(id)?))) else { continue };
        if name_of(m) == name_of(old) || name_of(m) == id {
            updated += 1;
            continue;
        }
        // An earlier import may have given it that id already.
        let again = library.iter().find(|h| {
            h.get(IMPORT_ID).and_then(Value::as_str) == Some(id)
                && name_of(h) == name_of(m)
                && id_of(h).is_some_and(|other| !taken_by_file.contains(other))
        });
        updated += usize::from(again.is_some());
        let new = again.and_then(id_of).map_or_else(|| unique_id(id, &taken), str::to_string);
        taken.insert(new.clone());
        moved.insert(id.to_string(), new);
    }
    let mut rows = incoming.to_vec();
    if !moved.is_empty() {
        for m in &mut rows {
            if let Some(new) = id_of(m).and_then(|id| moved.get(id)) {
                m[IMPORT_ID] = m["id"].take();
                m["id"] = json!(new);
            }
            super::shader_program::blend::follow(m, &moved);
        }
    }
    (rows, updated)
}

/// store.ts importMaterials: merged, not replaced, so no body loses a material the file lacks.
pub fn import(doc: &mut Doc, incoming: &[Value]) {
    if incoming.is_empty() {
        return;
    }
    let lib = library_mut(doc);
    let (rows, _) = placed(lib, incoming);
    let mut at: HashMap<String, usize> =
        lib.iter().enumerate().filter_map(|(i, m)| Some((id_of(m)?.to_string(), i))).collect();
    for m in rows {
        match id_of(&m).and_then(|id| at.get(id)) {
            Some(&i) => lib[i] = m,
            None => {
                at.extend(id_of(&m).map(|id| (id.to_string(), lib.len())));
                lib.push(m);
            }
        }
    }
    settle_library(doc);
}

/// The most materials a library file may bring.
pub const MAX_IMPORT: usize = 2000;

/// Why a library file read short, worded by the panel.
#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    NotJson,
    NoList,
    Skipped { dropped: usize, total: usize },
    TooMany { total: usize },
}

/// materials.ts normalizeMaterial's checks: an object with a usable colour, which is written as `color`, an id and a
/// name, trimmed. Its other fields are kept as they are. True when the id was made here, not read from the file.
fn normalize(raw: &Value, index: usize) -> Option<(Value, bool)> {
    let r = raw.as_object()?;
    let color = ["color", "colour", "hex"].iter().find_map(|k| r.get(*k).and_then(as_hex))?;
    let text = |k: &str| r.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let name = text("name");
    let read = text("id");
    let made = read.is_none();
    let id = read.unwrap_or_else(|| slug_id(name.as_deref().unwrap_or(&format!("material {}", index + 1))));
    let mut out = Map::new();
    out.insert("id".into(), json!(id));
    out.insert("name".into(), json!(name.unwrap_or_else(|| id.clone())));
    out.insert("color".into(), json!(format!("#{color:06x}")));
    for (k, v) in r {
        if !["id", "name", "color", "colour", "hex", IMPORT_ID].contains(&k.as_str()) {
            out.insert(k.clone(), v.clone());
        }
    }
    Some((Value::Object(out), made))
}

/// materials.ts parseLibrary: never fails, a broken file gives the readable materials and why the rest were not. A
/// bare list is read as well as `{"materials": [...]}`. An id made from a name, the file having none, is kept clear of
/// `library`'s ids too, so an import adds it rather than writing over an unrelated material of the same name.
pub fn parse_library(text: &str, library: &[Value]) -> (Vec<Value>, Option<Problem>) {
    let Ok(parsed) = serde_json::from_str::<Value>(text) else { return (Vec::new(), Some(Problem::NotJson)) };
    let rows = match &parsed {
        Value::Array(rows) => rows,
        Value::Object(o) => match o.get("materials") {
            Some(Value::Array(rows)) => rows,
            _ => return (Vec::new(), Some(Problem::NoList)),
        },
        _ => return (Vec::new(), Some(Problem::NoList)),
    };
    if rows.len() > MAX_IMPORT {
        return (Vec::new(), Some(Problem::TooMany { total: rows.len() }));
    }
    let mut own: HashSet<String> = HashSet::new();
    let mut all: HashSet<String> = library.iter().filter_map(id_of).map(str::to_string).collect();
    let mut out: Vec<Value> = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let Some((mut m, made)) = normalize(row, i) else { continue };
        let id = unique_id(id_of(&m).unwrap_or_default(), if made { &all } else { &own });
        m["id"] = json!(id);
        own.insert(id.clone());
        all.insert(id);
        out.push(m);
    }
    let dropped = rows.len() - out.len();
    let problem = (dropped > 0).then_some(Problem::Skipped { dropped, total: rows.len() });
    (out, problem)
}

/// materials.ts serializeLibrary, which [`parse_library`] reads back.
pub fn serialize_library(library: &[Value]) -> String {
    let mut rows = library.to_vec();
    for row in &mut rows {
        if let Some(m) = row.as_object_mut() {
            m.remove(IMPORT_ID);
        }
    }
    serde_json::to_string_pretty(&json!({"version": 1, "materials": rows})).unwrap_or_default()
}

/// Writes the material's node graph, None (the implicit graph) taking the key off.
pub fn set_graph(doc: &mut Doc, material: &str, graph: Option<Value>) -> Result<(), String> {
    let m = entry_mut(doc, material)?;
    // The editor has made the old glitter part of the graph, even if the edit was to remove it.
    if super::shader_graph::legacy_flakes(m.get("flakes")).is_some() {
        m.remove("flakes");
        m.remove("flakeSize");
    }
    match graph {
        Some(g) => m.insert(super::shader_graph::GRAPH_KEY.into(), g),
        None => m.remove(super::shader_graph::GRAPH_KEY),
    };
    settle_library(doc);
    Ok(())
}

/// The body uniform's material rows, see [`gpu`].
pub type Rows = [[f32; 4]; 10];

/// The rows of a body without a material.
pub const NO_ROWS: Rows = [[0.0; 4]; 10];

/// The body uniform's material rows: linear colour with w 1 when it wears one, then metallic, roughness, emission
/// strength and coat, then transmission, IOR, subsurface and alpha, then the scatter tint with w 1 when a glow lights
/// nothing else and 2 more for a sheet with no inside, then the glass's linear absorption colour and its distance, 0 for
/// none, then the thin film's thickness in nm and IOR, the coat's roughness and the diffuse one. Then linear colors with
/// a number each: the sheen's and its roughness, the highlight's and its strength, the coat's and its IOR. Last the
/// sheen's weight, the highlight's stretch, its turn in radians and how far light reaches under the surface in mm.
pub fn gpu(f: Option<&Finish>) -> Rows {
    match f {
        None => NO_ROWS,
        Some(f) => {
            let f = &*f.averaged();
            let [r, g, b, _] = look::linear(f.base_color, 1.0);
            let [sr, sg, sb] = scatter_tint(f);
            [
                [r, g, b, 1.0],
                [f.metallic, f.roughness, f.emission_strength, f.coat_weight],
                [f.transmission_weight * (1.0 - f.metallic), f.ior, f.subsurface_weight, f.alpha],
                [sr, sg, sb, f32::from(row_bits(f))],
                absorb_row(f),
                [f.film_thickness, f.film_ior, f.coat_roughness, f.diffuse_roughness],
                with(sheen_color(f), f.sheen_roughness),
                with(linear(f.specular_color), f.specular_weight),
                with(linear(f.coat_color), f.coat_ior),
                [f.sheen_weight, f.anisotropy, f.anisotropy_rotation.to_radians(), reach(f)],
            ]
        }
    }
}

fn linear(rgb: u32) -> [f32; 3] {
    let [r, g, b, _] = look::linear(rgb, 1.0);
    [r, g, b]
}

fn with([r, g, b]: [f32; 3], w: f32) -> [f32; 4] {
    [r, g, b, w]
}

const DARK_BIT: u8 = 1;
const THIN_BIT: u8 = 2;
/// The sheen takes its color from the base color as drawn, studio.wgsl's SHEEN_OF_BASE.
const SHEEN_BIT: u8 = 4;

fn row_bits(f: &Finish) -> u8 {
    let bits = [
        (!f.casts_light, DARK_BIT),
        (f.thin_walled, THIN_BIT),
        (f.sheen_weight > 0.0 && f.sheen_color.is_none(), SHEEN_BIT),
    ];
    bits.into_iter().filter(|(on, _)| *on).map(|(_, bit)| bit).sum()
}

fn has_bit(rows: &Rows, bit: u8) -> bool {
    rows[3][3] as u8 & bit != 0
}

/// The sheen's linear color, half way from the base color to white unless it has its own.
pub fn sheen_color(f: &Finish) -> [f32; 3] {
    f.sheen_color.map_or_else(|| linear(f.base_color).map(|c| 0.5 * (c + 1.0)), linear)
}

/// How far light goes under the surface in mm, further the more it leans forward.
fn reach(f: &Finish) -> f32 {
    let lean = f.subsurface_direction.clamp(-fundacad_tracer::material::MAX_LEAN, fundacad_tracer::material::MAX_LEAN);
    f.subsurface_radius.into_iter().fold(0.0, f32::max) * f.subsurface_scale / (1.0 - lean)
}

/// A sheet with no inside, which glass neither bends nor absorbs light in.
pub fn thin(rows: &Rows) -> bool {
    has_bit(rows, THIN_BIT)
}

fn absorb_row(f: &Finish) -> [f32; 4] {
    if f.transmission_weight <= 0.0 || f.absorption_distance <= 0.0 {
        return [0.0; 4];
    }
    let [r, g, b, _] = look::linear(f.absorption_color, 1.0);
    [r, g, b, f.absorption_distance]
}

/// The subsurface radius over its largest channel: the colour light takes on the longest way under the surface.
pub fn scatter_tint(f: &Finish) -> [f32; 3] {
    tint(f.subsurface_radius)
}

fn tint(r: [f32; 3]) -> [f32; 3] {
    let top = r[0].max(r[1]).max(r[2]);
    r.map(|c| c / top)
}

/// The scatter radius as the colour its row shows, each channel's reach as that channel's brightness.
pub fn scatter_colour(f: &Finish) -> u32 {
    let [r, g, b] = scatter_channels(f.subsurface_radius);
    (r << 16) | (g << 8) | b
}

fn scatter_channels(radius: [f32; 3]) -> [u32; 3] {
    radius.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u32)
}

/// Sets `subsurfaceRadius` from a colour, each channel to [0.01, 1] in steps of 0.01. A channel the colour leaves as
/// shown keeps its radius, also one past 1. The default leaves the entry.
pub fn set_scatter_colour(doc: &mut Doc, material: &str, rgb: u32) -> Result<(), String> {
    let lib = library_mut(doc);
    let m = lib.iter_mut().find(|m| id_of(m) == Some(material)).and_then(Value::as_object_mut);
    let m = m.ok_or("the material is gone")?;
    let (held, shown) = (radius(m), scatter_channels(radius(m)));
    let r = [16, 8, 0].map(|shift| {
        let (byte, channel) = ((rgb >> shift) & 0xff, 2 - shift / 8);
        if held[channel] > 1.0 && shown[channel] == byte {
            return m["subsurfaceRadius"][channel].as_f64().unwrap_or(1.0);
        }
        ((f64::from(byte) / 255.0).clamp(0.01, 1.0) * 100.0).round() / 100.0
    });
    if r.iter().zip(SUBSURFACE_RADIUS).all(|(a, b)| (a - f64::from(b)).abs() < 1e-6) {
        m.remove("subsurfaceRadius");
    } else {
        m.insert("subsurfaceRadius".into(), Value::Array(r.map(number).to_vec()));
    }
    settle_library(doc);
    Ok(())
}

/// RenderMaterials.vue TINT_DEPTH: the depth a first tint brings, in mm.
pub const TINT_DEPTH: f64 = 20.0;
pub const TINT_DEPTH_RANGE: (f32, f32) = (1.0, 200.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Colour {
    Base,
    /// The glass tint, `attenuationColor`.
    Tint,
    /// The subsurface scatter radius, `subsurfaceRadius`, shown as a colour.
    Scatter,
    /// Cleared, the sheen follows the base color.
    Sheen,
    Highlight,
    Coat,
}

impl Colour {
    pub fn key(self) -> &'static str {
        match self {
            Colour::Base => "color",
            Colour::Tint => "attenuationColor",
            Colour::Scatter => "subsurfaceRadius",
            Colour::Sheen => "sheenColor",
            Colour::Highlight => "specularColor",
            Colour::Coat => "clearcoatColor",
        }
    }

    /// Whether the entry may go without it.
    pub fn clears(self) -> bool {
        matches!(self, Colour::Tint | Colour::Sheen)
    }

    /// Whether the entry `m` holds one that can be cleared.
    pub fn held(self, m: &Value) -> bool {
        self.clears() && m.get(self.key()).and_then(as_hex).is_some()
    }

    /// The color its row shows.
    pub fn shown(self, m: &Value, f: &Finish) -> u32 {
        match self {
            Colour::Base => f.base_color,
            Colour::Tint => shown_tint(m),
            Colour::Scatter => scatter_colour(f),
            Colour::Sheen => f.sheen_color.unwrap_or_else(|| look::srgb(sheen_color(f))),
            Colour::Highlight => f.specular_color,
            Colour::Coat => f.coat_color,
        }
    }
}

/// The tint a glass takes when one is added back after a clear, the tinted glass starter's. A white seed would leave
/// the picker's hue strip doing nothing, as white has no saturation for a hue to show in.
pub const TINT_COLOUR: u32 = 0x2a8f6a;

/// The colour the tint picker shows, [`TINT_COLOUR`] while the entry has no tint so untinted never reads as tinted.
pub fn shown_tint(m: &Value) -> u32 {
    m.get(Colour::Tint.key()).and_then(as_hex).unwrap_or(TINT_COLOUR)
}

fn entry_mut<'a>(doc: &'a mut Doc, material: &str) -> Result<&'a mut Map<String, Value>, String> {
    let lib = library_mut(doc);
    let m = lib.iter_mut().find(|m| id_of(m) == Some(material)).and_then(Value::as_object_mut);
    let m = m.ok_or("the material is gone")?;
    let legacy = m.get("id").and_then(Value::as_str).is_some_and(|id| LEGACY_GLASS.contains(&id));
    // Note: a legacy glass with no transmission key reads as glass, so the first edit pins the migration.
    if legacy && !m.contains_key(Field::Transmission.key()) && unit(m, "opacity", 1.0) < 1.0 {
        m.remove("opacity");
        m.insert(Field::Transmission.key().into(), number(1.0));
    }
    Ok(m)
}

/// Writes a key of the entry, None takes it off.
pub(super) fn set_key(doc: &mut Doc, material: &str, key: &str, v: Option<Value>) -> Result<(), String> {
    let m = entry_mut(doc, material)?;
    match v {
        Some(v) => m.insert(key.into(), v),
        None => m.remove(key),
    };
    settle_library(doc);
    Ok(())
}

/// RenderMaterials.vue set('color' | 'attenuationColor'): a first tint brings [`TINT_DEPTH`] when the entry has no
/// depth, None clears the tint and keeps its depth. A white highlight or coat leaves the entry.
pub fn set_colour(doc: &mut Doc, material: &str, which: Colour, rgb: Option<u32>) -> Result<(), String> {
    if !which.clears() && rgb.is_none() {
        return Err("a material keeps its color".into());
    }
    if which == Colour::Scatter {
        return set_scatter_colour(doc, material, rgb.unwrap_or_default());
    }
    let m = entry_mut(doc, material)?;
    match rgb {
        Some(0xffffff) if matches!(which, Colour::Highlight | Colour::Coat) => {
            m.remove(which.key());
        }
        Some(c) => {
            m.insert(which.key().into(), json!(format!("#{:06x}", c & 0xff_ffff)));
            if which == Colour::Base {
                m.remove("colour");
                m.remove("hex");
            } else if which == Colour::Tint && ranged(m, "attenuationDistance", 0.0, (0.0, f32::MAX)) <= 0.0 {
                m.insert("attenuationDistance".into(), number(TINT_DEPTH));
            }
        }
        None => {
            m.remove(which.key());
        }
    }
    settle_library(doc);
    Ok(())
}

/// A switch at its default leaves the entry.
pub fn set_flag(doc: &mut Doc, material: &str, flag: Flag, on: bool) -> Result<(), String> {
    set_key(doc, material, flag.key(), (on != flag.default()).then(|| json!(on)))
}

pub const REACH_RANGE: (f32, f32) = (0.01, 1.0);

/// Sets how far one of red, green and blue goes under the surface, as a share of `subsurfaceScale`.
pub fn set_reach(doc: &mut Doc, material: &str, channel: usize, v: f32) -> Result<(), String> {
    let mut r = radius(entry_mut(doc, material)?).map(f64::from);
    r[channel] = f64::from(v.clamp(REACH_RANGE.0, REACH_RANGE.1));
    let r = r.map(|c| (c * 100.0).round() / 100.0);
    let default = r.iter().zip(SUBSURFACE_RADIUS).all(|(a, b)| (a - f64::from(b)).abs() < 1e-6);
    let v = (!default).then(|| Value::Array(r.map(number).to_vec()));
    set_key(doc, material, Colour::Scatter.key(), v)
}

/// A well known soft material the subsurface section offers.
pub struct Soft {
    pub key: &'static str,
    pub color: u32,
    pub radius: [f64; 3],
    pub mm: f32,
}

impl Soft {
    /// Whether `f` is this one.
    pub fn is(&self, f: &Finish) -> bool {
        let radius = self.radius.iter().zip(f.subsurface_radius).all(|(a, b)| (*a as f32 - b).abs() < 1e-3);
        f.base_color == self.color && f.subsurface_weight > 0.0 && radius && (f.subsurface_scale - self.mm).abs() < 1e-3
    }
}

/// Clear materials by how strongly they bend light, the key of their name and their index of refraction.
pub const CLEAR: [(&str, f32); 4] = [("water", 1.33), ("glass", 1.5), ("crystal", 2.0), ("diamond", 2.42)];

pub const SOFT: [Soft; 5] = [
    Soft { key: "skin", color: 0xd0b19e, radius: [1.0, 0.35, 0.23], mm: 4.8 },
    Soft { key: "wax", color: 0xf1e4c6, radius: [1.0, 0.7, 0.4], mm: 1.5 },
    Soft { key: "milk", color: 0xf5f1e2, radius: [0.79, 1.0, 0.55], mm: 3.2 },
    Soft { key: "marble", color: 0xd4cfc6, radius: [1.0, 0.65, 0.46], mm: 8.5 },
    Soft { key: "jade", color: 0x6fb58a, radius: [0.45, 1.0, 0.6], mm: 2.0 },
];

/// Turns the material into `soft` and leaves its surface as it is. Neither metal nor glass shows it, so it stops being one.
pub fn set_soft(doc: &mut Doc, material: &str, soft: &Soft) -> Result<(), String> {
    set_colour(doc, material, Colour::Base, Some(soft.color))?;
    set_field(doc, material, Field::Metallic, 0.0)?;
    set_field(doc, material, Field::Transmission, 0.0)?;
    set_field(doc, material, Field::Subsurface, 1.0)?;
    set_field(doc, material, Field::SubsurfaceScale, soft.mm)?;
    set_field(doc, material, Field::SubsurfaceDirection, 0.0)?;
    set_key(doc, material, Colour::Scatter.key(), Some(Value::Array(soft.radius.map(number).to_vec())))
}

/// The tint depth slider: whole mm in [`TINT_DEPTH_RANGE`].
pub fn set_tint_depth(doc: &mut Doc, material: &str, mm: f32) -> Result<(), String> {
    let (lo, hi) = TINT_DEPTH_RANGE;
    let m = entry_mut(doc, material)?;
    m.insert("attenuationDistance".into(), number(f64::from(mm.clamp(lo, hi)).round()));
    settle_library(doc);
    Ok(())
}

/// Drawn after the opaque bodies, blended over them.
pub fn see_through(rows: &Rows) -> bool {
    rows[0][3] > 0.5 && (rows[2][0] > 0.0 || rows[2][3] < 1.0)
}

/// GlowMask's rule: only a face with Emission blooms in the realtime view.
pub fn glows(rows: &Rows) -> bool {
    rows[0][3] > 0.5 && rows[1][2] > 0.0
}

/// A glow that lights the scene around it, as the tracer's `no_light` leaves out the rest.
pub fn lights_others(rows: &Rows) -> bool {
    glows(rows) && !has_bit(rows, DARK_BIT)
}

/// The mean light a face sends on the scene around it, None when it sends none. A graph that drives the emission as a
/// color lights in that color, however dark the material's own is.
pub fn radiance(rows: &Rows, graph: Option<&super::shader_program::Program>) -> Option<glam::Vec3> {
    use glam::Vec3;
    let glow = graph.and_then(|g| g.1.mean(super::shader_mean::GLOW)).map(Vec3::from);
    lights_others(rows).then(|| glow.unwrap_or(Vec3::new(rows[0][0], rows[0][1], rows[0][2]) * rows[1][2]))
}

#[derive(Default)]
struct Cache {
    library: Option<Value>,
    assigned: Option<Value>,
    slots: Option<Value>,
    palette: Option<Value>,
    ids: Vec<String>,
    pictures: u64,
    out: Vec<Option<Finish>>,
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::new(Cache::default());
}

/// The finish of each body in `ids` in its [`paint`](super::paint), read again only when the library, the
/// assignments, the slots or the bodies change, or a picture lands.
pub fn per_body<'a>(doc: Option<&Doc>, ids: impl Iterator<Item = &'a str>) -> Vec<Option<Finish>> {
    let ids: Vec<&str> = ids.collect();
    let key = |k: &str| doc.and_then(|d| d.get(k));
    let (library, assigned) = (key(LIBRARY_KEY), key(ASSIGN_KEY));
    let (slots, palette) = (key(super::paint::COLORS_KEY), key(super::paint::PALETTE_KEY));
    let pictures = super::pictures::revision();
    CACHE.with_borrow_mut(|c| {
        let same = c.pictures == pictures
            && c.library.as_ref() == library
            && c.assigned.as_ref() == assigned
            && c.slots.as_ref() == slots
            && c.palette.as_ref() == palette
            && c.pictures == pictures
            && c.ids.iter().eq(ids.iter());
        if !same {
            let worn = doc.map(finishes).unwrap_or_default();
            c.out = ids.iter().map(|id| super::paint::shown(doc, &worn, id)).collect();
            c.library = library.cloned();
            c.assigned = assigned.cloned();
            c.slots = slots.cloned();
            c.palette = palette.cloned();
            c.pictures = pictures;
            c.ids = ids.iter().map(|s| s.to_string()).collect();
            c.pictures = pictures;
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
    let kind = if f.emission_strength > 0.0 {
        Some("lit")
    } else if f.alpha < 1.0 || f.transmission_weight > 0.0 {
        Some("transparent")
    } else if f.metallic >= 0.5 {
        Some("metallic")
    } else {
        None
    };
    (gloss, kind)
}

impl super::Viewport {
    pub fn clear_face_materials(&mut self, bodies: Vec<String>, cx: &mut gpui::Context<Self>) {
        let label = crate::i18n::t("render.tab.material");
        let edited = self.edit_step(
            None,
            Some(label),
            move |d| {
                clear_faces(d, &bodies);
                Ok(())
            },
            cx,
        );
        if let Err(e) = edited {
            log::warn!("material: faces not cleared: {e}");
        }
    }

    /// Each scene body's dressed faces and their finishes, in scene order, where the build on screen has them.
    pub(super) fn face_finishes(&self) -> Vec<Vec<(u32, Finish)>> {
        self.face_finishes_cached(|| self.read_face_finishes())
    }

    fn read_face_finishes(&self) -> Vec<Vec<(u32, Finish)>> {
        let Some(doc) = self.doc().filter(|d| d.contains_key(FACE_KEY)) else { return Vec::new() };
        let lib = library(Some(doc));
        let by_id: HashMap<&str, Finish> = lib.iter().filter_map(|m| Some((id_of(m)?, finish_in(m, &lib)?))).collect();
        let worn = self.worn_faces();
        let finishes = |b: &super::scene::SceneBody| {
            let faces = worn.get(b.source.id.as_str()).map_or(&[][..], Vec::as_slice);
            faces.iter().filter_map(|(face, id)| Some((*face, by_id.get(id.as_str())?.clone()))).collect()
        };
        self.scene.bodies.iter().map(finishes).collect()
    }

    /// The finish of each scene body, in scene order, then of each prop shown.
    pub(super) fn body_finishes(&self) -> Vec<Option<Finish>> {
        per_body(self.doc(), self.drawn_ids())
    }
}
