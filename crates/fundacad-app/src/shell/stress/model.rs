//! FundaCAD 1's ui/stress.ts set-up half: the study the panel edits, read from and saved to the document's `stress`
//! key, and the `stress` request the engine takes from it.

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;

use fundacad_core::stress_materials::{find, made_as, Made, StressMaterial};
use serde_json::{json, Map, Value};

use crate::i18n::{t, tr};

pub type Vec3 = [f64; 3];

/// Standard gravity, m/s2, what Own weight applies.
pub const GRAVITY: f64 = 9.81;
pub const CUSTOM: &str = "Custom";

/// FundaCAD 1's STUDY_DEFAULTS.
pub mod defaults {
    pub const FORCE: f64 = 100.;
    pub const PRESSURE: f64 = 0.1;
    pub const CUSTOM: [f64; 3] = [0., 0., -1.];
    pub const MATERIAL: &str = "PLA";
    pub const E: f64 = 2000.;
    pub const NU: f64 = 0.35;
    pub const YIELD: f64 = 40.;
    pub const DENSITY: f64 = 1.2;
    /// mm, a spot's radius when the file's is not a size.
    pub const RADIUS: f64 = 5.;
}

pub fn preset(name: &str) -> Option<&'static StressMaterial> {
    find(name).filter(|_| name != CUSTOM)
}

/// Note: the engine answers "aluminum 6061-T6", the study keeps the old spelling so earlier versions read it.
pub fn stored_name(name: &str) -> &str {
    match find(name).map_or(name, |m| m.name) {
        "aluminum 6061-T6" => "aluminium 6061-T6",
        other => other,
    }
}

/// The materials to pick from for a part made as `made`, as a study stores them.
pub fn materials(made: Option<Made>) -> Vec<&'static str> {
    let fits = |m: Made| made_as(m).map(|x| stored_name(x.name));
    match made {
        Some(m) => fits(m).chain([CUSTOM]).collect(),
        None => vec![CUSTOM],
    }
}

/// Printed first, as before a study said how the part is made.
fn made_of(name: &str) -> Option<Made> {
    preset(name).and_then(|m| m.made.first().copied())
}

