//! The `stress` op: a linear static TET10 analysis of one body, meshed from a copy since the viewport
//! shares the live triangulation. Spots get face ids past the body's, so the solver takes them as faces.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use fundacad_core::stress_materials::{self, Layers, Made, BRITTLE, TYPICAL_LAYERS};
use fundacad_engine::error_result;
use fundacad_protocol::JobResult;
use opencascade::mesh_access::MeshAccess;
use opencascade::primitives::{Shape, ShapeType};
use serde_json::{json, Map, Value};

use crate::builder::{Fail, FeatureError, Watch};
use crate::export;
use crate::fem::adapt::{self, Refine};
use crate::fem::elastic::{across, hardest_pull};
use crate::fem::refine::{self, RefineOptions};
use crate::fem::solve::{self, Axis, Hold, Load, LoadKind, Problem, SlideFace, Solution, SolveError, Support};
use crate::fem::tetmesh::{self, Coarsening, MeshError, ThinWall, WALL_SHARE};
use crate::fem::{needs, MeshOptions, MeshStats, SurfaceMesh, TetMesh};
use crate::kernel::{self, Kind};
use crate::mesh::{tessellate, MeshParams};
use crate::select::entity::py_round;
use crate::select::Resolver;

/// Elements a mesh may have when the request names no limit.
pub const DEFAULT_MAX_ELEMENTS: usize = 30_000;
/// The solver needs about 2 GB at 50000 elements and its factorisation may take 3 GB, so a compact
/// part rarely fits above about 50000, while a slender or thin walled one can go further.
pub const MAX_ELEMENTS: usize = 80_000;
/// The default element size aims at this share of the element limit, so the mesh lands near
/// it without the mesher having to coarsen.
const DEFAULT_FILL: f64 = 0.7;
/// Dorfler share of the squared error a refinement pass marks. All of it, so the pass's element cap is what stops
/// it: at half, the cantilever's error sat in about 100 tets and a pass grew the mesh by 2%.
const THETA: f64 = 1.0;
/// Bisections of each marked tet a pass makes, three halve its edges. At one the Wall bracket's pass spent its cap
/// on every tet once and the fillet peak kept nearly its first size.
const BISECTIONS: u8 = 3;
/// A refined mesh with a flatter element than this is dropped and the pass before kept.
const MIN_REFINED_DIHEDRAL: f64 = 5.0;
/// Refinement stops when the next pass is predicted to end past this many seconds of the run.
const REFINE_SECONDS: f64 = 60.0;
/// A retry after a mesh came apart goes on silently up to this many release build seconds, which is the 60 s the
/// person may wait with 4 times to spare for a slower machine.
const RETRY_SECONDS: f64 = 15.0;

/// Elements a run the person asked for after a finer answer may grow a mesh to, a little past what
/// `FINER_MEMORY_CAP` holds of a thin walled part as a mesh can land above the count it was promised.
pub const FINER_MAX_ELEMENTS: usize = 250_000;

/// What bounds one analysis. Tests lift `refine_seconds` so a slow debug build refines as far as a fast one.
#[derive(Clone, Copy, Debug)]
pub struct StressLimits {
    pub refine_seconds: f64,
    /// Release build seconds the retry for walls too thin for the first mesh may take before it asks.
    pub retry_seconds: f64,
    /// Elements that retry may grow a mesh to, however fast it would be.
    pub auto_elements: usize,
    /// Bytes the factorisation may take, and how far a run asked for after a finer answer may lift that.
    pub memory_cap: u64,
    pub finer_memory_cap: u64,
}

impl Default for StressLimits {
    fn default() -> Self {
        StressLimits {
            refine_seconds: REFINE_SECONDS,
            retry_seconds: RETRY_SECONDS,
            auto_elements: FINER_MAX_ELEMENTS,
            memory_cap: solve::FACTOR_MEMORY_CAP,
            finer_memory_cap: solve::FINER_MEMORY_CAP,
        }
    }
}

/// Every retry after a mesh came apart shrinks the elements at least this much.
const RETRY_SHRINK: f64 = 0.9;
/// A finer run's size below the finest one tried when no wall names a size, about twice the elements.
const FINER_STEP: f64 = 0.8;

/// Tetrahedra per element size cubed of the mesher's lattice, with its allowance for the
/// stencils that split boundary cells (`tetmesh` TETS_PER_CELL x BOUNDARY_ALLOWANCE).
const TETS_PER_SIZE_CUBED: f64 = 12.0 * 1.15;
/// The surface the mesher fills is triangulated this much finer than the elements.
const SURFACE_DEFLECTION: f64 = 0.02;
const SURFACE_ANGLE: f64 = 0.25;
/// Two faces folding inward by more than this, in degrees, make a sharp inside corner.
const SHARP_FOLD_DEG: f64 = 30.0;
/// A peak this many element sizes from a sharp inside corner is at that corner.
const CORNER_REACH: f64 = 1.5;
/// Refinement leaves the tets around boundary nodes this many starting sizes from a sharp edge as stuffed: the
/// kinked chords there read a notch stress once the elements beside them are small. Wall bracket gusset tip: 15.1 MPa
/// unrefined, 17.2 refined at half a size, 15.2 at one, 12.3 to 14.3 on uniform meshes of 1.6 to 2 mm.
const ROUNDED_REACH: f64 = 1.0;
/// How long the factorisation may keep the job's heartbeat going. `FINER_MEMORY_CAP` bounds
/// it to a few minutes, so this only stops beats for a call that is truly stuck.
const FACTOR_BEATS: Duration = Duration::from_secs(600);

/// Standard gravity in m/s2, what `gravity: true` pulls with along -Z.
pub const STANDARD_GRAVITY: f64 = 9.81;

/// What a part is kept at before it counts as safe where it bends first, and where it breaks with no warning.
const BENDS_NEEDS: f64 = 1.5;
const BREAKS_NEEDS: f64 = 2.0;

/// A material for the analysis: Young's modulus and strengths in MPa, density in g/cm3, elongation at break in %.
#[derive(Debug, Clone, PartialEq)]
pub struct Material {
    pub name: String,
    pub e: f64,
    pub nu: f64,
    pub yield_strength: Option<f64>,
    pub ultimate: Option<f64>,
    pub density: Option<f64>,
    pub elongation: Option<f64>,
    pub layers: Layers,
    /// The ways a preset is made, none for a material the request spelled out.
    made: &'static [Made],
    /// Usually 3D printed, so weaker across its layers than these bulk values say.
    pub printed: bool,
}

/// The preset called `name`, ignoring case.
pub fn preset(name: &str) -> Option<Material> {
    stress_materials::find(name).map(|m| Material {
        name: m.name.to_string(),
        e: m.e,
        nu: m.nu,
        yield_strength: m.strength,
        ultimate: None,
        density: Some(m.density),
        elongation: Some(m.elongation),
        layers: m.layers,
        made: m.made,
        printed: m.made.contains(&Made::Printed),
    })
}

fn names<'a>(of: impl Iterator<Item = &'a stress_materials::StressMaterial>) -> String {
    of.map(|m| m.name).collect::<Vec<_>>().join(", ")
}

fn material_of(v: Option<&Value>) -> Result<Material, String> {
    match v {
        None | Some(Value::Null) => Ok(preset("PLA").expect("PLA is a preset")),
        Some(Value::String(s)) => preset(s).ok_or_else(|| {
            let have = names(stress_materials::MATERIALS.iter());
            format!("there is no material called '{s}', the presets are {have}, or give {{E, nu, yield}}")
        }),
        Some(Value::Object(m)) => {
            let num = |k: &str| m.get(k).and_then(Value::as_f64);
            let e = num("E").ok_or("a custom material needs E, its Young's modulus in MPa")?;
            let nu = num("nu").ok_or("a custom material needs nu, its Poisson's ratio")?;
            if !(e.is_finite() && e > 0.0) {
                return Err(format!("the material's E must be above 0 MPa, got {e}"));
            }
            if !(nu.is_finite() && nu > -1.0 && nu < 0.5) {
                return Err(format!("the material's nu must be between -1 and 0.5, got {nu}"));
            }
            let above_zero = |k: &str, unit: &str| match m.get(k) {
                None | Some(Value::Null) => Ok(None),
                Some(v) => match v.as_f64() {
                    Some(x) if x.is_finite() && x > 0.0 => Ok(Some(x)),
                    _ => Err(format!("the material's {k} must be a number above 0 {unit}, got {v}")),
                },
            };
            let name = m.get("name").and_then(Value::as_str).unwrap_or("custom").to_string();
            Ok(Material {
                name,
                e,
                nu,
                yield_strength: above_zero("yield", "MPa")?,
                ultimate: above_zero("ultimate", "MPa")?,
                density: above_zero("density", "g/cm3")?,
                elongation: above_zero("elongation", "%")?,
                layers: TYPICAL_LAYERS,
                made: &[],
                // Polymers sit far below metals; a custom one is most likely printed too.
                printed: e < 20_000.0,
            })
        }
        Some(other) => Err(format!("material must be a preset name or {{E, nu, yield}}, got {other}")),
    }
}

/// How the part is made and the way its layers stack, a unit vector. Neither for a request that names neither and a
/// material that may be printed or molded, which is judged as it was before requests said so.
type Making = (Option<Made>, Option<[f64; 3]>);

fn making_of(req: &Map<String, Value>, material: &Material) -> Result<Making, String> {
    let given = match req.get("made") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            v.as_str()
                .and_then(Made::of)
                .ok_or_else(|| format!("made must be printed, resin, molded or metal, got {v}"))?,
        ),
    };
    let layers = match req.get("layers") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            vec3_of(v)
                .map(unit)
                .filter(|n| (dot(*n, *n) - 1.0).abs() < 1e-6)
                .ok_or_else(|| format!("layers must be [x, y, z], the direction the layers stack in, got {v}"))?,
        ),
    };
    if let (Some(made), true) = (given.filter(|m| *m != Made::Printed), layers.is_some()) {
        return Err(format!(
            "only a part printed in layers has layer lines, this one is made as {}, leave layers out or set made to printed",
            made.word()
        ));
    }
    let given = given.or(layers.map(|_| Made::Printed));
    if let Some(made) = given.filter(|m| !material.made.is_empty() && !material.made.contains(m)) {
        let unnamed = req.get("material").is_none_or(Value::is_null);
        let why = if unnamed { "name the material".to_string() } else { format!("{} does not fit", material.name) };
        return Err(format!(
            "{why}, a part made as {} takes {}, or give {{E, nu, yield}}",
            made.word(),
            names(stress_materials::made_as(made))
        ));
    }
    Ok((given.or(material.made.first().copied().filter(|m| *m != Made::Printed)), layers))
}

/// Which way the part gives first.
struct Failure {
    /// "yield" bends for good, "snap" breaks with no warning, "split" comes apart between two layers.
    mode: &'static str,
    node: u32,
    stress: f64,
    strength: f64,
    needs: f64,
}

impl Failure {
    fn safety(&self) -> f64 {
        self.strength / self.stress
    }
}

