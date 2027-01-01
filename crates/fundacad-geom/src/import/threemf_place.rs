//! Where a 3MF puts its objects: the build items and the components they are made of.

use std::collections::HashMap;

use indexmap::IndexMap;

use super::mesh::MeshObject;
use super::scan::{too_dense_for_a_scan, MAX_SCAN_TRIANGLES};

/// The lower cased part name and the object's id in it.
pub type Key = (String, String);

/// Three axes and an origin, as the `transform` attribute lists them.
pub type Place = [f64; 12];

const HOME: Place = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];
const MAX_DEPTH: usize = 32;
const MAX_PLACED: usize = 200_000;

#[derive(Default)]
pub struct Object {
    pub name: Option<String>,
    pub mesh: Option<MeshObject>,
    pub components: Vec<Use>,
}

pub struct Use {
    pub of: Key,
    pub at: Place,
}

/// Millimetres in a unit of a `model` element, which means millimetres when it names none.
pub fn mm_per_unit(unit: Option<&str>) -> Result<f64, String> {
    match unit.map(str::trim) {
        None | Some("") => Ok(1.0),
        Some(name) if name.eq_ignore_ascii_case("micron") => Ok(0.001),
        Some(name) => match crate::export::UNITS.iter().find(|u| u.2.eq_ignore_ascii_case(name)) {
            Some(u) => Ok(u.1),
            None => Err(format!("the unit '{name}' is not known")),
        },
    }
}

/// The part a `path` attribute names, as a [`Key`] holds it.
pub fn part_key(path: &str) -> String {
    path.trim_start_matches('/').to_ascii_lowercase()
}

/// A `transform` with its origin in millimetres.
pub fn place(transform: Option<&str>, mm: f64) -> Option<Place> {
    let Some(text) = transform else { return Some(HOME) };
    let numbers: Vec<f64> = text.split_whitespace().map(|n| n.parse().ok()).collect::<Option<_>>()?;
    let mut at: Place = numbers.try_into().ok()?;
    at[9..].iter_mut().for_each(|v| *v *= mm);
    at.iter().all(|v| v.is_finite()).then_some(at)
}

fn turned(v: &[f64], at: &Place) -> [f64; 3] {
    [0, 1, 2].map(|k| v[0] * at[k] + v[1] * at[3 + k] + v[2] * at[6 + k])
}

fn moved(v: &[f64], at: &Place) -> [f64; 3] {
    let t = turned(v, at);
    [0, 1, 2].map(|k| t[k] + at[9 + k])
}

/// `inner` first, then `outer`.
fn chain(inner: &Place, outer: &Place) -> Place {
    let mut out = HOME;
    for row in 0..3 {
        out[row * 3..row * 3 + 3].copy_from_slice(&turned(&inner[row * 3..row * 3 + 3], outer));
    }
    out[9..].copy_from_slice(&moved(&inner[9..], outer));
    out
}

fn mirrors(at: &Place) -> bool {
    let cross = [at[4] * at[8] - at[5] * at[7], at[5] * at[6] - at[3] * at[8], at[3] * at[7] - at[4] * at[6]];
    at[0] * cross[0] + at[1] * cross[1] + at[2] * cross[2] < 0.0
}

struct Placed {
    of: Key,
    at: Place,
    name: Option<String>,
}

struct Walk<'a> {
    objects: &'a IndexMap<Key, Object>,
    out: Vec<Placed>,
    left: usize,
    triangles: u64,
}

impl Walk<'_> {
    fn visit(&mut self, u: &Use, outer: &Place, name: Option<&str>, depth: usize) -> Result<(), String> {
        if depth > MAX_DEPTH {
            return Err("the parts of this 3MF file are nested too deep to import".into());
        }
        self.left = self.left.checked_sub(1).ok_or("this 3MF file places too many parts to import")?;
        let Some(object) = self.objects.get(&u.of) else { return Ok(()) };
        let at = chain(&u.at, outer);
        let name = object.name.as_deref().filter(|n| !n.trim().is_empty()).or(name);
        if let Some(mesh) = object.mesh.as_ref().filter(|m| m.idx.len() >= 3) {
            self.triangles += (mesh.idx.len() / 3).max(mesh.pos.len() / 9) as u64;
            if self.triangles > MAX_SCAN_TRIANGLES {
                return Err(too_dense_for_a_scan(self.triangles));
            }
            self.out.push(Placed { of: u.of.clone(), at, name: name.map(str::to_owned) });
        }
        object.components.iter().try_for_each(|c| self.visit(c, &at, name, depth + 1))
    }
}

/// The meshes where the build items put them. A file that builds nothing gives every mesh once, as it is drawn.
pub fn placed(mut objects: IndexMap<Key, Object>, items: &[Use]) -> Result<Vec<MeshObject>, String> {
    let mut walk = Walk { objects: &objects, out: Vec::new(), left: MAX_PLACED, triangles: 0 };
    items.iter().try_for_each(|i| walk.visit(i, &HOME, None, 0))?;
    let placements = walk.out;
    if placements.is_empty() {
        let own = |o: Object| o.mesh.map(|m| MeshObject { name: o.name, ..m });
        return Ok(objects.into_values().filter_map(own).collect());
    }
    let mut uses: HashMap<Key, usize> = HashMap::new();
    for p in &placements {
        *uses.entry(p.of.clone()).or_insert(0) += 1;
    }
    let mut out = Vec::with_capacity(placements.len());
    for p in placements {
        let (Some(object), Some(left)) = (objects.get_mut(&p.of), uses.get_mut(&p.of)) else { continue };
        *left -= 1;
        let mesh = if *left == 0 { object.mesh.take() } else { object.mesh.clone() };
        let Some(mut mesh) = mesh else { continue };
        mesh.name = p.name;
        if p.at != HOME {
            mesh.pos.chunks_exact_mut(3).for_each(|v| v.copy_from_slice(&moved(v, &p.at)));
            if mirrors(&p.at) {
                mesh.idx.chunks_exact_mut(3).for_each(|t| t.swap(1, 2));
            }
        }
        out.push(mesh);
    }
    Ok(out)
}