pub fn made_label(made: Made) -> String {
    t(&format!("stress.made.{}", made.word()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupportKind {
    Fixed,
    Pinned,
    Slider,
}

impl SupportKind {
    pub const ALL: [SupportKind; 3] = [SupportKind::Fixed, SupportKind::Pinned, SupportKind::Slider];

    pub fn word(self) -> &'static str {
        match self {
            SupportKind::Fixed => "fixed",
            SupportKind::Pinned => "pinned",
            SupportKind::Slider => "slider",
        }
    }

    pub fn label(self) -> String {
        t(&format!("stress.support.{}", self.word()))
    }

    pub fn hint(self) -> String {
        t(&format!("stress.support.{}Hint", self.word()))
    }

    /// The mark tint beside the row.
    pub fn color(self) -> u32 {
        match self {
            SupportKind::Fixed => 0x4ac6ff,
            SupportKind::Pinned => 0xc58cff,
            SupportKind::Slider => 0x5fd68e,
        }
    }

    fn of(word: &str) -> SupportKind {
        Self::ALL.into_iter().find(|k| k.word() == word).unwrap_or(SupportKind::Fixed)
    }
}

pub const LOAD_COLOR: u32 = 0xff9a2e;
pub const GRAVITY_COLOR: u32 = 0xffc83d;

/// Z is up and the front view looks along +Y.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    NegZ,
    PosZ,
    PosX,
    NegX,
    PosY,
    NegY,
}

impl Axis {
    pub const ALL: [Axis; 6] = [Axis::NegZ, Axis::PosZ, Axis::PosX, Axis::NegX, Axis::PosY, Axis::NegY];

    pub fn word(self) -> &'static str {
        match self {
            Axis::NegZ => "-Z",
            Axis::PosZ => "+Z",
            Axis::PosX => "+X",
            Axis::NegX => "-X",
            Axis::PosY => "+Y",
            Axis::NegY => "-Y",
        }
    }

    pub fn label(self) -> String {
        t(match self {
            Axis::NegZ => "stress.dir.down",
            Axis::PosZ => "stress.dir.up",
            Axis::PosX => "stress.dir.right",
            Axis::NegX => "stress.dir.left",
            Axis::PosY => "stress.dir.back",
            Axis::NegY => "stress.dir.front",
        })
    }

    pub fn vec(self) -> Vec3 {
        match self {
            Axis::NegZ => [0., 0., -1.],
            Axis::PosZ => [0., 0., 1.],
            Axis::PosX => [1., 0., 0.],
            Axis::NegX => [-1., 0., 0.],
            Axis::PosY => [0., 1., 0.],
            Axis::NegY => [0., -1., 0.],
        }
    }

    pub fn opposite(self) -> Axis {
        match self {
            Axis::NegZ => Axis::PosZ,
            Axis::PosZ => Axis::NegZ,
            Axis::PosX => Axis::NegX,
            Axis::NegX => Axis::PosX,
            Axis::PosY => Axis::NegY,
            Axis::NegY => Axis::PosY,
        }
    }

    fn of(word: &str) -> Option<Axis> {
        Self::ALL.into_iter().find(|a| a.word() == word)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Into,
    Axis(Axis),
    Custom,
}

impl Direction {
    pub fn all() -> impl Iterator<Item = Direction> {
        std::iter::once(Direction::Into).chain(Axis::ALL.map(Direction::Axis)).chain([Direction::Custom])
    }

    pub fn word(self) -> &'static str {
        match self {
            Direction::Into => "into",
            Direction::Axis(a) => a.word(),
            Direction::Custom => "custom",
        }
    }

    pub fn label(self) -> String {
        match self {
            Direction::Into => t("stress.dir.into"),
            Direction::Axis(a) => a.label(),
            Direction::Custom => t("stress.dir.custom"),
        }
    }

    pub(super) fn of(word: &str) -> Direction {
        match word {
            "custom" => Direction::Custom,
            w => Axis::of(w).map_or(Direction::Into, Direction::Axis),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadKind {
    Force,
    Pressure,
}

/// One selector's share of "into the face": its summed area-weighted outward normal and its area. None when the
/// selector says nothing of its normal.
pub type Facing = Option<(Vec3, f64)>;

/// The selectors the engine gets, with what the panel knows of each one's facing. Facings are never saved.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FaceSet {
    pub selectors: Vec<Value>,
    pub facings: Vec<Facing>,
}

impl FaceSet {
    /// A saved set, each facing read off its selector where it carries one.
    pub fn of_selectors(selectors: Vec<Value>) -> FaceSet {
        let facings = selectors.iter().map(facing_of).collect();
        FaceSet { selectors, facings }
    }

    pub fn len(&self) -> usize {
        self.selectors.len()
    }
}

fn vec3(v: Option<&Value>) -> Option<Vec3> {
    let a = v?.as_array()?;
    if a.len() != 3 {
        return None;
    }
    let n: Vec<f64> = a.iter().filter_map(Value::as_f64).filter(|x| x.is_finite()).collect();
    (n.len() == 3).then(|| [n[0], n[1], n[2]])
}

fn facing_of(sel: &Value) -> Facing {
    let scaled = |n: Vec3, a: f64| Some((n.map(|c| c * a), a));
    match sel.get("by").and_then(Value::as_str)? {
        "match" => {
            let fp = sel.get("fp")?;
            let area = fp.get("area").and_then(Value::as_f64).filter(|a| a.is_finite() && *a > 0.).unwrap_or(1.);
            scaled(vec3(fp.get("normal"))?, area)
        }
        "tracked" => scaled(vec3(sel.get("normal"))?, 1.),
        "normal" => scaled(vec3(sel.get("dir"))?, 1.),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Support {
    pub id: u32,
    pub kind: SupportKind,
    pub faces: FaceSet,
    /// Spots as saved, `{at, radius, normal?}`. Placing and sizing them is the view's job.
    pub spots: Vec<Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Load {
    pub id: u32,
    pub kind: LoadKind,
    pub faces: FaceSet,
    pub spots: Vec<Value>,
    /// N, the total over the load's faces. NaN while its field does not read as a number.
    pub force: f64,
    pub direction: Direction,
    pub custom: Vec3,
    /// MPa, pushing into the surface.
    pub pressure: f64,
}

/// How closely the run looks at the part, the engine's `refine`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Detail {
    Coarse,
    #[default]
    Standard,
    Fine,
}

impl Detail {
    pub const ALL: [Detail; 3] = [Detail::Coarse, Detail::Standard, Detail::Fine];
    /// FundaCAD 1's FINE_MAX_ELEMENTS.
    const FINE_ELEMENTS: u32 = 60_000;

    /// What a study and a request say, nothing for Standard.
    fn word(self) -> Option<&'static str> {
        match self {
            Detail::Coarse => Some("off"),
            Detail::Standard => None,
            Detail::Fine => Some("fine"),
        }
    }

    pub fn label(self) -> String {
        t(match self {
            Detail::Coarse => "stress.mesh.coarse",
            Detail::Standard => "stress.mesh.standard",
            Detail::Fine => "stress.mesh.fine",
        })
    }

    fn of(word: Option<&str>) -> Detail {
        Self::ALL.into_iter().find(|d| d.word() == word).unwrap_or_default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gravity {
    pub on: bool,
    pub direction: Axis,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CustomMaterial {
    pub e: f64,
    pub nu: f64,
    pub yield_: f64,
    pub density: f64,
    /// Elongation at break in %, None while it is not known. NaN while its field does not read as a number.
    pub elongation: Option<f64>,
}

/// The layers of a printed part.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Layers {
    pub on: bool,
    /// Which way they stack, None until it is picked.
    pub direction: Option<Axis>,
}

impl Layers {
    /// The ways to pick from, as an upside down stack is the same one.
    pub const WAYS: [Axis; 3] = [Axis::PosZ, Axis::PosX, Axis::PosY];
}

#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    pub body: Option<String>,
    pub supports: Vec<Support>,
    pub loads: Vec<Load>,
    pub gravity: Gravity,
    /// None in a study from before it was asked, which runs as it did then.
    pub made: Option<Made>,
    pub layers: Layers,
    /// A preset's name or [`CUSTOM`].
    pub material: String,
    pub custom: CustomMaterial,
    pub detail: Detail,
    /// Element size in mm, None for the engine's own. NaN while its field does not read as a number.
    pub size: Option<f64>,
}

pub fn new_support(id: u32) -> Support {
    Support { id, kind: SupportKind::Fixed, faces: FaceSet::default(), spots: Vec::new() }
}

pub fn new_load(id: u32) -> Load {
    Load {
        id,
        kind: LoadKind::Force,
        faces: FaceSet::default(),
        spots: Vec::new(),
        force: defaults::FORCE,
        direction: Direction::Into,
        custom: defaults::CUSTOM,
        pressure: defaults::PRESSURE,
    }
}

fn num(v: Option<&Value>, fallback: f64) -> f64 {
    v.and_then(Value::as_f64).filter(|x| x.is_finite()).unwrap_or(fallback)
}

fn kept(v: f64, fallback: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

fn list(v: Option<&Value>) -> Vec<Value> {
    v.and_then(Value::as_array).cloned().unwrap_or_default()
}

fn saved_spots(v: Option<&Value>) -> Vec<Value> {
    let mut spots = list(v);
    for s in spots.iter_mut().filter(|s| spot_radius(s).is_none()) {
        if let Some(m) = s.as_object_mut() {
            m.insert("radius".into(), json!(defaults::RADIUS));
        }
    }
    spots
}

fn row_id(v: &Value, i: usize) -> u32 {
    v.get("id").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()).filter(|n| *n > 0).unwrap_or(i as u32 + 1)
}

/// The panel addresses rows by id, so a file with repeats is renumbered from 1 rather than refused.
fn unique_ids<T>(rows: &mut [T], id: impl Fn(&mut T) -> &mut u32) {
    let mut seen = std::collections::HashSet::new();
    if rows.iter_mut().all(|r| seen.insert(*id(r))) {
        return;
    }
    for (i, r) in rows.iter_mut().enumerate() {
        *id(r) = i as u32 + 1;
    }
}

impl Setup {
    pub fn new(body: Option<String>) -> Setup {
        Setup {
            body,
            supports: vec![new_support(1)],
            loads: vec![new_load(1)],
            gravity: Gravity { on: false, direction: Axis::NegZ },
            made: Some(Made::Printed),
            layers: Layers { on: true, direction: None },
            material: defaults::MATERIAL.to_string(),
            custom: CustomMaterial {
                e: defaults::E,
                nu: defaults::NU,
                yield_: defaults::YIELD,
                density: defaults::DENSITY,
                elongation: None,
            },
            detail: Detail::Standard,
            size: None,
        }
    }

    /// FundaCAD 1's setupFromStudy: the study saved under the document's `stress` key, a missing value its default.
    pub fn from_study(study: &Value) -> Setup {
        let base = Setup::new(None);
        let mut supports: Vec<Support> = list(study.get("supports"))
            .iter()
            .enumerate()
            .map(|(i, s)| Support {
                id: row_id(s, i),
                kind: SupportKind::of(s.get("type").and_then(Value::as_str).unwrap_or("fixed")),
                faces: FaceSet::of_selectors(list(s.get("faces"))),
                spots: saved_spots(s.get("spots")),
            })
            .collect();
        let mut loads: Vec<Load> = list(study.get("loads"))
            .iter()
            .enumerate()
            .map(|(i, l)| Load {
                id: row_id(l, i),
                kind: match l.get("kind").and_then(Value::as_str) {
                    Some("pressure") => LoadKind::Pressure,
                    _ => LoadKind::Force,
                },
                faces: FaceSet::of_selectors(list(l.get("faces"))),
                spots: saved_spots(l.get("spots")),
                force: num(l.get("force"), defaults::FORCE),
                direction: Direction::of(l.get("direction").and_then(Value::as_str).unwrap_or("into")),
                custom: vec3(l.get("custom")).unwrap_or(defaults::CUSTOM),
                pressure: num(l.get("pressure"), defaults::PRESSURE),
            })
            .collect();
        unique_ids(&mut supports, |s| &mut s.id);
        unique_ids(&mut loads, |l| &mut l.id);
        let g = study.get("gravity");
        let c = study.get("custom");
        let layers = study.get("layers");
        Setup {
            body: study.get("body").and_then(Value::as_str).map(str::to_string),
            supports,
            loads,
            gravity: Gravity {
                on: g.and_then(|g| g.get("on")).and_then(Value::as_bool).unwrap_or(false),
                direction: g
                    .and_then(|g| g.get("direction"))
                    .and_then(Value::as_str)
                    .and_then(Axis::of)
                    .unwrap_or(Axis::NegZ),
            },
            made: study.get("made").and_then(Value::as_str).and_then(Made::of),
            layers: Layers {
                on: layers.and_then(|l| l.get("on")).and_then(Value::as_bool).unwrap_or(false),
                direction: layers.and_then(|l| l.get("direction")).and_then(Value::as_str).and_then(Axis::of),
            },
            material: stored_name(study.get("material").and_then(Value::as_str).unwrap_or(defaults::MATERIAL))
                .to_string(),
            custom: CustomMaterial {
                e: num(c.and_then(|c| c.get("E")), base.custom.e),
                nu: num(c.and_then(|c| c.get("nu")), base.custom.nu),
                yield_: num(c.and_then(|c| c.get("yield")), base.custom.yield_),
                density: num(c.and_then(|c| c.get("density")), base.custom.density),
                elongation: c.and_then(|c| c.get("elongation")).and_then(Value::as_f64).filter(|e| *e > 0.),
            },
            detail: Detail::of(study.get("refine").and_then(Value::as_str)),
            size: study.get("size").and_then(Value::as_f64).filter(|s| s.is_finite() && *s > 0.),
        }
    }

    /// FundaCAD 1 drops a study whose rows are not lists, and the panel starts afresh.
    pub fn readable(study: &Value) -> bool {
        study.get("supports").is_some_and(Value::is_array) && study.get("loads").is_some_and(Value::is_array)
    }

    /// FundaCAD 1's studyFromSetup: a field that does not read as a number is saved as its default.
    pub fn to_study(&self) -> Value {
        let spots = |m: &mut Map<String, Value>, s: &[Value]| {
            let kept: Vec<Value> = s
                .iter()
                .filter(|s| s.get("radius").and_then(Value::as_f64).is_some_and(|r| r.is_finite() && r > 0.))
                .cloned()
                .collect();
            if !kept.is_empty() {
                m.insert("spots".into(), Value::Array(kept));
            }
        };
        let supports: Vec<Value> = self
            .supports
            .iter()
            .map(|x| {
                let mut m = Map::new();
                m.insert("id".into(), json!(x.id));
                m.insert("type".into(), json!(x.kind.word()));
                m.insert("faces".into(), Value::Array(x.faces.selectors.clone()));
                spots(&mut m, &x.spots);
                Value::Object(m)
            })
            .collect();
        let loads: Vec<Value> = self
            .loads
            .iter()
            .map(|l| {
                let mut m = Map::new();
                m.insert("id".into(), json!(l.id));
                m.insert("kind".into(), json!(if l.kind == LoadKind::Pressure { "pressure" } else { "force" }));
                m.insert("faces".into(), Value::Array(l.faces.selectors.clone()));
                spots(&mut m, &l.spots);
                m.insert("force".into(), json!(kept(l.force, defaults::FORCE)));
                m.insert("direction".into(), json!(l.direction.word()));
                let c = std::array::from_fn::<f64, 3, _>(|k| kept(l.custom[k], defaults::CUSTOM[k]));
                m.insert("custom".into(), json!(c));
                m.insert("pressure".into(), json!(kept(l.pressure, defaults::PRESSURE)));
                Value::Object(m)
            })
            .collect();
        let mut study = json!({
            "body": self.body,
            "supports": supports,
            "loads": loads,
            "gravity": {"on": self.gravity.on, "direction": self.gravity.direction.word()},
            "material": self.material,
            "custom": {
                "E": kept(self.custom.e, defaults::E),
                "nu": kept(self.custom.nu, defaults::NU),
                "yield": kept(self.custom.yield_, defaults::YIELD),
                "density": kept(self.custom.density, defaults::DENSITY),
            },
            "size": self.size.filter(|s| s.is_finite() && *s > 0.),
        });
        if let Some(e) = self.custom.elongation.filter(|e| e.is_finite() && *e > 0.) {
            study["custom"]["elongation"] = json!(e);
        }
        if let Some(word) = self.detail.word() {
            study["refine"] = json!(word);
        }
        if let Some(made) = self.made {
            study["made"] = json!(made.word());
            study["layers"] = json!({"on": self.layers.on, "direction": self.layers.direction.map(Axis::word)});
        }
        study
    }

    /// How the part is made, for a study that does not say from its material.
    pub fn made_shown(&self) -> Option<Made> {
        self.made.or_else(|| made_of(&self.material))
    }

    /// A material made that way comes with it when the one picked is not.
    pub fn set_made(&mut self, made: Made) {
        self.made = Some(made);
        let have = materials(Some(made));
        if !have.contains(&self.material.as_str()) {
            self.material = have[0].to_string();
        }
    }

    /// The layers lie in the body, so another body asks for their way again.
    pub fn set_body(&mut self, body: Option<String>) {
        if self.body.is_some() && self.body != body {
            self.layers.direction = None;
        }
        self.body = body;
    }

    pub fn layered(&self) -> bool {
        self.made == Some(Made::Printed) && self.layers.on
    }

    /// The load rows a request carries, in its order. Its own weight is a load, so a body under gravity alone is a
    /// study, and the blank row a fresh panel starts with is no load at all then.
    pub fn sent_loads(&self) -> Vec<usize> {
        (0..self.loads.len()).filter(|i| !self.gravity.on || !untouched(&self.loads[*i])).collect()
    }

    pub fn next_support_id(&self) -> u32 {
        self.supports.iter().map(|s| s.id).max().unwrap_or(0) + 1
    }

    pub fn next_load_id(&self) -> u32 {
        self.loads.iter().map(|l| l.id).max().unwrap_or(0) + 1
    }

    pub fn add_support(&mut self) {
        let id = self.next_support_id();
        self.supports.push(new_support(id));
    }

    pub fn add_load(&mut self) {
        let id = self.next_load_id();
        self.loads.push(new_load(id));
    }

    /// The last support stays: a study is never without one.
    pub fn remove_support(&mut self, id: u32) {
        if self.supports.len() > 1 {
            self.supports.retain(|s| s.id != id);
        }
    }

    pub fn remove_load(&mut self, id: u32) {
        self.loads.retain(|l| l.id != id);
    }

    /// The setup a result ran with, in one line.
    pub fn summary(&self) -> String {
        tr!(
            "stress.result.ranWith",
            supports = self.supports.len(),
            loads = self.loads.len(),
            gravity = if self.gravity.on { "on" } else { "off" },
            direction = self.gravity.direction.word(),
            material = material_label(&self.material),
            layers = self.layers.direction.filter(|_| self.layered()).map_or("off", Axis::word),
        )
    }

    /// FundaCAD 1's buildStressRequest: the `stress` op's fields, or the first thing in the way.
    pub fn request(&self) -> Result<Map<String, Value>, String> {
        let body = self.body.as_deref().ok_or_else(|| t("stress.request.noBody"))?;
        if self.supports.is_empty() {
            return Err(t("stress.request.noSupport"));
        }
        let mut supports = Vec::new();
        for (i, x) in self.supports.iter().enumerate() {
            let which = Owner("support", if self.supports.len() > 1 { i + 1 } else { 0 });
            let mut area = area_of(&x.faces, &x.spots, which)?;
            if !x.spots.is_empty() && x.kind != SupportKind::Fixed {
                return Err(which.say("stress.request.spotNotFixed", &[("type", x.kind.word().into())]));
            }
            area.insert("type".into(), json!(x.kind.word()));
            supports.push(Value::Object(area));
        }
        let rows = self.sent_loads();
        if rows.is_empty() && !self.gravity.on {
            return Err(t("stress.request.noLoad"));
        }
        let mut loads = Vec::new();
        for i in rows {
            let l = &self.loads[i];
            let which = Owner("load", if self.loads.len() > 1 { i + 1 } else { 0 });
            let mut area = area_of(&l.faces, &l.spots, which)?;
            match l.kind {
                LoadKind::Pressure => {
                    if !l.pressure.is_finite() || l.pressure == 0. {
                        return Err(which.say("stress.request.noPressure", &[]));
                    }
                    area.insert("pressure".into(), json!(l.pressure));
                }
                LoadKind::Force => {
                    if !l.force.is_finite() || l.force == 0. {
                        return Err(which.say("stress.request.noForce", &[]));
                    }
                    let v = force_vector(l).map_err(|why| which.say(why.key(), &why.args()))?;
                    area.insert("force".into(), json!(v.map(round_force)));
                }
            }
            loads.push(Value::Object(area));
        }
        let material = match self.material.as_str() {
            CUSTOM => {
                let c = self.custom;
                if !(c.e.is_finite() && c.e > 0.) {
                    return Err(t("stress.request.modulus"));
                }
                if !(c.nu.is_finite() && (0. ..0.5).contains(&c.nu)) {
                    return Err(t("stress.request.poisson"));
                }
                if !(c.yield_.is_finite() && c.yield_ > 0.) {
                    return Err(t("stress.request.yield"));
                }
                let density = c.density.is_finite() && c.density > 0.;
                if self.gravity.on && !density {
                    return Err(t("stress.request.density"));
                }
                if c.elongation.is_some_and(|e| !(e.is_finite() && e > 0.)) {
                    return Err(t("stress.request.elongation"));
                }
                let mut m = json!({"E": c.e, "nu": c.nu, "yield": c.yield_, "name": CUSTOM});
                if density {
                    m["density"] = json!(c.density);
                }
                if let Some(e) = c.elongation {
                    m["elongation"] = json!(e);
                }
                m
            }
            name if preset(name).is_some() => json!(name),
            name => return Err(tr!("stress.request.material", name = name)),
        };
        let mut out = Map::new();
        out.insert("body".into(), json!(body));
        out.insert("supports".into(), Value::Array(supports));
        out.insert("loads".into(), Value::Array(loads));
        out.insert("material".into(), material);
        if let Some(made) = self.made {
            out.insert("made".into(), json!(made.word()));
        }
        if self.layered() {
            let way = self.layers.direction.ok_or_else(|| t("stress.request.layers"))?;
            out.insert("layers".into(), json!(way.vec()));
        }
        if self.gravity.on {
            out.insert("gravity".into(), json!(gravity_vector(self.gravity.direction)));
        }
        if let Some(word) = self.detail.word() {
            out.insert("refine".into(), json!(word));
        }
        if self.detail == Detail::Fine {
            out.insert("maxElements".into(), json!(Detail::FINE_ELEMENTS));
        }
        if let Some(size) = self.size {
            if !(size.is_finite() && size > 0.) {
                return Err(t("stress.request.size"));
            }
            out.insert("size".into(), json!(size));
        }
        Ok(out)
    }
}

/// Which row a message is about, as `owner` and `i` of a `stress.request` line, 0 when it is the only one.
#[derive(Clone, Copy)]
struct Owner(&'static str, usize);

impl Owner {
    fn say(self, key: &str, more: &[(&str, crate::i18n::Arg)]) -> String {
        let mut args = vec![("owner", self.0.into()), ("i", self.1.into())];
        args.extend(more.iter().map(|(k, v)| (*k, v.clone())));
        crate::i18n::t_with(key, &args)
    }
}

/// The display name of a material, which is stored by its English name.
pub fn material_label(name: &str) -> String {
    match stored_name(name) {
        CUSTOM => t("stress.material.custom"),
        "standard resin" => t("stress.material.resin"),
        "tough resin" => t("stress.material.toughResin"),
        "ABS-like resin" => t("stress.material.absResin"),
        "flexible resin" => t("stress.material.flexibleResin"),
        "stainless steel 304" => t("stress.material.stainless"),
        "brass CW614N" => t("stress.material.brass"),
        "aluminium 6061-T6" => t("stress.material.aluminium"),
        "steel S235" => t("stress.material.steel"),
        "PA12 nylon" => t("stress.material.pa12"),
        other => other.to_string(),
    }
}

/// A load row as a fresh panel adds it, never touched.
fn untouched(l: &Load) -> bool {
    l.faces.selectors.is_empty()
        && l.spots.is_empty()
        && l.kind == LoadKind::Force
        && l.force == defaults::FORCE
        && l.direction == Direction::Into
        && l.pressure == defaults::PRESSURE
        && l.custom == defaults::CUSTOM
}

fn spot_radius(s: &Value) -> Option<f64> {
    s.get("radius").and_then(Value::as_f64).filter(|r| r.is_finite() && *r > 0.)
}

/// What a row holds or pushes on, as the engine takes it.
fn area_of(faces: &FaceSet, spots: &[Value], which: Owner) -> Result<Map<String, Value>, String> {
    if faces.selectors.is_empty() && spots.is_empty() {
        return Err(which.say("stress.request.noFaces", &[]));
    }
    let mut m = Map::new();
    if !faces.selectors.is_empty() {
        m.insert("faces".into(), Value::Array(faces.selectors.clone()));
    }
    if !spots.is_empty() {
        let mut out = Vec::new();
        for s in spots {
            let (Some(at), Some(radius)) = (vec3(s.get("at")), spot_radius(s)) else {
                return Err(which.say("stress.request.spotRadius", &[]));
            };
            out.push(json!({"at": at, "radius": radius}));
        }
        m.insert("spots".into(), Value::Array(out));
    }
    Ok(m)
}

/// How a row's places read in the panel.
pub fn face_count_label(faces: &FaceSet, spots: usize) -> String {
    let faces = Some(faces.len()).filter(|n| *n > 0).map(|n| tr!("stress.faces.count", n = n));
    let spots = Some(spots).filter(|k| *k > 0).map(|k| tr!("stress.spots.count", k = k));
    match (faces, spots) {
        (None, None) => t("stress.faces.none"),
        (Some(f), None) => f,
        (None, Some(s)) => s,
        (Some(f), Some(s)) => tr!("stress.places.both", faces = f, spots = s),
    }
}

/// Minus the mean outward normal of the faces and spots, a spot counting as a disc of its radius. None when they
/// point too many ways (a whole cylinder, opposite faces) or there is nothing to read it from.
pub fn into_direction(faces: &FaceSet, spots: &[Value]) -> Option<Vec3> {
    let mut sum = [0.; 3];
    let mut area = 0.;
    for (n, a) in faces.facings.iter().flatten() {
        (0..3).for_each(|k| sum[k] += n[k]);
        area += a;
    }
    for s in spots {
        let (Some(n), Some(r)) = (vec3(s.get("normal")), spot_radius(s)) else { continue };
        let a = std::f64::consts::PI * r * r;
        (0..3).for_each(|k| sum[k] += n[k] * a);
        area += a;
    }
    let len = (sum[0] * sum[0] + sum[1] * sum[1] + sum[2] * sum[2]).sqrt();
    if !(area > 0.) || len < 0.5 * area {
        return None;
    }
    Some(sum.map(|c| -c / len + 0.))
}

/// Why a load has no direction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NoDirection {
    /// This many faces do not say which way they face.
    Unshown(usize),
    SpotUnaimed,
    Mixed,
    Zero,
}

impl NoDirection {
    fn key(self) -> &'static str {
        match self {
            NoDirection::Unshown(_) => "stress.request.dirUnshown",
            NoDirection::SpotUnaimed => "stress.request.dirSpot",
            NoDirection::Mixed => "stress.request.dirMixed",
            NoDirection::Zero => "stress.request.dirZero",
        }
    }

    fn args(self) -> Vec<(&'static str, crate::i18n::Arg)> {
        match self {
            NoDirection::Unshown(n) => vec![("n", n.into())],
            _ => Vec::new(),
        }
    }
}

/// One load's unit direction, or why it has none.
pub fn force_direction(l: &Load) -> Result<Vec3, NoDirection> {
    match l.direction {
        Direction::Into => {
            let unknown = l.faces.facings.iter().filter(|f| f.is_none()).count();
            if unknown > 0 {
                return Err(NoDirection::Unshown(unknown));
            }
            if l.spots.iter().any(|s| vec3(s.get("normal")).is_none()) {
                return Err(NoDirection::SpotUnaimed);
            }
            into_direction(&l.faces, &l.spots).ok_or(NoDirection::Mixed)
        }
        Direction::Custom => {
            let [x, y, z] = l.custom;
            let len = (x * x + y * y + z * z).sqrt();
            if !(len > 0. && len.is_finite()) {
                return Err(NoDirection::Zero);
            }
            Ok([x / len, y / len, z / len])
        }
        Direction::Axis(a) => Ok(a.vec()),
    }
}

pub fn force_vector(l: &Load) -> Result<Vec3, NoDirection> {
    force_direction(l).map(|d| d.map(|c| c * l.force))
}

pub fn gravity_vector(a: Axis) -> Vec3 {
    a.vec().map(|c| c * GRAVITY + 0.)
}

/// Twelve significant digits, so the bytes sent do not depend on the last ulp of a normal.
fn round_force(v: f64) -> f64 {
    if v == 0. {
        return 0.;
    }
    format!("{v:.11e}").parse::<f64>().unwrap_or(v) + 0.
}

/// The summed area-weighted normal and the area of face `face` of a mesh, from its triangles.
pub fn mesh_facing(positions: &[f32], indices: &[u32], face_ids: &[u32], face: u32) -> Facing {
    let p = |i: u32| {
        let i = i as usize * 3;
        positions.get(i..i + 3).map(|s| [s[0] as f64, s[1] as f64, s[2] as f64])
    };
    let mut sum = [0.; 3];
    let mut area = 0.;
    for (t, tri) in indices.chunks_exact(3).enumerate() {
        if face_ids.get(t) != Some(&face) {
            continue;
        }
        let (Some(a), Some(b), Some(c)) = (p(tri[0]), p(tri[1]), p(tri[2])) else { continue };
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        (0..3).for_each(|k| sum[k] += n[k] / 2.);
        area += (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt() / 2.;
    }
    (area > 0.).then_some((sum, area))
}