/// None without a strength to judge by or without any stress.
fn judge(sol: &Solution, material: &Material, (made, layers): Making) -> Option<Failure> {
    let strength = material.yield_strength.or(material.ultimate)?;
    // A plastic preset is only judged brittle once the request says how the part is made, so a study from before
    // keeps its answer.
    let brittle = material.elongation.is_some_and(|e| e < BRITTLE) && (made.is_some() || material.made.is_empty());
    let worst = |of: &dyn Fn(usize) -> f64| {
        (0..sol.stress.len()).map(|n| (n, of(n))).fold((0, 0.0), |a, b| if b.1 > a.1 { b } else { a })
    };
    let mut ways = Vec::new();
    if brittle {
        let (node, stress) = worst(&|n| sol.von_mises[n].max(hardest_pull(&sol.stress[n])));
        ways.push(Failure { mode: "snap", node: node as u32, stress, strength, needs: BREAKS_NEEDS });
    } else {
        ways.push(Failure {
            mode: "yield",
            node: sol.max_von_mises_node,
            stress: sol.max_von_mises,
            strength,
            needs: BENDS_NEEDS,
        });
    }
    if let Some(normal) = layers {
        // Pressing the layers together does not part them, shear along them does.
        let (node, stress) = worst(&|n| {
            let (pull, shear) = across(&sol.stress[n], normal);
            pull.max(0.0).hypot(3f64.sqrt() * shear)
        });
        let strength = strength * material.layers.strength;
        ways.push(Failure { mode: "split", node: node as u32, stress, strength, needs: BREAKS_NEEDS });
    }
    ways.into_iter().filter(|f| f.stress > 0.0).min_by(|a, b| (a.safety() / a.needs).total_cmp(&(b.safety() / b.needs)))
}

fn positive(req: &Map<String, Value>, key: &str) -> Result<Option<f64>, String> {
    match req.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => match v.as_f64() {
            Some(x) if x.is_finite() && x > 0.0 => Ok(Some(x)),
            _ => Err(format!("{key} must be a number above 0, got {v}")),
        },
    }
}

fn refine_of(v: Option<&Value>) -> Result<Refine, String> {
    match v {
        None | Some(Value::Null) => Ok(Refine::Standard),
        Some(Value::String(w)) if w == "off" => Ok(Refine::Off),
        Some(Value::String(w)) if w == "standard" => Ok(Refine::Standard),
        Some(Value::String(w)) if w == "fine" => Ok(Refine::Fine),
        Some(other) => Err(format!("refine must be off, standard or fine, got {other}")),
    }
}

/// Below this, in m/s2 along every axis, a gravity vector pulls on nothing.
const NO_GRAVITY: f64 = 1e-9;

/// True is standard gravity along -Z. A vector of no length is no gravity, so a request with no load
/// is refused rather than solved for nothing.
fn gravity_of(v: Option<&Value>) -> Result<Option<[f64; 3]>, String> {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => Ok(None),
        Some(Value::Bool(true)) => Ok(Some([0.0, 0.0, -STANDARD_GRAVITY])),
        Some(g) => vec3_of(g)
            .map(|v| v.iter().any(|c| c.abs() >= NO_GRAVITY).then_some(v))
            .ok_or_else(|| format!("gravity must be true, false or [gx, gy, gz] in m/s2, got {g}")),
    }
}

/// The force per cubic mm, N, that gravity `g` in m/s2 puts on a material of `density` in
/// g/cm3: a g/cm3 is 1e-9 t/mm3 and a m/s2 is 1000 mm/s2, and t mm/s2 is N.
pub fn body_force(density: f64, g: [f64; 3]) -> [f64; 3] {
    g.map(|c| density * 1e-9 * c * 1e3)
}

/// How a support of the request holds its faces.
#[derive(Debug, Clone, PartialEq)]
enum SupportKind {
    Fixed,
    /// One surface per face, in the order of the support's face ids.
    Slider(Vec<SlideFace>),
    /// One axis per face, in the order of the support's face ids.
    Pinned(Vec<Axis>),
}

impl SupportKind {
    /// The word for it, as the panel and the request spell it.
    fn word(&self) -> &'static str {
        match self {
            SupportKind::Fixed => "fixed",
            SupportKind::Slider(_) => "slider",
            SupportKind::Pinned(_) => "pinned",
        }
    }
}

/// As a slider holds it: a plane, cylinder, cone, sphere, torus or surface of revolution with its axis
/// or centre, else a free-form face whose normal the mesh gives.
fn slide_face(shape: &Shape, face: u32) -> SlideFace {
    let Some((kind, o)) = surface_kind(shape, face) else {
        return SlideFace::Mesh;
    };
    let axis = Axis { origin: [o[4], o[5], o[6]], dir: [o[1], o[2], o[3]] };
    match kind {
        0 => SlideFace::Plane(axis.dir),
        1 => SlideFace::Cylinder(axis),
        2 => SlideFace::Cone { axis, semi_angle: o[7] },
        3 => SlideFace::Sphere(axis.origin),
        4 => SlideFace::Torus { axis, major: o[7] },
        5 => SlideFace::Revolution(axis),
        _ => SlideFace::Mesh,
    }
}

/// The surface kind of face `face` of `shape` and its parameters, as `FQ_surface` gives them:
/// 0 plane, 1 cylinder, 2 cone, 3 sphere, 4 torus, 5 surface of revolution, -1 other.
fn surface_kind(shape: &Shape, face: u32) -> Option<(i32, [f64; 13])> {
    let f = shape.shape_map(ShapeType::Face).get(face as usize + 1)?;
    let mut o = [0.0; 13];
    let kind = opencascade_sys::face_query::FQ_surface(f.raw(), &mut o).ok()?;
    Some((kind, o))
}

/// What a face that is not a cylinder is, in words a person can find it by.
fn not_round_words(kind: Option<i32>) -> &'static str {
    match kind {
        Some(0) => "flat",
        Some(2) => "a cone",
        Some(3) => "a ball",
        Some(4) => "ring-shaped (a torus)",
        _ => "curved but not a cylinder",
    }
}

/// A support or a load as a refusal names it: the panel's words, counted from 1, then where
/// it sits in the request, as an MCP caller wrote it, "support 1 (supports[0])".
fn named(what: &str, list: &str, i: usize) -> String {
    format!("{what} {} ({list}[{i}])", i + 1)
}

/// A part of the body's surface given by a point: what lies within `radius` of `at`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Spot {
    at: [f64; 3],
    radius: f64,
}

/// The `spots` of the support or load `at` names, none when it has no such key. `path` is
/// where they sit in the request.
fn spots_of(v: Option<&Value>, at: &str, path: &str) -> Result<Vec<Spot>, String> {
    let list = match v {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Array(a)) => a.iter().collect(),
        Some(one) => vec![one],
    };
    let mut out = Vec::with_capacity(list.len());
    for (i, spot) in list.iter().enumerate() {
        let Some(p) = spot.get("at").and_then(vec3_of) else {
            return Err(format!(
                "{path}[{i}] of {at} must be {{at, radius}}, a point [x, y, z] on the body and a radius in mm, got {spot}"
            ));
        };
        let radius = spot.get("radius").and_then(Value::as_f64);
        let Some(radius) = radius.filter(|r| r.is_finite() && *r > 0.0) else {
            return Err(format!("the radius of {path}[{i}] of {at} must be a number above 0 in mm"));
        };
        out.push(Spot { at: p, radius });
    }
    Ok(out)
}

/// A support of the request: how it holds, the faces it names and its spots.
type SupportOf = (SupportKind, Vec<u32>, Vec<Spot>);

/// The request's `supports`, each with its face ids. A missing type is fixed.
fn supports_of(shape: &Shape, body_id: &str, v: Option<&Value>) -> Result<Vec<SupportOf>, String> {
    let list = match v {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) => a.iter().collect(),
        Some(one) => vec![one],
    };
    let mut out = Vec::with_capacity(list.len());
    for (i, sup) in list.iter().enumerate() {
        let at = named("support", "supports", i);
        let Some(m) = sup.as_object() else {
            return Err(format!(
                "{at} must be {{type, faces}}, a type of fixed, pinned or slider and the faces it holds, got {sup}"
            ));
        };
        let kind = match m.get("type") {
            None | Some(Value::Null) => "fixed",
            Some(Value::String(t)) => t.as_str(),
            Some(other) => return Err(format!("the type of {at} must be fixed, pinned or slider, got {other}")),
        };
        let spots = spots_of(m.get("spots"), &at, &format!("supports[{i}].spots"))?;
        let named = m.get("faces").filter(|f| !selector_list(f).is_empty());
        if named.is_none() && spots.is_empty() {
            return Err(format!("{at} has no faces, give the faces it holds, or spots to hold it at"));
        }
        let check = match kind.trim().to_lowercase().as_str() {
            k @ ("fixed" | "pinned" | "slider") => k.to_string(),
            _ => return Err(format!("{at} has type '{kind}', a support is fixed, pinned or slider")),
        };
        if !spots.is_empty() && check != "fixed" {
            return Err(format!(
                "{at} is {check} and has spots, a spot is held every way, so make the support fixed or give it faces only"
            ));
        }
        let faces = match named {
            Some(faces) => {
                face_ids(shape, body_id, faces, &format!("support {}", i + 1), &format!("supports[{i}].faces"))?
            }
            None => Vec::new(),
        };
        let kind = match check.as_str() {
            "fixed" => SupportKind::Fixed,
            "slider" => SupportKind::Slider(faces.iter().map(|&f| slide_face(shape, f)).collect()),
            _ => {
                let mut axes = Vec::with_capacity(faces.len());
                for &f in &faces {
                    let kind = surface_kind(shape, f);
                    match kind {
                        Some((1, o)) => axes.push(Axis { origin: [o[4], o[5], o[6]], dir: [o[1], o[2], o[3]] }),
                        _ => {
                            // The face ids mean nothing to a person, so the face is told by
                            // what it is.
                            let which = if faces.len() == 1 {
                                "its face".to_string()
                            } else {
                                format!("one of its {} faces", faces.len())
                            };
                            return Err(format!(
                                "{at} is pinned, which needs cylindrical faces (a hole or a pin), but {which} is {}, pick the round face of the hole or the pin",
                                not_round_words(kind.map(|k| k.0))
                            ));
                        }
                    }
                }
                SupportKind::Pinned(axes)
            }
        };
        out.push((kind, faces, spots));
    }
    Ok(out)
}

fn selector_list(v: &Value) -> Vec<&Value> {
    match v {
        Value::Array(a) => a.iter().collect(),
        Value::Null => Vec::new(),
        other => vec![other],
    }
}

fn fail_text(f: &Fail) -> String {
    match f {
        Fail::Value { message, .. } => message.clone(),
        Fail::Missing(k) => format!("'{k}'"),
        Fail::Internal(n) => n.clone(),
    }
}

/// A failed feature may be why a body or face is missing, so the first failure is named in the message
/// with its feature id, as the wire carries only an error's message and feature id.
pub(crate) fn refuse(message: &str, errors: &[FeatureError]) -> JobResult {
    match errors.first() {
        None => error_result(message),
        Some(first) => {
            let n = errors.len();
            let which = first.feature_id.as_deref().map_or(String::new(), |id| format!(" ({id})"));
            let lead = if n == 1 { "a feature failed".to_string() } else { format!("{n} features failed") };
            let mut error = json!({"message": format!(
                "{message}, note that {lead}, the first{which}: {}",
                first.message
            )});
            if let Some(id) = &first.feature_id {
                error["feature_id"] = json!(id);
            }
            let mut m = Map::new();
            m.insert("error".into(), error);
            JobResult::Json(m)
        }
    }
}

/// As mesh face ids of `shape`, the meshed copy. A refusal names them by `words` (the panel's
/// "support 1") then by `path`, and a selector that picks nothing is refused rather than ignored.
fn face_ids(shape: &Shape, body_id: &str, sels: &Value, words: &str, path: &str) -> Result<Vec<u32>, String> {
    let label = |path: String| {
        if words.is_empty() {
            path
        } else {
            format!("{words} ({path})")
        }
    };
    let list = selector_list(sels);
    if list.is_empty() {
        return Err(format!("{} names no faces", label(path.to_string())));
    }
    let map = shape.shape_map(ShapeType::Face);
    let mut ids = Vec::new();
    for (i, sel) in list.iter().enumerate() {
        let at = label(if list.len() > 1 || sels.is_array() { format!("{path}[{i}]") } else { path.to_string() });
        if let Some(b) = sel.get("body").and_then(Value::as_str) {
            if b != body_id {
                return Err(format!("{at} picks a face of {b}, not of the body analyzed, {body_id}"));
            }
        }
        let faces = Resolver::new(None, None)
            .faces(shape, sel)
            .map_err(|e| format!("{at} could not be resolved, {}", fail_text(&e)))?;
        if faces.is_empty() {
            return Err(format!("{at} matches no face of {body_id}"));
        }
        for f in &faces {
            if let Some(id) = map.index_of(f).checked_sub(1) {
                ids.push(id as u32);
            }
        }
    }
    ids.sort_unstable();
    ids.dedup();
    Ok(ids)
}

fn vec3_of(v: &Value) -> Option<[f64; 3]> {
    let a = v.as_array().filter(|a| a.len() == 3)?;
    let mut out = [0.0; 3];
    for (slot, x) in out.iter_mut().zip(a) {
        *slot = x.as_f64().filter(|x| x.is_finite())?;
    }
    Some(out)
}

/// The loads, each with its spots, which may be none when gravity is on.
fn loads_of(shape: &Shape, body_id: &str, v: Option<&Value>, gravity: bool) -> Result<Vec<(Load, Vec<Spot>)>, String> {
    let list = match v {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(a)) => a.iter().collect(),
        Some(one) => vec![one],
    };
    if list.is_empty() && !gravity {
        return Err("there is no load, add a force or a pressure on a face or a spot, or turn gravity on".into());
    }
    let mut out = Vec::with_capacity(list.len());
    for (i, l) in list.iter().enumerate() {
        let at = named("load", "loads", i);
        let spots = spots_of(l.get("spots"), &at, &format!("loads[{i}].spots"))?;
        let named = l.get("faces").filter(|f| !selector_list(f).is_empty());
        let faces = match named {
            Some(faces) => face_ids(shape, body_id, faces, &format!("load {}", i + 1), &format!("loads[{i}].faces"))?,
            None if !spots.is_empty() => Vec::new(),
            None => return Err(format!("{at} has no faces, give the faces it pushes on, or spots to push at")),
        };
        let kind = match (l.get("force"), l.get("pressure")) {
            (Some(f), None) => LoadKind::Force(
                vec3_of(f).ok_or_else(|| format!("the force of {at} must be three numbers in N, got {f}"))?,
            ),
            (None, Some(p)) => LoadKind::Pressure(
                p.as_f64()
                    .filter(|p| p.is_finite())
                    .ok_or_else(|| format!("the pressure of {at} must be a number in MPa, got {p}"))?,
            ),
            (Some(_), Some(_)) => return Err(format!("{at} has both a force and a pressure, give one")),
            (None, None) => return Err(format!("{at} needs a force [x, y, z] in N or a pressure in MPa")),
        };
        out.push((Load { faces, kind }, spots));
    }
    Ok(out)
}

/// A spot that caught fewer boundary triangles than this is smaller than the mesh can show.
const SPOT_FEW: usize = 4;

/// The volume mesh with every spot's part of its boundary under a face id of its own.
struct Spotted {
    mesh: TetMesh,
    /// The ids each spot is made of, in the order the spots were given. Two spots that
    /// overlap share the ids of what they both cover.
    of_spot: Vec<Vec<u32>>,
    /// The ids split off each of the body's faces, with the face itself while any of it is
    /// left outside the spots.
    of_face: HashMap<u32, Vec<u32>>,
    /// The body's face each new id was split off, the first new id being `first`.
    origin: Vec<u32>,
    first: u32,
    /// The spots too small for the mesh, by their place in the list.
    small: Vec<usize>,
}

impl Spotted {
    /// The face of the body an id lies on, itself for one of the body's own.
    fn face(&self, id: u32) -> u32 {
        id.checked_sub(self.first).and_then(|i| self.origin.get(i as usize).copied()).unwrap_or(id)
    }

    /// The ids that cover face `id` of the body now.
    fn spread(&self, id: u32) -> Vec<u32> {
        self.of_face.get(&id).cloned().unwrap_or_else(|| vec![id])
    }
}

/// The distance from `p` to the triangle `abc`, by the region of the triangle `p` is nearest.
fn triangle_distance(p: [f64; 3], [a, b, c]: [[f64; 3]; 3]) -> f64 {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let at = |v: f64, w: f64| {
        let q = [0, 1, 2].map(|k| a[k] + ab[k] * v + ac[k] * w);
        let d = sub(p, q);
        dot(d, d).sqrt()
    };
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return at(0.0, 0.0);
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return at(1.0, 0.0);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return at(d1 / (d1 - d3), 0.0);
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return at(0.0, 1.0);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return at(0.0, d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return at(1.0 - w, w);
    }
    let sum = va + vb + vc;
    if sum == 0.0 {
        return at(0.0, 0.0);
    }
    at(vb / sum, vc / sum)
}

/// Each spot grown from the triangle its point lies on across shared edges within the radius, which
/// keeps it off the far side of a thin wall. `labels` name spots in a refusal, `size` is the element size.
fn spotted(mesh: &TetMesh, spots: &[Spot], labels: &[String], body_id: &str, size: f64) -> Result<Spotted, String> {
    let centres: Vec<[f64; 3]> = mesh
        .boundary
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| mesh.nodes[i as usize]);
            [0, 1, 2].map(|k| (a[k] + b[k] + c[k]) / 3.0)
        })
        .collect();
    let away = |t: usize, p: [f64; 3]| {
        let d = sub(centres[t], p);
        dot(d, d).sqrt()
    };
    let mut by_edge: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (i, t) in mesh.boundary.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            by_edge.entry((a.min(b), a.max(b))).or_default().push(i);
        }
    }
    let mut inside: Vec<Vec<u32>> = vec![Vec::new(); mesh.boundary.len()];
    let mut small = Vec::new();
    for (s, spot) in spots.iter().enumerate() {
        // By the distance to the triangle and not to its centre, which on a wall thinner
        // than the elements can be nearer on the far side.
        let reach: Vec<f64> =
            mesh.boundary.iter().map(|t| triangle_distance(spot.at, t.map(|i| mesh.nodes[i as usize]))).collect();
        let Some(seed) = (0..reach.len()).min_by(|&a, &b| reach[a].total_cmp(&reach[b])) else {
            break;
        };
        let gap = reach[seed];
        if gap > spot.radius + size {
            let [x, y, z] = spot.at.map(|c| py_round(c, 3) + 0.0);
            return Err(format!(
                "{} is not on {body_id}, the body's surface is {gap:.3} mm from ({x}, {y}, {z}) and its radius is {:.3} mm, place it on the body again",
                labels[s], spot.radius
            ));
        }
        let mut seen = vec![false; centres.len()];
        seen[seed] = true;
        let mut queue = VecDeque::from([seed]);
        let mut count = 0;
        while let Some(t) = queue.pop_front() {
            inside[t].push(s as u32);
            count += 1;
            let tri = mesh.boundary[t];
            for k in 0..3 {
                let (a, b) = (tri[k], tri[(k + 1) % 3]);
                for &n in &by_edge[&(a.min(b), a.max(b))] {
                    if !seen[n] && away(n, spot.at) <= spot.radius {
                        seen[n] = true;
                        queue.push_back(n);
                    }
                }
            }
        }
        if count < SPOT_FEW {
            small.push(s);
        }
    }

    let first = mesh.boundary_face.iter().copied().max().map_or(0, |m| m + 1);
    let mut ids: HashMap<(u32, Vec<u32>), u32> = HashMap::new();
    let mut origin = Vec::new();
    let mut out = mesh.clone();
    let mut pairs = Vec::new();
    for (t, within) in inside.iter().enumerate() {
        if within.is_empty() {
            continue;
        }
        let face = mesh.boundary_face[t];
        let next = first + origin.len() as u32;
        let id = *ids.entry((face, within.clone())).or_insert_with(|| {
            origin.push(face);
            next
        });
        out.boundary_face[t] = id;
        pairs.extend(mesh.boundary[t].map(|n| (n, id)));
    }
    // A mesh without the list has its nodes on the faces of their triangles, tags and all.
    if !out.node_faces.is_empty() {
        out.node_faces.extend(pairs);
        out.node_faces.sort_unstable();
        out.node_faces.dedup();
    }
    let mut of_spot = vec![Vec::new(); spots.len()];
    let mut of_face: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut made: Vec<(&(u32, Vec<u32>), &u32)> = ids.iter().collect();
    made.sort_by_key(|m| *m.1);
    for ((face, within), &id) in made {
        for &s in within {
            of_spot[s as usize].push(id);
        }
        of_face.entry(*face).or_default().push(id);
    }
    for (face, list) in &mut of_face {
        if out.boundary_face.contains(face) {
            list.insert(0, *face);
        }
    }
    Ok(Spotted { mesh: out, of_spot, of_face, origin, first, small })
}

/// The export's weld carrying face ids: one vertex per position so faces share nodes along common
/// edges. Triangles the weld collapses are dropped with their ids.
pub fn weld(positions: &[f64], indices: &[u32], face_ids: &[u32]) -> SurfaceMesh {
    let (welded, remap) = export::weld_vertices(positions);
    let mut out = SurfaceMesh {
        positions: welded.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect(),
        ..SurfaceMesh::default()
    };
    for (t, &face) in indices.chunks_exact(3).zip(face_ids) {
        if let Some(t) = export::welded_triangle(&remap, t) {
            out.triangles.push(t);
            out.face_ids.push(face);
        }
    }
    out
}

/// Edges not shared by exactly two triangles running opposite ways.
pub fn open_edges(mesh: &SurfaceMesh) -> usize {
    let mut count: HashMap<(u32, u32), i32> = HashMap::new();
    for t in &mesh.triangles {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            // +1 for a -> b with a < b, -1 for the reverse, and a use count in the high bits.
            let (key, sign) = if a < b { ((a, b), 1) } else { ((b, a), -1) };
            *count.entry(key).or_insert(0) += sign + 1000;
        }
    }
    count.values().filter(|&&v| v != 2000).count()
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(a: [f64; 3]) -> [f64; 3] {
    let n = dot(a, a).sqrt();
    if n > 0.0 {
        [a[0] / n, a[1] / n, a[2] / n]
    } else {
        a
    }
}

/// Where the peak lies on the boundary of the volume mesh.
struct PeakPlace {
    /// The face with the most boundary area touching the peak node, None for a node inside.
    face: Option<u32>,
    /// How the support holds a face whose edge the peak is at: the node touches both held
    /// and free boundary.
    support_edge: Option<&'static str>,
}

/// A corner node by being a corner, a mid-edge node by holding both ends of its edge. `held` lists the
/// faces the supports hold, sorted, each with how it is held.
fn peak_place(mesh: &TetMesh, sol: &Solution, node: u32, held: &[(u32, &'static str)]) -> PeakPlace {
    let ends: Vec<u32> =
        if (node as usize) < sol.corners { vec![node] } else { sol.edges[node as usize - sol.corners].to_vec() };
    let touching: Vec<usize> =
        (0..mesh.boundary.len()).filter(|&t| ends.iter().all(|e| mesh.boundary[t].contains(e))).collect();
    // A node on an edge touches triangles of both faces, the one it lies on mostly.
    let mut areas: Vec<(u32, f64)> = Vec::new();
    for &t in &touching {
        let f = mesh.boundary_face[t];
        let s = triangle_area(&mesh.nodes, &mesh.boundary[t]);
        match areas.iter_mut().find(|(g, _)| *g == f) {
            Some(slot) => slot.1 += dot(s, s).sqrt(),
            None => areas.push((f, dot(s, s).sqrt())),
        }
    }
    areas.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let held_as = |t: usize| held.binary_search_by_key(&mesh.boundary_face[t], |h| h.0).ok().map(|i| held[i].1);
    let free = touching.iter().any(|&t| held_as(t).is_none());
    // A fixed face first, as the one whose edge stress grows most with refinement.
    let mut ways: Vec<&'static str> = touching.iter().filter_map(|&t| held_as(t)).collect();
    ways.sort_by_key(|&w| !w.starts_with("fixed"));
    PeakPlace { face: areas.first().map(|a| a.0), support_edge: ways.first().copied().filter(|_| free) }
}

/// Read on the welded surface, which follows the exact faces, not the volume mesh, which rounds and
/// kinks every edge within about an element.
fn inside_corners(surface: &SurfaceMesh) -> Vec<[[f64; 3]; 2]> {
    sharp_edges(surface, true)
}

fn sharp_edges(surface: &SurfaceMesh, inside: bool) -> Vec<[[f64; 3]; 2]> {
    let mut by_edge: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (i, t) in surface.triangles.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            by_edge.entry((a.min(b), a.max(b))).or_default().push(i);
        }
    }
    let p = |i: u32| surface.positions[i as usize];
    let normal = |t: usize| {
        let [a, b, c] = surface.triangles[t];
        unit(cross(sub(p(b), p(a)), sub(p(c), p(a))))
    };
    let cos_sharp = SHARP_FOLD_DEG.to_radians().cos();
    let mut out = Vec::new();
    for (&(a, b), tris) in &by_edge {
        let &[s, t] = tris.as_slice() else {
            continue;
        };
        if surface.face_ids[s] == surface.face_ids[t] || dot(normal(s), normal(t)) > cos_sharp {
            continue;
        }
        let far = surface.triangles[t].into_iter().find(|&v| v != a && v != b).expect("a triangle has a third corner");
        if (dot(normal(s), sub(p(far), p(a))) > 0.0) == inside {
            out.push([p(a), p(b)]);
        }
    }
    out
}

fn segment_distance(q: [f64; 3], s: &[[f64; 3]; 2]) -> f64 {
    let d = sub(s[1], s[0]);
    let len2 = dot(d, d);
    let t = if len2 > 0.0 { (dot(sub(q, s[0]), d) / len2).clamp(0.0, 1.0) } else { 0.0 };
    let r = sub(q, [s[0][0] + t * d[0], s[0][1] + t * d[1], s[0][2] + t * d[2]]);
    dot(r, r).sqrt()
}

/// Six places, and never a negative zero.
fn round6(x: f64) -> f64 {
    py_round(x, 6) + 0.0
}

fn r6(x: f64) -> Value {
    json!(round6(x))
}

fn r3(v: [f64; 3]) -> Value {
    json!(v.map(round6))
}

/// The boundary of the volume mesh with its fields, vertices renumbered in order of first use.
fn surface_of(mesh: &TetMesh, sol: &Solution) -> Value {
    let mut new_index = vec![u32::MAX; mesh.nodes.len()];
    let mut used: Vec<u32> = Vec::new();
    let mut indices = Vec::with_capacity(mesh.boundary.len() * 3);
    for tri in &mesh.boundary {
        for &v in tri {
            if new_index[v as usize] == u32::MAX {
                new_index[v as usize] = used.len() as u32;
                used.push(v);
            }
            indices.push(new_index[v as usize]);
        }
    }
    // Rounded, as plenty for a picture and far shorter than every digit of an f64 (an f32
    // goes out widened, so no shorter): positions to 0.1 um, the fields to six places.
    let positions: Vec<f64> = used.iter().flat_map(|&v| mesh.nodes[v as usize].map(|x| py_round(x, 4) + 0.0)).collect();
    let von_mises: Vec<f64> = used.iter().map(|&v| round6(sol.von_mises[v as usize])).collect();
    let displacement: Vec<f64> = used.iter().flat_map(|&v| sol.displacement[v as usize].map(round6)).collect();
    let stress: Vec<f64> = used.iter().flat_map(|&v| sol.stress[v as usize].map(round6)).collect();
    json!({
        "positions": positions,
        "indices": indices,
        "faceIds": mesh.boundary_face,
        "vonMises": von_mises,
        "displacement": displacement,
        "stress": stress,
    })
}

/// The smallest element size `max_elements` allows for a body of `volume`, as the mesher
/// works it out. A smaller request would only tessellate the surface for a size never used.
pub fn size_floor(volume: f64, max_elements: usize) -> f64 {
    (TETS_PER_SIZE_CUBED * volume / max_elements.max(1) as f64).cbrt()
}

/// The default element size: near `max_elements * fill` elements for the body's volume, and at least `through`
/// elements through its typical thickness `2 V / A`.
pub fn default_size(volume: f64, area: f64, max_elements: usize, fill: f64, through: f64) -> f64 {
    let target = (max_elements as f64 * fill).max(1.0);
    let by_count = (TETS_PER_SIZE_CUBED * volume / target).cbrt();
    let thickness = 2.0 * volume / area;
    if thickness.is_finite() && thickness > 0.0 {
        by_count.min(thickness / through)
    } else {
        by_count
    }
}

fn triangle_area(p: &[[f64; 3]], t: &[u32; 3]) -> [f64; 3] {
    let [a, b, c] = t.map(|i| p[i as usize]);
    cross(sub(b, a), sub(c, a)).map(|x| x / 2.0)
}

/// Isosurface stuffing rounds sharp edges within about an element, so tagged elements miss a face's true
/// area. A planar pressure becomes its face's exact force, a curved one is scaled to the true area.
fn exact_pressures(
    loads: Vec<Load>,
    surface: &SurfaceMesh,
    planar: &[bool],
    mesh: &TetMesh,
) -> (Vec<Load>, Vec<usize>) {
    let faces = surface.face_ids.iter().chain(&mesh.boundary_face).copied().max().map_or(0, |m| m as usize + 1);
    let mut vector = vec![[0.0; 3]; faces];
    let mut area = vec![0.0; faces];
    for (t, &f) in surface.triangles.iter().zip(&surface.face_ids) {
        let s = triangle_area(&surface.positions, t);
        let v = &mut vector[f as usize];
        *v = [v[0] + s[0], v[1] + s[1], v[2] + s[2]];
        area[f as usize] += dot(s, s).sqrt();
    }
    let mut meshed = vec![0.0; faces];
    for (t, &f) in mesh.boundary.iter().zip(&mesh.boundary_face) {
        let s = triangle_area(&mesh.nodes, t);
        meshed[f as usize] += dot(s, s).sqrt();
    }
    let (mut out, mut origin) = (Vec::with_capacity(loads.len()), Vec::with_capacity(loads.len()));
    for (i, load) in loads.into_iter().enumerate() {
        let LoadKind::Pressure(p) = load.kind else {
            out.push(load);
            origin.push(i);
            continue;
        };
        let (flat, curved): (Vec<u32>, Vec<u32>) =
            load.faces.iter().copied().partition(|&f| planar.get(f as usize).copied().unwrap_or(false));
        for f in flat {
            let s = vector[f as usize];
            out.push(Load { faces: vec![f], kind: LoadKind::Force(s.map(|x| -p * x)) });
            origin.push(i);
        }
        if !curved.is_empty() {
            let real: f64 = curved.iter().map(|&f| area[f as usize]).sum();
            let tagged: f64 = curved.iter().map(|&f| meshed[f as usize]).sum();
            let scale = if real > 0.0 && tagged > 0.0 { real / tagged } else { 1.0 };
            out.push(Load { faces: curved, kind: LoadKind::Pressure(p * scale) });
            origin.push(i);
        }
    }
    (out, origin)
}

/// A solver error about a load, pointed back at the load the request numbered.
fn renumber_load(e: SolveError, origin: &[usize]) -> SolveError {
    let back = |l: usize| origin.get(l).copied().unwrap_or(l);
    match e {
        SolveError::EmptyLoad { load } => SolveError::EmptyLoad { load: back(load) },
        SolveError::InvalidLoad { load } => SolveError::InvalidLoad { load: back(load) },
        SolveError::MissingLoadFace { load, face } => SolveError::MissingLoadFace { load: back(load), face },
        other => other,
    }
}

/// Too large for memory names the element limit that would fit: a solid mesh's factor grows about as the
/// count to the 4/3, so the count that fits goes as the memory to the 3/4.
fn solve_error_text(e: &SolveError, elements: usize) -> String {
    match e {
        SolveError::Cancelled => "cancelled".into(),
        SolveError::TooLarge { needed, limit } => {
            let fits = elements as f64 * (*limit as f64 / *needed as f64).powf(0.75) * 0.9;
            let fits = ((fits / 1000.0).floor() as usize).max(1) * 1000;
            format!(
                "solving this mesh of {elements} elements needs about {:.1} GB of memory, more than the {:.1} GB it may use, set maxElements to about {fits} or use a larger size",
                *needed as f64 / 1e9,
                *limit as f64 / 1e9
            )
        }
        other => other.to_string(),
    }
}

/// The faces a study acts through: a support holds the nodes on its faces, a load pushes on the boundary triangles
/// tagged with its faces.
struct NeededFaces {
    held: Vec<u32>,
    loaded: Vec<u32>,
}

impl NeededFaces {
    fn holding(&self, mesh: &TetMesh) -> usize {
        self.held.iter().filter(|f| mesh.node_faces.iter().any(|p| p.1 == **f)).count()
    }

    fn loadable(&self, mesh: &TetMesh) -> bool {
        self.loaded.iter().all(|f| mesh.boundary_face.contains(f))
    }

    /// A narrow held face can carry a single row of nodes, and the body turns about a row whatever holds it.
    fn held_in_a_row(&self, mesh: &TetMesh) -> bool {
        let mut nodes = mesh.node_faces.iter().filter(|p| self.held.contains(&p.1)).map(|p| mesh.nodes[p.0 as usize]);
        let Some(a) = nodes.next() else { return false };
        let rest: Vec<[f64; 3]> = nodes.collect();
        let from_a = |p: [f64; 3]| dot(sub(p, a), sub(p, a));
        let far = rest.iter().copied().max_by(|p, q| from_a(*p).total_cmp(&from_a(*q))).unwrap_or(a);
        let along = sub(far, a);
        let reach = from_a(far);
        rest.iter().all(|&p| {
            let across = cross(along, sub(p, a));
            dot(across, across) <= 1e-6 * reach * reach
        })
    }

    fn carried_by(&self, mesh: &TetMesh) -> bool {
        self.holding(mesh) == self.held.len() && self.loadable(mesh) && !self.held_in_a_row(mesh)
    }

    /// The solver refuses a mesh without a loaded face, without any held face or held in one row, and only warns of
    /// some held face.
    fn solvable_on(&self, mesh: &TetMesh) -> bool {
        self.holding(mesh) > 0 && self.loadable(mesh) && !self.held_in_a_row(mesh)
    }
}

struct Retried {
    mesh: Result<(TetMesh, MeshStats), MeshError>,
    wall: Option<ThinWall>,
    /// Whether the mesh is another than the first, which a graded one does not show in its size.
    again: bool,
}

/// Meshes again with smaller elements after the automatic size came apart or lost a face the study needs, until a
/// mesh carries them or the finest that `ceiling` elements allow did not. A wall that came apart sets the size, as
/// shrinking by steps would stuff it for nothing, while a lost face has no such size and comes back by lattice phase.
/// Try smaller elements at thin walls and narrow faces first when that takes fewer elements.
fn mesh_finer(
    surface: &SurfaceMesh,
    volume: f64,
    first: Result<(TetMesh, MeshStats), MeshError>,
    ceiling: usize,
    needed: &NeededFaces,
    tick: &mut dyn FnMut() -> bool,
) -> Retried {
    let Some((mut h, mut came_apart)) = tried(&first) else {
        return Retried { mesh: first, wall: None, again: false };
    };
    let wall = match tetmesh::thinnest_wall(surface, 2.0 * h, tick) {
        Ok(wall) => wall,
        Err(e) => return Retried { mesh: Err(e), wall: None, again: false },
    };
    let floor = size_floor(volume, ceiling);
    let most = ceiling.min(even_retry(volume, h, wall.filter(|_| came_apart), ceiling));
    match graded(surface, h, wall, needed, most, tick) {
        Ok(m) if needed.carried_by(&m.0) => return Retried { mesh: Ok(m), wall, again: true },
        Err(MeshError::Cancelled) => return Retried { mesh: Err(MeshError::Cancelled), wall, again: false },
        _ => {}
    }
    let again = first.is_err();
    let mut kept = first;
    while h > floor {
        h = smaller(h, wall.filter(|_| came_apart), floor);
        match tetmesh::tetrahedralize(surface, &MeshOptions { size: h, max_tets: ceiling }, tick) {
            Ok(m) if needed.carried_by(&m.0) => return Retried { mesh: Ok(m), wall, again: true },
            Ok(m) => {
                came_apart = false;
                if kept.is_err() {
                    kept = Ok(m);
                }
            }
            Err(MeshError::TooThin { .. } | MeshError::TooSmall { .. }) => came_apart = true,
            Err(other) => return Retried { mesh: Err(other), wall, again: true },
        }
    }
    Retried { mesh: kept, wall, again }
}

/// The size of a mesh that finer elements may save, and whether it came apart.
fn tried(mesh: &Result<(TetMesh, MeshStats), MeshError>) -> Option<(f64, bool)> {
    match mesh {
        Ok((_, stats)) => Some((stats.size, false)),
        Err(MeshError::TooThin { size, .. } | MeshError::TooSmall { size, .. }) => Some((*size, true)),
        Err(_) => None,
    }
}

/// The next size after `h`, at most the one that keeps `lost`, the wall that came apart.
fn smaller(h: f64, lost: Option<ThinWall>, floor: f64) -> f64 {
    let to_keep = lost.map_or(f64::INFINITY, |w| w.thickness * WALL_SHARE);
    (h * RETRY_SHRINK).min(to_keep).max(floor)
}

/// About the elements the first even retry takes.
fn even_retry(volume: f64, h: f64, lost: Option<ThinWall>, ceiling: usize) -> usize {
    (TETS_PER_SIZE_CUBED * volume / smaller(h, lost, size_floor(volume, ceiling)).powi(3)) as usize
}

/// Elements of `h` with smaller ones at the walls and the needed faces too narrow for them. An error when nothing asks
/// for any, or when they take more than `most` elements.
fn graded(
    surface: &SurfaceMesh,
    h: f64,
    wall: Option<ThinWall>,
    needed: &NeededFaces,
    most: usize,
    tick: &mut dyn FnMut() -> bool,
) -> Result<(TetMesh, MeshStats), MeshError> {
    let size = wall.map_or(h, |w| needs::size_for(w.thickness, h));
    let mut walls = needs::thin_walls(surface, size, tick)?;
    if walls.least > most as f64 {
        return Err(MeshError::TooManyElements { max_tets: most });
    }
    let faces = needed.held.iter().chain(&needed.loaded).copied();
    walls.needs.extend(needs::narrow_faces(surface, faces, size, tick)?);
    if walls.needs.is_empty() {
        return Err(MeshError::TooThin { size, coarsening: Coarsening::None });
    }
    tetmesh::tetrahedralize_graded(surface, &MeshOptions { size, max_tets: most }, &walls.needs, tick)
}

/// Count the finer run's finished mesh, since counting before the cuts can overstate its price by a third.
fn graded_when_finer(
    surface: &SurfaceMesh,
    volume: f64,
    first: Option<(f64, bool)>,
    ceiling: usize,
    wall: Option<ThinWall>,
    needed: &NeededFaces,
    tick: &mut dyn FnMut() -> bool,
) -> Result<Option<usize>, Refusal> {
    let Some((h, came_apart)) = first else { return Ok(None) };
    let most = FINER_MAX_ELEMENTS.min(even_retry(volume, h, wall.filter(|_| came_apart), FINER_MAX_ELEMENTS));
    if most <= ceiling {
        return Ok(None);
    }
    match graded(surface, h, wall, needed, most, tick) {
        Ok((mesh, _)) if needed.carried_by(&mesh) => Ok(Some(mesh.tets.len())),
        Err(MeshError::Cancelled) => Err(mesh_error_text(&MeshError::Cancelled).into()),
        _ => Ok(None),
    }
}

/// What a run past the limits would take, so the person can ask for it once.
#[derive(Clone, Copy, Debug)]
struct Finer {
    elements: usize,
    seconds: u64,
}

impl Finer {
    fn of(elements: usize) -> Finer {
        Finer { elements, seconds: adapt::release_seconds(elements).ceil() as u64 }
    }

    fn of_compact(elements: usize) -> Finer {
        Finer { elements, seconds: adapt::release_compact_seconds(elements).ceil() as u64 }
    }

    /// The run past `ceiling` elements that should keep `wall`, when the lifted limits can hold it, so the button
    /// never promises a run the solver would refuse for memory.
    fn past(
        volume: f64,
        ceiling: usize,
        wall: Option<ThinWall>,
        graded: Option<usize>,
        limits: &StressLimits,
    ) -> Option<Finer> {
        Finer::within(volume, ceiling, wall, graded, solve::memory_limit_under(limits.finer_memory_cap))
    }

    fn within(
        volume: f64,
        ceiling: usize,
        wall: Option<ThinWall>,
        graded: Option<usize>,
        memory: u64,
    ) -> Option<Finer> {
        let floor = size_floor(volume, ceiling);
        // No wall found means no thin part to price it as, and a solid one asks more memory and time.
        let (holds, of): (_, fn(usize) -> Finer) = match wall {
            Some(_) => (adapt::elements_in_memory(memory), Finer::of),
            None => (adapt::elements_in_compact_memory(memory), Finer::of_compact),
        };
        let most = holds.min(FINER_MAX_ELEMENTS);
        let elements_at = |h: f64| (TETS_PER_SIZE_CUBED * volume / h.powi(3)).ceil() as usize;
        // The retry that fits shrinks once more below the wall's size, as the finer run's own retry does.
        let elements = match wall.map(|w| w.thickness * WALL_SHARE * RETRY_SHRINK) {
            Some(h) if h < floor => elements_at(h),
            // No size is known to bring a lost face back, so any finer mesh the memory holds may do.
            _ => elements_at(floor * FINER_STEP).min(most).max(ceiling + 1),
        };
        let elements = graded.filter(|&n| n > ceiling).map_or(elements, |n| n.min(elements));
        (elements <= most).then(|| of(elements))
    }
}

struct Refusal {
    message: String,
    finer: Option<Finer>,
}

impl From<String> for Refusal {
    fn from(message: String) -> Self {
        Refusal { message, finer: None }
    }
}

impl From<&str> for Refusal {
    fn from(message: &str) -> Self {
        message.to_string().into()
    }
}

fn wall_words(wall: Option<ThinWall>) -> String {
    let Some(ThinWall { thickness, at: [x, y, z], .. }) = wall else { return String::new() };
    let digits = if thickness < 1.0 { 2 } else { 1 };
    format!(", the thinnest wall is about {thickness:.digits$} mm thick, near ({x:.1}, {y:.1}, {z:.1}) mm")
}

fn mesh_error_text(e: &MeshError) -> String {
    match e {
        MeshError::Cancelled => "cancelled".into(),
        other => format!("the body could not be meshed, {other}"),
    }
}

/// What every pass builds its problem from, the request's lists as parsed, before any spot split a face.
struct Setup<'a> {
    id: &'a str,
    surface: &'a SurfaceMesh,
    planar: &'a [bool],
    supports: &'a [SupportOf],
    loads: &'a [(Load, Vec<Spot>)],
    given_fixed: &'a [u32],
    held: &'a [(u32, &'static str)],
    spots: &'a [Spot],
    labels: &'a [String],
    material: solve::Material,
    /// Density times gravity, N per cubic mm, before scaling to the real volume.
    weight: Option<[f64; 3]>,
    volume: f64,
    memory_cap: u64,
}

/// One solve on `mesh` as stuffed or refined. `held` lists every face and spot a support holds, sorted by id.
struct Pass {
    mesh: TetMesh,
    stats: MeshStats,
    sol: Solution,
    spotted: Option<Spotted>,
    held: Vec<(u32, &'static str)>,
}

impl Pass {
    fn solved(&self) -> &TetMesh {
        self.spotted.as_ref().map_or(&self.mesh, |s| &s.mesh)
    }
}

enum PassFail {
    Text(String),
    Solve(SolveError, usize),
}

impl PassFail {
    fn text(self) -> String {
        match self {
            PassFail::Text(t) => t,
            PassFail::Solve(e, elements) => solve_error_text(&e, elements),
        }
    }
}

fn solve_pass(
    mesh: TetMesh,
    stats: MeshStats,
    size: f64,
    s: &Setup,
    tick: &mut dyn FnMut() -> bool,
) -> Result<Pass, PassFail> {
    let spotted = if s.spots.is_empty() {
        None
    } else {
        Some(spotted(&mesh, s.spots, s.labels, s.id, size).map_err(PassFail::Text)?)
    };
    // The ids of the next `n` spots of the list, as one sorted set.
    let mut next = 0;
    let mut take = |n: usize| {
        let ids = spotted.as_ref().map_or(Vec::new(), |s| {
            let mut ids: Vec<u32> = s.of_spot[next..next + n].concat();
            ids.sort_unstable();
            ids.dedup();
            ids
        });
        next += n;
        ids
    };
    let mut held = s.held.to_vec();
    let supports: Vec<Support> = s
        .supports
        .iter()
        .map(|(kind, faces, list)| {
            let at = take(list.len());
            held.extend(at.iter().map(|&f| (f, "fixed spot")));
            let mut faces = faces.clone();
            faces.extend(at);
            Support {
                hold: match kind {
                    SupportKind::Fixed => Hold::Fixed,
                    SupportKind::Slider(surfaces) => Hold::Slider(surfaces.clone()),
                    SupportKind::Pinned(axes) => Hold::Pinned(axes.clone()),
                },
                faces,
            }
        })
        .collect();
    let kinds: Vec<LoadKind> = s.loads.iter().map(|l| l.0.kind).collect();
    let (mut loads, mut origin) =
        exact_pressures(s.loads.iter().map(|l| l.0.clone()).collect(), s.surface, s.planar, &mesh);
    if let Some(s) = &spotted {
        // A face a spot took part of is loaded through what is left of it and the parts
        // the spots took, and held the way it was through them all.
        for load in &mut loads {
            load.faces = load.faces.iter().flat_map(|&f| s.spread(f)).collect();
        }
        let split: Vec<(u32, &'static str)> = held
            .iter()
            .filter(|h| h.0 < s.first)
            .flat_map(|&(f, word)| s.spread(f).into_iter().map(move |id| (id, word)))
            .collect();
        held.extend(split);
    }
    for (i, (_, list)) in s.loads.iter().enumerate() {
        let at = take(list.len());
        if at.is_empty() {
            continue;
        }
        // A force is one total over its faces and spots together, a pressure pushes on
        // each as it is.
        match (kinds[i], origin.iter().position(|&o| o == i)) {
            (LoadKind::Force(_), Some(k)) => loads[k].faces.extend(at),
            (kind, _) => {
                loads.push(Load { faces: at, kind });
                origin.push(i);
            }
        }
    }
    // A fixed face or spot holds most, so it names the place whatever else holds it.
    held.sort_by_key(|&(f, word)| (f, !word.starts_with("fixed")));
    held.dedup_by_key(|h| h.0);
    let problem = Problem {
        mesh: spotted.as_ref().map_or(&mesh, |s| &s.mesh),
        material: s.material,
        fixed: s.given_fixed.to_vec(),
        supports,
        loads,
        // Scaled by true volume over mesh volume, as the mesh rounds edges within about an element, so the
        // weight is the real body's, as the pressures above are the real faces' loads.
        body_force: s.weight.map(|w| {
            let scale = if stats.volume > 0.0 { s.volume / stats.volume } else { 1.0 };
            w.map(|c| c * scale)
        }),
    };
    let long = &mut |f: &mut dyn FnMut()| crate::heartbeat::while_running(FACTOR_BEATS, f);
    let sol = solve::solve_capped(&problem, tick, long, s.memory_cap)
        .map_err(|e| PassFail::Solve(renumber_load(e, &origin), mesh.tets.len()))?;
    Ok(Pass { mesh, stats, sol, spotted, held })
}

/// Surface edges where a held face or spot meets free surface, on the mesh the pass solved. A slider's edge counts:
/// the Pinned lever's peak at its slider face end read 10.9, 13.9 and 25.9 MPa as the mesh got finer.
fn held_edges(mesh: &TetMesh, held: &[(u32, &'static str)]) -> Vec<[[f64; 3]; 2]> {
    let is_held = |t: usize| held.binary_search_by_key(&mesh.boundary_face[t], |h| h.0).is_ok();
    let mut by_edge: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (i, t) in mesh.boundary.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            by_edge.entry((a.min(b), a.max(b))).or_default().push(i);
        }
    }
    by_edge
        .iter()
        .filter(|(_, tris)| matches!(tris.as_slice(), &[s, t] if is_held(s) != is_held(t)))
        .map(|(&(a, b), _)| [mesh.nodes[a as usize], mesh.nodes[b as usize]])
        .collect()
}

/// Whether each tet's centroid lies farther than `reach` from every segment.
fn far_from(mesh: &TetMesh, segments: &[[[f64; 3]; 2]], reach: f64) -> Vec<bool> {
    mesh.tets
        .iter()
        .map(|t| {
            let c = [0, 1, 2].map(|k| t.iter().map(|&n| mesh.nodes[n as usize][k]).sum::<f64>() / 4.0);
            segments.iter().all(|s| segment_distance(c, s) > reach)
        })
        .collect()
}

/// The boundary nodes within `reach` of a sharp edge, where the stuffed boundary rounds the edge with kinked chords.
fn rounded_nodes(mesh: &TetMesh, sharp: &[[[f64; 3]; 2]], reach: f64) -> Vec<bool> {
    let mut keep = vec![false; mesh.nodes.len()];
    for &n in mesh.boundary.iter().flatten() {
        if !keep[n as usize] {
            keep[n as usize] = sharp.iter().any(|s| segment_distance(mesh.nodes[n as usize], s) <= reach);
        }
    }
    keep
}

/// The share of the peak `refined` could move it by, from the stress gaps of the tets of `cur` it split in place.
fn split_reach(cur: &Pass, refined: &TetMesh, e: f64) -> f64 {
    let vm = cur.sol.corner_von_mises();
    let (mut top, mut gap, mut split) = (Vec::new(), Vec::new(), Vec::new());
    for (i, (t, &eta)) in cur.mesh.tets.iter().zip(&cur.sol.element_error).enumerate() {
        top.push(t.iter().map(|&n| vm[n as usize]).fold(0.0, f64::max));
        let v = tetmesh::orient(&t.map(|n| cur.mesh.nodes[n as usize])).abs() / 6.0;
        // The complementary energy of a uniaxial stress gap d is d^2 / E per unit volume.
        gap.push(if v > 0.0 { (e * eta * eta / v).sqrt() } else { 0.0 });
        split.push(refined.tets.get(i) != Some(t));
    }
    adapt::reach(cur.sol.max_von_mises, &top, &gap, &split)
}

/// The tets touching solution node `node`: a corner, or either end of the edge a mid-edge node halves.
fn around(mesh: &TetMesh, sol: &Solution, node: u32) -> Vec<u32> {
    let ends: Vec<u32> =
        if (node as usize) < sol.corners { vec![node] } else { sol.edges[node as usize - sol.corners].to_vec() };
    (0..mesh.tets.len() as u32).filter(|&t| mesh.tets[t as usize].iter().any(|n| ends.contains(n))).collect()
}

pub fn stress_result(req: &Map<String, Value>, watch: &dyn Watch) -> JobResult {
    stress_result_with(req, watch, &StressLimits::default())
}

pub fn stress_result_with(req: &Map<String, Value>, watch: &dyn Watch, limits: &StressLimits) -> JobResult {
    let _beat = crate::heartbeat::install(watch.heartbeat());
    let _cancel = crate::cancel::install(watch.cancel_token());
    let (_, r) = match crate::inspect::exact_rebuild_request(req, watch) {
        Ok(x) => x,
        Err(e) => return e,
    };
    let errors = &r.errors;
    let Some(wanted) = req.get("body").and_then(Value::as_str) else {
        return refuse("name the body to analyze in 'body', by id or by name", errors);
    };
    let Some(body) = r.bodies.iter().find(|b| b.id == wanted).or_else(|| r.bodies.iter().find(|b| b.name == wanted))
    else {
        if r.bodies.is_empty() {
            if let Some(e) = errors.first() {
                let mut m = Map::new();
                m.insert("error".into(), e.wire());
                return JobResult::Json(m);
            }
            return refuse("the document has no bodies to analyze", errors);
        }
        let have: Vec<String> = r.bodies.iter().map(|b| format!("{} ({})", b.id, b.name)).collect();
        return refuse(&format!("there is no body '{wanted}', the bodies are {}", have.join(", ")), errors);
    };
    match analyse(req, &body.id, &body.name, &body.shape, watch, limits) {
        Ok(mut m) => {
            if !errors.is_empty() {
                m.insert("errors".into(), Value::Array(errors.iter().map(FeatureError::wire).collect()));
            }
            JobResult::Json(m)
        }
        Err(Refusal { message, finer }) => {
            let mut refused = refuse(&message, errors);
            if let (Some(f), JobResult::Json(m)) = (finer, &mut refused) {
                if let Some(error) = m.get_mut("error").and_then(Value::as_object_mut) {
                    error.insert("finer".into(), json!({"elements": f.elements, "seconds": f.seconds}));
                }
            }
            refused
        }
    }
}

fn analyse(
    req: &Map<String, Value>,
    id: &str,
    name: &str,
    live: &Shape,
    watch: &dyn Watch,
    limits: &StressLimits,
) -> Result<Map<String, Value>, Refusal> {
    let material = material_of(req.get("material"))?;
    let making = making_of(req, &material)?;
    let gravity = gravity_of(req.get("gravity"))?;
    let density = match (gravity, material.density) {
        (None, _) => None,
        (Some(_), Some(d)) => Some(d),
        (Some(_), None) => {
            return Err(
                "gravity needs the material's density in g/cm3, add density to the material or turn gravity off".into(),
            )
        }
    };
    let size = positive(req, "size")?;
    let refine = refine_of(req.get("refine"))?;
    let finer_asked = size.is_none() && req.get("finer") == Some(&Value::Bool(true));
    let started = Instant::now();
    let mut warnings: Vec<String> = Vec::new();
    let asked_elements = positive(req, "maxElements")?;
    let max_elements = match asked_elements {
        None => DEFAULT_MAX_ELEMENTS,
        Some(n) if n > MAX_ELEMENTS as f64 => {
            warnings.push(format!(
                "maxElements is capped at {MAX_ELEMENTS}, and above about 50000 elements a compact part usually needs more memory than the solver may use"
            ));
            MAX_ELEMENTS
        }
        Some(n) => (n.trunc() as usize).max(1),
    };

    let solids = kernel::count(live, Kind::Solid);
    if solids == 0 {
        return Err(format!("{id} is not a solid, it has no volume to analyze").into());
    }
    if solids > 1 {
        return Err(format!(
            "{id} is {solids} separate solids, the analysis takes one solid, split it into bodies or join the pieces"
        )
        .into());
    }
    let open = kernel::open_edge_count(live);
    if open > 0 {
        return Err(format!(
            "{id} is not closed, {open} of its edges bound only one face, so it has no inside to analyze"
        )
        .into());
    }
    let sound = crate::soundness::of(live);
    if let Some(why) = sound.fault() {
        return Err(format!("{id} {why}, the analysis needs one closed solid").into());
    }
    // Not turned over here: the faces a support or a load names were picked
    // on the body as it is, and a pressure pushes along their normals.
    if sound.inside_out() {
        return Err(
            format!("{id} {}, the analysis needs a solid that faces outward", crate::soundness::INSIDE_OUT).into()
        );
    }
    let shape = kernel::copy(live).map_err(|e| format!("{id} could not be copied for meshing, {e}"))?;
    let volume = kernel::volume(&shape).abs();
    let area = kernel::area(&shape).abs();
    if !(volume > 0.0 && area > 0.0) {
        return Err(format!("{id} encloses no volume").into());
    }
    let thickness = 2.0 * volume / area;

    let fixed_sel = req.get("fixed").unwrap_or(&Value::Null);
    let has_supports = selector_list(req.get("supports").unwrap_or(&Value::Null)).iter().any(|s| !s.is_null());
    if selector_list(fixed_sel).is_empty() && !has_supports {
        return Err(
            "no face is fixed, fix at least one face or add a support (fixed, pinned or slider) so the body is held"
                .into(),
        );
    }
    let given_fixed =
        if selector_list(fixed_sel).is_empty() { Vec::new() } else { face_ids(&shape, id, fixed_sel, "", "fixed")? };
    let supports = supports_of(&shape, id, req.get("supports"))?;
    // Every face held in all three directions, by `fixed` or a fixed support.
    let mut fixed = given_fixed.clone();
    // Every face any support holds, with how the first support to name it holds it.
    let mut held: Vec<(u32, &'static str)> = given_fixed.iter().map(|&f| (f, "fixed")).collect();
    for (kind, faces, _) in &supports {
        if *kind == SupportKind::Fixed {
            fixed.extend(faces);
        }
        held.extend(faces.iter().map(|&f| (f, kind.word())));
    }
    fixed.sort_unstable();
    fixed.dedup();
    let loads = loads_of(&shape, id, req.get("loads"), gravity.is_some())?;
    // A fixed face does not move, so a load only on fixed faces goes straight into the
    // fixture and does nothing to the part.
    let dead: Vec<usize> = (0..loads.len())
        .filter(|&i| {
            let (load, spots) = &loads[i];
            spots.is_empty() && load.faces.iter().all(|f| fixed.binary_search(f).is_ok())
        })
        .collect();
    if dead.len() == loads.len() && gravity.is_none() {
        return Err(if loads.len() == 1 {
            "the load is only on fixed faces, a fixed face does not move, so the load pushes on the fixture and not the part, load a face that is not fixed".into()
        } else {
            "every load is only on fixed faces, a fixed face does not move, so the loads push on the fixture and not the part, load a face that is not fixed".into()
        });
    }
    for i in dead {
        warnings.push(format!(
            "{} is only on fixed faces, so it pushes on the fixture and does nothing to the part",
            named("load", "loads", i)
        ));
    }

    // Every mode starts on Off's mesh, so refining only adds: a coarser start refused walls Off meshes and bent thin
    // plates 15 to 20% too far.
    let requested = size.unwrap_or_else(|| default_size(volume, area, max_elements, DEFAULT_FILL, 2.0));
    // The mesher grows a size below the floor anyway, and the surface is triangulated for the size used,
    // so a curved part tessellated far finer takes minutes and gigabytes for nothing.
    let effective = requested.max(size_floor(volume, max_elements));
    let deflection = (effective * SURFACE_DEFLECTION).clamp(1e-3, 0.2);
    let (surface, planar) = crate::heartbeat::while_running(Duration::from_secs(120), || {
        let access = MeshAccess::new(&shape);
        let t = tessellate(
            &shape,
            &access,
            MeshParams {
                linear: deflection,
                angular: SURFACE_ANGLE,
                interior: 1.0,
                relative: false,
                display: false,
                force_remesh: true,
            },
        );
        let planar: Vec<bool> = (0..access.face_count()).map(|f| access.face_plane_normal(f).is_some()).collect();
        (weld(&t.positions, &t.indices, &t.face_ids), planar)
    });
    if surface.triangles.is_empty() {
        return Err(format!("{id} could not be triangulated").into());
    }
    let open = open_edges(&surface);
    if open > 0 {
        return Err(format!(
            "the surface of {id} does not close once triangulated, {open} of its mesh edges are open, so it has no inside to fill"
        ).into());
    }

    let mut tick = || {
        crate::heartbeat::beat();
        !(watch.cancelled() || crate::cancel::requested())
    };
    let first = tetmesh::tetrahedralize(&surface, &MeshOptions { size: effective, max_tets: max_elements }, &mut tick);
    let needed = NeededFaces {
        held: held.iter().map(|h| h.0).collect(),
        loaded: loads.iter().flat_map(|l| l.0.faces.iter().copied()).collect(),
    };
    let mut retried = false;
    let mut offer = None;
    let mut gave_up_at = String::new();
    let meshed = if size.is_some() || first.as_ref().is_ok_and(|m| needed.carried_by(&m.0)) {
        first
    } else {
        // A mesh the solver takes runs today with a warning, so its retry stays within the elements asked for.
        let solvable = first.as_ref().is_ok_and(|m| needed.solvable_on(&m.0));
        let ceiling = if solvable {
            max_elements
        } else if finer_asked {
            FINER_MAX_ELEMENTS
        } else if asked_elements.is_some() && refine != Refine::Fine {
            // Fine names its elements to start finer, so it must not give up before Standard does.
            max_elements
        } else {
            limits.auto_elements.min(adapt::release_elements_within(limits.retry_seconds)).max(max_elements)
        };
        let initial = tried(&first);
        let Retried { mesh, wall, again } = mesh_finer(&surface, volume, first, ceiling, &needed, &mut tick);
        retried = again;
        let gave_up = match &mesh {
            Ok(m) => !needed.solvable_on(&m.0),
            Err(e) => {
                matches!(e, MeshError::TooThin { .. } | MeshError::TooSmall { .. } | MeshError::TooManyElements { .. })
            }
        };
        if gave_up {
            gave_up_at = wall_words(wall);
            if !finer_asked {
                let graded = graded_when_finer(&surface, volume, initial, ceiling, wall, &needed, &mut tick)?;
                offer = Finer::past(volume, ceiling, wall, graded, limits);
            }
        }
        mesh
    };
    let (mesh, stats) = meshed.map_err(|e| Refusal { message: mesh_error_text(&e) + &gave_up_at, finer: offer })?;

    // Every spot in one list, the supports' first, each with its name for a refusal.
    let mut spots = Vec::new();
    let mut labels = Vec::new();
    for (i, (_, _, list)) in supports.iter().enumerate() {
        spots.extend(list);
        labels.extend((0..list.len()).map(|k| format!("spot {} of {}", k + 1, named("support", "supports", i))));
    }
    for (i, (_, list)) in loads.iter().enumerate() {
        spots.extend(list);
        labels.extend((0..list.len()).map(|k| format!("spot {} of {}", k + 1, named("load", "loads", i))));
    }
    let setup = Setup {
        id,
        surface: &surface,
        planar: &planar,
        supports: &supports,
        loads: &loads,
        given_fixed: &given_fixed,
        held: &held,
        spots: &spots,
        labels: &labels,
        material: match making.1 {
            Some(normal) => solve::Material::layered(material.e, material.nu, material.layers.stiffness, normal),
            None => solve::Material::Isotropic { e: material.e, nu: material.nu },
        },
        weight: gravity.zip(density).map(|(g, d)| body_force(d, g)),
        volume,
        memory_cap: if finer_asked { limits.finer_memory_cap } else { limits.memory_cap },
    };
    let h0 = stats.size;
    let mut cur = solve_pass(mesh, stats, h0, &setup, &mut tick).map_err(|e| {
        let finer = match &e {
            PassFail::Solve(SolveError::TooLarge { needed, .. }, elements)
                if retried && !finer_asked && *needed <= solve::memory_limit_under(limits.finer_memory_cap) =>
            {
                Some(Finer::of_compact(*elements))
            }
            _ => offer,
        };
        Refusal { message: e.text() + &gave_up_at, finer }
    })?;
    let mut finest = refine::finest(&cur.mesh);
    let mut passes = vec![(cur.mesh.tets.len(), cur.sol.max_von_mises)];
    let mut last_secs = started.elapsed().as_secs_f64();
    let plan = refine.plan();
    let reference = cur.mesh.tets.len().max((max_elements as f64 * DEFAULT_FILL) as usize);
    let corners = inside_corners(&surface);
    let mut sharp = sharp_edges(&surface, false);
    sharp.extend_from_slice(&corners);
    let mut stopped = None;
    let mut stop = if refine == Refine::Off { "off" } else { "passes" };
    loop {
        let counts: Vec<usize> = passes.iter().map(|p| p.0).collect();
        let Some(cap) = adapt::next_cap(&plan, max_elements, &counts, reference) else {
            if counts.len() <= plan.passes {
                stop = "elements";
            }
            break;
        };
        if adapt::over_time(started.elapsed().as_secs_f64(), last_secs, cur.mesh.tets.len(), cap, limits.refine_seconds)
        {
            stopped = Some("to stay within about a minute");
            stop = "time";
            break;
        }
        let t = Instant::now();
        let mut singular = held_edges(cur.solved(), &cur.held);
        singular.extend_from_slice(&corners);
        let eligible = far_from(&cur.mesh, &singular, CORNER_REACH * h0);
        let first = around(&cur.mesh, &cur.sol, cur.sol.max_von_mises_node);
        let marked = adapt::mark(&cur.sol.element_error, &eligible, &first, THETA);
        if marked.is_empty() {
            stop = "unrefinable";
            break;
        }
        let keep = rounded_nodes(&cur.mesh, &sharp, ROUNDED_REACH * h0);
        let opts =
            RefineOptions { max_tets: cap, min_edge: plan.min_edge_share * h0, size: h0, keep, depth: BISECTIONS };
        let r = refine::refine(&surface, &cur.mesh, &marked, &opts, &mut tick).map_err(|e| mesh_error_text(&e))?;
        if r.split == 0 || r.stats.min_dihedral_deg < MIN_REFINED_DIHEDRAL {
            stop = "unrefinable";
            break;
        }
        // Fine is chosen to look closer, so it solves every pass its budget allows.
        if refine == Refine::Standard && adapt::settled(split_reach(&cur, &r.mesh, setup.material.stiffest())) {
            stop = "settled";
            break;
        }
        match solve_pass(r.mesh, r.stats, h0, &setup, &mut tick) {
            Ok(next) => {
                finest = r.finest;
                passes.push((next.mesh.tets.len(), next.sol.max_von_mises));
                cur = next;
                last_secs = t.elapsed().as_secs_f64();
            }
            Err(PassFail::Solve(SolveError::TooLarge { .. }, _)) => {
                stopped = Some("as a finer mesh needs more memory than the solver may use");
                stop = "memory";
                break;
            }
            Err(e) => return Err(e.text().into()),
        }
    }
    let Pass { mesh, stats, sol, spotted, held } = cur;
    let solved = spotted.as_ref().map_or(&mesh, |s| &s.mesh);

    // Warnings, most telling first.
    let bb = kernel::bbox(&shape).unwrap_or([0.0; 6]);
    let smallest = (0..3).map(|k| bb[k + 3] - bb[k]).fold(f64::INFINITY, f64::min);
    if smallest.is_finite() && sol.max_displacement > smallest / 10.0 {
        warnings.push(format!(
            "the largest deflection, {:.3} mm, is more than a tenth of the part's smallest size ({:.3} mm), a linear analysis is not trustworthy for deflection this large",
            sol.max_displacement, smallest
        ));
    }
    let peak = sol.max_von_mises;
    let place_of = |node: u32| {
        let mut place = peak_place(solved, &sol, node, &held);
        if let Some(s) = &spotted {
            place.face = place.face.map(|f| s.face(f));
        }
        place
    };
    let peak_at = sol.nodes[sol.max_von_mises_node as usize];
    let failure = judge(&sol, &material, making);
    // Where the part gives, which without a strength is where the stress peaks.
    let weakest = failure.as_ref().map_or(sol.max_von_mises_node, |f| f.node);
    let weakest_at = sol.nodes[weakest as usize];
    let place = place_of(weakest);
    let at_inside_corner = corners.iter().any(|s| segment_distance(weakest_at, s) <= CORNER_REACH * h0);
    let rough = peak > 0.0 && (at_inside_corner || place.support_edge.is_some());
    if rough {
        let spot = match place.support_edge {
            Some("fixed spot") if !at_inside_corner => "where a fixed spot ends".to_string(),
            Some(word) if !at_inside_corner => format!("where a {word} face ends"),
            _ => "at a sharp inside corner".to_string(),
        };
        warnings.push(format!(
            "the peak stress is {spot}, stress at a sharp inside corner or where a support ends grows as the mesh is refined, look at the color away from it"
        ));
    }
    let peaks: Vec<f64> = passes.iter().map(|p| p.1).collect();
    if let (false, Some(share)) = (rough, adapt::unsettled(&peaks)) {
        let further = if refine == Refine::Fine { "allowing more elements" } else { "a fine refinement" };
        warnings.push(format!(
            "the peak stress moved by {:.0}% with the last refinement, so it may not have settled yet, {further} reads it more closely",
            share * 100.0
        ));
    }
    if let Some(why) = stopped {
        warnings.push(format!(
            "the refinement stopped after {} of its passes {why}, so the peak may read lower than it is",
            passes.len() - 1
        ));
    }
    if stats.size > thickness / 2.0 * 1.0001 {
        warnings.push(format!(
            "the elements ({:.3} mm) are larger than half the part's typical thickness (2 V / A, {:.3} mm), so its thinnest walls may have fewer than 2 elements through them and read stiffer than they are, use a smaller size or allow more elements",
            stats.size, thickness
        ));
    }
    // A finer retry sizes the mesh by its thinnest wall, not by the element limit.
    if !retried && stats.size > requested * 1.0001 {
        warnings.push(format!(
            "the element size grew from {requested:.3} mm to {:.3} mm to stay within {max_elements} elements, allow more elements for a finer mesh",
            stats.size
        ));
    }
    if !sol.missing_fixed.is_empty() {
        let n = sol.missing_fixed.len();
        let which = if has_supports { "held" } else { "fixed" };
        warnings.push(format!(
            "{n} of the {which} faces got no elements, they are narrower than the element size and hold nothing"
        ));
    }
    if let Some(s) = &spotted {
        for &i in &s.small {
            warnings.push(format!(
                "{} (radius {:.3} mm) is smaller than the elements ({:.3} mm), so it takes about one of them and the stress right at it is rough, use a larger radius or a smaller element size",
                labels[i], spots[i].radius, stats.size
            ));
        }
    }
    if material.printed && making.1.is_none() && making.0.is_none_or(|m| m == Made::Printed) {
        warnings.push(
            "printed parts are weaker across their layers than these bulk values, often by half, so keep a margin when the load pulls the layers apart"
                .into(),
        );
    }

    let disp_node = sol.max_displacement_node as usize;
    let mut out = Map::new();
    out.insert("body".into(), json!(id));
    out.insert("name".into(), json!(name));
    let mut mat = json!({"name": material.name, "E": material.e, "nu": material.nu});
    mat["yield"] = material.yield_strength.map_or(Value::Null, |y| json!(y));
    mat["density"] = material.density.map_or(Value::Null, |d| json!(d));
    if let Some(u) = material.ultimate {
        mat["ultimate"] = json!(u);
    }
    out.insert("material".into(), mat);
    if let Some(made) = making.0 {
        out.insert("made".into(), json!(made.word()));
    }
    if let Some(normal) = making.1 {
        let Layers { strength, stiffness } = material.layers;
        out.insert("layers".into(), json!({"normal": r3(normal), "strength": strength, "stiffness": stiffness}));
    }
    out.insert(
        "mesh".into(),
        json!({
            "nodes": sol.nodes.len(),
            "elements": sol.elements,
            "size": py_round(stats.size, 4),
            "finest": py_round(finest, 4),
            "minDihedral": py_round(stats.min_dihedral_deg, 1),
            "passes": passes.iter().map(|&(n, peak)| json!({"elements": n, "maxVonMises": r6(peak)})).collect::<Vec<_>>(),
            "stop": stop,
        }),
    );
    out.insert(
        "maxVonMises".into(),
        json!({"value": r6(peak), "at": r3(peak_at), "face": place_of(sol.max_von_mises_node).face}),
    );
    out.insert(
        "maxDisplacement".into(),
        json!({
            "value": r6(sol.max_displacement),
            "at": r3(sol.nodes[disp_node]),
            "vector": r3(sol.displacement[disp_node]),
        }),
    );
    out.insert("safetyFactor".into(), failure.as_ref().map_or(Value::Null, |f| r6(f.safety())));
    let how = failure.map(|f| {
        json!({
            "mode": f.mode,
            "at": r3(weakest_at),
            "face": place.face,
            "stress": r6(f.stress),
            "strength": r6(f.strength),
            "needs": f.needs,
        })
    });
    out.insert("failure".into(), how.unwrap_or(Value::Null));
    out.insert("applied".into(), r3(sol.applied));
    out.insert("weight".into(), sol.weight.map_or(Value::Null, r3));
    out.insert("reaction".into(), r3(sol.reaction));
    out.insert("reactions".into(), Value::Array(sol.reactions.iter().map(|&r| r3(r)).collect()));
    out.insert("warnings".into(), json!(warnings));
    out.insert("surface".into(), surface_of(&mesh, &sol));
    Ok(out)
}

#[cfg(test)]
#[path = "stress_finer_tests.rs"]
mod finer_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_ignore_case_and_take_other_spellings() {
        assert_eq!(preset("pla").unwrap().e, 3500.0);
        assert_eq!(preset("Nylon").unwrap().name, "PA12 nylon");
        assert_eq!(preset("ALUMINUM").unwrap().name, "aluminum 6061-T6");
        assert_eq!(preset("aluminium").unwrap().yield_strength, Some(275.0));
        assert_eq!(preset("aluminium 6061-T6").unwrap().name, "aluminum 6061-T6", "a saved study holds it");
        assert_eq!(preset(" steel ").unwrap().e, 210000.0);
        assert!(preset("unobtainium").is_none());
        assert!(material_of(Some(&json!("wood"))).unwrap_err().contains("PLA, PETG"));
        let custom = material_of(Some(&json!({"E": 2000, "nu": 0.3, "yield": 30, "name": "my PETG"}))).unwrap();
        assert_eq!((custom.name.as_str(), custom.e, custom.yield_strength), ("my PETG", 2000.0, Some(30.0)));
        assert!(material_of(Some(&json!({"E": 2000, "nu": 0.6}))).is_err());
    }

    #[test]
    fn gravity_reads_as_a_force_per_volume_in_newtons() {
        assert_eq!(gravity_of(None), Ok(None));
        assert_eq!(gravity_of(Some(&json!(false))), Ok(None));
        assert_eq!(gravity_of(Some(&json!(true))), Ok(Some([0.0, 0.0, -STANDARD_GRAVITY])));
        assert_eq!(gravity_of(Some(&json!([1, 2, 3]))), Ok(Some([1.0, 2.0, 3.0])));
        assert!(gravity_of(Some(&json!([1, 2]))).is_err());
        // A vector of no length pulls nowhere, so it is no gravity.
        assert_eq!(gravity_of(Some(&json!([0, 0, 0]))), Ok(None));
        assert_eq!(gravity_of(Some(&json!([0, -0.0, 1e-300]))), Ok(None));
        // A litre of water, 1 g/cm3 over a million cubic mm, weighs 9.81 N.
        let b = body_force(1.0, [0.0, 0.0, -9.81]);
        assert!((b[2] * 1e6 + 9.81).abs() < 1e-12, "{b:?}");
        assert_eq!(preset("PLA").unwrap().density, Some(1.24));
        assert_eq!(preset("steel").unwrap().density, Some(7.85));
        let custom = material_of(Some(&json!({"E": 2000, "nu": 0.3}))).unwrap();
        assert_eq!(custom.density, None);
        assert!(material_of(Some(&json!({"E": 2000, "nu": 0.3, "density": 0}))).is_err());
    }

    #[test]
    fn the_size_floor_is_where_the_element_limit_lands() {
        // A hemisphere of radius 150: a size of 0.05 would triangulate its dome for elements
        // three hundred times smaller than the ones the limit allows.
        let v = 2.0 / 3.0 * std::f64::consts::PI * 150.0f64.powi(3);
        let floor = size_floor(v, DEFAULT_MAX_ELEMENTS);
        assert!(floor > 14.0 && floor < 15.0, "{floor}");
        let count = TETS_PER_SIZE_CUBED * v / floor.powi(3);
        assert!((count - DEFAULT_MAX_ELEMENTS as f64).abs() < 1.0, "{count}");
    }

    #[test]
    fn too_large_for_the_memory_names_a_limit_that_fits() {
        let e = SolveError::TooLarge { needed: 3_900_000_000, limit: 3_200_000_000 };
        let text = solve_error_text(&e, 60_000);
        assert!(
            text.contains("mesh of 60000 elements needs about 3.9 GB")
                && text.contains("set maxElements to about 46000"),
            "{text}"
        );
    }

    #[test]
    fn a_segment_measures_to_its_nearest_point() {
        let s = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0]];
        assert_eq!(segment_distance([5.0, 3.0, 4.0], &s), 5.0);
        assert_eq!(segment_distance([-3.0, 4.0, 0.0], &s), 5.0);
        assert_eq!(segment_distance([13.0, 0.0, 4.0], &s), 5.0);
    }
}
