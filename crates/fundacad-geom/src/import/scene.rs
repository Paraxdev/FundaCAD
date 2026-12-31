//! A mesh file with what its triangles wear: texture coordinates, normals and materials with their pictures. It
//! becomes an editable solid whose faces vote on a material, or a reference mesh with one face per material that
//! keeps the coordinates. The reply carries the materials for the app to add, `worn` naming one for every face of
//! every body in the order the import feature makes them.

#[cfg(test)]
#[path = "scene_tests.rs"]
mod tests;

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

use fundacad_protocol::body::NO_UV;
use indexmap::IndexMap;
use opencascade::mesh_access::MeshAccess;
use opencascade::mesh_import as occ;
use opencascade::primitives::Shape;
use serde_json::{json, Map, Value};

use super::blobstore::BlobStore;
use super::Imported;
use crate::kernel;
use crate::mesh::{self, MeshParams};
use crate::printcheck::bvh::{Bvh, Tri};

/// The material of a triangle that has none.
pub const BARE: u32 = u32::MAX;
/// What the app draws in a material, `refimage::MAX_BYTES`.
const MAX_PICTURE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_MATERIALS: usize = 4096;
const PICTURES_NOTE: &str = "It wears pictures by its own texture coordinates, so it came in as a reference mesh. You \
    can place, measure, color and render it, joins, cuts and fillets leave it as it is";
const MIXED_NOTE: &str = "Some flat faces held more than one material, each took the one that covers most of it";

/// Triangles in millimetres, Z up. A corner's coordinates and normal are looked up by the index of its position when
/// they have no index list of their own.
#[derive(Default)]
pub struct Mesh {
    pub pos: Vec<f64>,
    pub idx: Vec<u32>,
    /// Two per entry, v down from the top of the picture, or empty.
    pub uv: Vec<f32>,
    pub uv_idx: Option<Vec<u32>>,
    /// Three per entry, all zero where the file gave none, or empty.
    pub normals: Vec<f32>,
    pub normal_idx: Option<Vec<u32>>,
    /// The material of every triangle.
    pub worn: Vec<u32>,
}

/// A picture of a material, by its hash in the blob store.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    /// The part of the material it drives: `baseColor`, `metalRough`, `metallic`, `roughness`, `normal`, `bump` or
    /// `emission`.
    pub slot: &'static str,
    pub image: String,
    pub name: String,
    pub offset: [f64; 2],
    pub scale: [f64; 2],
    pub turn: f64,
    pub repeat: &'static str,
    pub strength: f64,
}

impl Picture {
    pub fn new(slot: &'static str, image: String, name: String) -> Picture {
        Picture { slot, image, name, offset: [0.0; 2], scale: [1.0; 2], turn: 0.0, repeat: "tile", strength: 1.0 }
    }

    fn row(&self) -> Value {
        json!({
            "slot": self.slot, "image": self.image, "name": self.name, "offset": self.offset, "scale": self.scale,
            "turn": self.turn, "repeat": self.repeat, "strength": self.strength,
        })
    }
}

/// A material of the file, `fields` under the names the document keeps them, and `glow`, the color of its light.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Material {
    pub name: String,
    pub fields: Map<String, Value>,
    pub pictures: Vec<Picture>,
}

impl Material {
    pub fn set(&mut self, key: &str, v: f64) {
        if v.is_finite() {
            self.fields.insert(key.into(), json!((v * 1e4).round() / 1e4));
        }
    }

    /// Light of a linear color. The document counts its strength from 0 to 1 for up to 4 times the color.
    pub fn glow(&mut self, color: [f64; 3], strength: f64) {
        let top = color.into_iter().fold(0.0, f64::max);
        if top > 0.0 && strength > 0.0 {
            self.set("emissive", (top * strength / 4.0).min(1.0));
            self.fields.insert("glow".into(), json!(super::hex(color.map(|c| srgb(c / top)))));
        }
    }

    pub fn color(&mut self, rgb: [u8; 3]) {
        self.fields.insert("color".into(), json!(super::hex(rgb)));
    }

    fn row(&self) -> Value {
        let mut m = self.fields.clone();
        m.insert("name".into(), json!(self.name));
        if !self.pictures.is_empty() {
            m.insert("pictures".into(), self.pictures.iter().map(Picture::row).collect());
        }
        Value::Object(m)
    }
}

/// A linear 0 to 1 channel as the document stores it.
pub fn srgb(linear: f64) -> u8 {
    let c = linear.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0).round_ties_even().clamp(0.0, 255.0) as u8
}

pub enum Astray {
    Outside,
    Missing(std::io::Error),
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex =
            b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        match (b[i], hex) {
            (b'%', Some(v)) => {
                out.push(v);
                i += 3;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The file an imported file names, only in `dir` or below it.
pub fn beside(dir: &Path, name: &str) -> Result<PathBuf, Astray> {
    let rel = name.replace('\\', "/");
    if rel.contains(':') || rel.starts_with('/') {
        return Err(Astray::Outside);
    }
    let mut clean = PathBuf::new();
    for c in Path::new(&rel).components() {
        match c {
            Component::Normal(p) => clean.push(p),
            Component::CurDir => {}
            Component::ParentDir if clean.pop() => {}
            _ => return Err(Astray::Outside),
        }
    }
    let real = dir.join(&clean).canonicalize().map_err(Astray::Missing)?;
    if !real.starts_with(dir.canonicalize().map_err(Astray::Missing)?) {
        return Err(Astray::Outside);
    }
    Ok(real)
}

/// [`beside`] for a name written as a URI.
pub fn beside_uri(dir: &Path, uri: &str) -> Result<PathBuf, Astray> {
    beside(dir, &percent_decode(uri))
}

/// The pictures of one file on their way to the blob store, each read once.
pub struct Pictures<'a> {
    store: &'a BlobStore,
    dir: PathBuf,
    budget: u64,
    held: HashMap<String, Option<String>>,
    lost: Vec<String>,
}

impl<'a> Pictures<'a> {
    pub fn new(store: &'a BlobStore, file: &Path) -> Self {
        let dir = file.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let budget = super::MAX_IMPORT_FILE_BYTES;
        Self { store, dir: dir.into(), budget, held: HashMap::new(), lost: Vec::new() }
    }

    fn keep(&mut self, name: &str, bytes: &[u8]) -> Option<String> {
        let known = bytes.starts_with(b"\x89PNG\r\n\x1a\n")
            || bytes.starts_with(b"\xff\xd8\xff")
            || (bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"));
        let len = bytes.len() as u64;
        if !known || len > MAX_PICTURE_BYTES || len > self.budget {
            self.lose(name);
            return None;
        }
        self.budget -= len;
        let hash = self.store.put_bytes(bytes).ok();
        if hash.is_none() {
            self.lose(name);
        }
        hash
    }

    pub fn lose(&mut self, name: &str) {
        let name = super::clean(name.rsplit(['/', '\\']).next().unwrap_or(name));
        if !self.lost.contains(&name) {
            self.lost.push(name);
        }
    }

    /// A picture the file carries inside, `key` naming it among them.
    pub fn inside(&mut self, key: &str, name: &str, bytes: impl FnOnce() -> Option<Vec<u8>>) -> Option<String> {
        if let Some(h) = self.held.get(key) {
            return h.clone();
        }
        let hash = match bytes() {
            Some(b) => self.keep(name, &b),
            None => {
                self.lose(name);
                None
            }
        };
        self.held.insert(key.into(), hash.clone());
        hash
    }

    /// A picture next to the file. A path from the machine it was made on is looked for by its bare name.
    pub fn named(&mut self, name: &str) -> Option<String> {
        if let Some(h) = self.held.get(name) {
            return h.clone();
        }
        let bare = name.rsplit(['/', '\\']).next().unwrap_or(name);
        let found = beside(&self.dir, name).or_else(|_| beside(&self.dir, &percent_decode(name)));
        let found = found.or_else(|_| beside(&self.dir, bare)).ok().filter(|p| p.is_file());
        let small = |p: &PathBuf| std::fs::metadata(p).is_ok_and(|m| m.len() <= MAX_PICTURE_BYTES);
        let hash = match found.filter(small).and_then(|p| std::fs::read(p).ok()) {
            Some(b) => self.keep(name, &b),
            None => {
                self.lose(name);
                None
            }
        };
        self.held.insert(name.into(), hash.clone());
        hash
    }

    pub fn note(&self) -> Option<String> {
        (!self.lost.is_empty()).then(|| {
            format!(
                "These pictures did not come along, only PNG, JPEG and WebP files up to 32 MB inside the file or in \
                 its own folder do: {}",
                few(&self.lost)
            )
        })
    }
}

/// The first of a list of names and how many follow.
pub fn few(names: &[String]) -> String {
    let shown = names.iter().take(5).map(|n| super::clean(n)).collect::<Vec<_>>().join(", ");
    if names.len() > 5 {
        format!("{shown} and {} more", names.len() - 5)
    } else {
        shown
    }
}

#[derive(Default)]
pub struct Scene {
    pub mesh: Mesh,
    pub materials: Vec<Material>,
    pub notes: Vec<String>,
}

fn corner(table: &Option<Vec<u32>>, idx: &[u32], c: usize) -> usize {
    table.as_ref().map_or(idx[c], |t| t[c]) as usize
}

impl Mesh {
    /// Every index names an entry of its table and every triangle has a material entry.
    fn whole(&self) -> bool {
        let fits = |t: &[u32], n: usize| t.iter().all(|&i| (i as usize) < n);
        let own = |t: &Option<Vec<u32>>, table: usize, width: usize| match t {
            _ if table == 0 => true,
            Some(t) => t.len() == self.idx.len() && fits(t, table / width),
            None => table / width == self.pos.len() / 3,
        };
        self.idx.len() % 3 == 0
            && fits(&self.idx, self.pos.len() / 3)
            && own(&self.uv_idx, self.uv.len(), 2)
            && own(&self.normal_idx, self.normals.len(), 3)
            && self.worn.len() == self.idx.len() / 3
    }

    /// Whether any triangle is left once equal corners fall together.
    fn stands(&self) -> bool {
        let at =
            |i: u32| self.pos.get(i as usize * 3..i as usize * 3 + 3).map(|p| [bits(p[0]), bits(p[1]), bits(p[2])]);
        self.idx.chunks_exact(3).any(|t| {
            let [a, b, c] = [at(t[0]), at(t[1]), at(t[2])];
            a != b && b != c && a != c
        })
    }

    fn point(&self, i: u32) -> [f64; 3] {
        let i = i as usize * 3;
        [self.pos[i], self.pos[i + 1], self.pos[i + 2]]
    }

    fn facet(&self, t: usize) -> [f64; 3] {
        let [a, b, c] = [0, 1, 2].map(|k| self.point(self.idx[3 * t + k]));
        let (u, v) = ([0, 1, 2].map(|k| b[k] - a[k]), [0, 1, 2].map(|k| c[k] - a[k]));
        [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]
    }

    fn uv_at(&self, c: usize) -> [f32; 2] {
        if self.uv.is_empty() {
            return [NO_UV; 2];
        }
        let i = corner(&self.uv_idx, &self.idx, c) * 2;
        let uv = [self.uv[i], self.uv[i + 1]];
        // Far past any picture a coordinate has no digits left for its place inside one.
        if uv.iter().all(|v| v.abs() < 1e6) {
            uv
        } else {
            [NO_UV; 2]
        }
    }

    fn normal_at(&self, c: usize) -> Option<[f32; 3]> {
        if self.normals.is_empty() {
            return None;
        }
        let i = corner(&self.normal_idx, &self.idx, c) * 3;
        let n = [self.normals[i], self.normals[i + 1], self.normals[i + 2]];
        let len = n.iter().map(|v| v * v).sum::<f32>().sqrt();
        (len.is_finite() && len > 1e-6).then(|| n.map(|v| v / len))
    }

    /// Corner normals for a file without its own: the faces around a point smoothed together where they meet at less
    /// than about 40 degrees.
    fn creased(&self) -> Vec<[f32; 3]> {
        const CREASE: f64 = 0.766;
        let facets: Vec<[f64; 3]> = (0..self.idx.len() / 3).map(|t| self.facet(t)).collect();
        let mut keys: HashMap<[u32; 3], u32> = HashMap::with_capacity(self.pos.len() / 6);
        let at: Vec<u32> = self
            .idx
            .iter()
            .map(|&i| {
                let next = keys.len() as u32;
                *keys.entry(self.point(i).map(bits)).or_insert(next)
            })
            .collect();
        let mut start = vec![0u32; keys.len() + 1];
        at.iter().for_each(|&k| start[k as usize + 1] += 1);
        (1..start.len()).for_each(|k| start[k] += start[k - 1]);
        let mut fill = start.clone();
        let mut around = vec![0u32; at.len()];
        for (c, &k) in at.iter().enumerate() {
            around[fill[k as usize] as usize] = (c / 3) as u32;
            fill[k as usize] += 1;
        }
        let len = |v: [f64; 3]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
        at.iter()
            .enumerate()
            .map(|(c, &k)| {
                let own = facets[c / 3];
                let near = &around[start[k as usize] as usize..start[k as usize + 1] as usize];
                let mut n = own;
                // A fan of thousands around one point would take the square of its size.
                if near.len() <= 256 {
                    n = [0.0; 3];
                    for &t in near {
                        let f = facets[t as usize];
                        let dot: f64 = (0..3).map(|i| f[i] * own[i]).sum();
                        if dot >= CREASE * len(f) * len(own) {
                            (0..3).for_each(|i| n[i] += f[i]);
                        }
                    }
                }
                let l = len(n);
                if l > 1e-300 {
                    n.map(|v| (v / l) as f32)
                } else {
                    [0.0, 0.0, 1.0]
                }
            })
            .collect()
    }

    /// One face per material in the order they appear, with the material of each.
    fn grouped(&self) -> Result<(Shape, Vec<u32>), String> {
        let mut order: IndexMap<u32, Vec<u32>> = IndexMap::new();
        for (t, &m) in self.worn.iter().enumerate() {
            order.entry(m).or_default().push(t as u32);
        }
        if order.len() == 1 && self.uv.is_empty() && self.normals.is_empty() {
            return Ok((super::scan::scan_shape(&self.pos, &self.idx)?, order.into_keys().collect()));
        }
        let missing = (0..self.idx.len()).any(|c| self.normal_at(c).is_none());
        let creased = if missing { self.creased() } else { Vec::new() };
        let (mut faces, mut worn) = (Vec::new(), Vec::new());
        for (m, tris) in order {
            let mut seen: HashMap<([u32; 3], [u32; 2], [i16; 3]), u32> = HashMap::with_capacity(tris.len());
            let (mut pos, mut uv, mut normals, mut idx) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
            for t in tris {
                let corners = [0, 1, 2].map(|k| 3 * t as usize + k);
                let keys = corners.map(|c| self.point(self.idx[c]).map(bits));
                if keys[0] == keys[1] || keys[1] == keys[2] || keys[0] == keys[2] {
                    continue;
                }
                for (c, key) in corners.into_iter().zip(keys) {
                    let st = self.uv_at(c);
                    let n = self.normal_at(c).unwrap_or_else(|| creased[c]);
                    let rough = n.map(|v| (v * 8191.0).round() as i16);
                    let next = seen.len() as u32;
                    idx.push(*seen.entry((key, st.map(f32::to_bits), rough)).or_insert_with(|| {
                        pos.extend(self.point(self.idx[c]));
                        uv.extend(st);
                        normals.extend(n);
                        next
                    }));
                }
            }
            if idx.is_empty() {
                continue;
            }
            if uv.iter().all(|&v| v == NO_UV) {
                uv.clear();
            }
            faces.push(
                occ::triangulation_face_with(&pos, &idx, &uv, &normals)
                    .map_err(|e| format!("could not keep the mesh as a scan ({e:?})"))?,
            );
            worn.push(m);
        }
        match faces.len() {
            0 => Err("no geometry found in the mesh file".into()),
            1 => Ok((faces.pop().unwrap_or_else(Shape::empty), worn)),
            _ => Ok((kernel::compound(faces.iter()), worn)),
        }
    }

    /// The material most of each face of `bodies` wore in the file, and whether a face merged several.
    fn vote(&self, bodies: &[Shape]) -> (Vec<Vec<u32>>, bool) {
        let (mut tris, mut counts) = (Vec::new(), Vec::new());
        for b in bodies {
            let access = MeshAccess::new(b);
            let params = MeshParams {
                linear: 0.5,
                angular: 0.5,
                interior: 1.0,
                relative: false,
                display: false,
                force_remesh: false,
            };
            let t = mesh::tessellate(b, &access, params);
            let from: usize = counts.iter().sum();
            counts.push(access.face_count());
            let p = |i: u32| [0, 1, 2].map(|k| t.positions[i as usize * 3 + k]);
            tris.extend(t.indices.chunks_exact(3).zip(&t.face_ids).enumerate().map(|(i, (c, &f))| Tri {
                p: [p(c[0]), p(c[1]), p(c[2])],
                body: from + f as usize,
                tri: i,
            }));
        }
        let mut votes: Vec<IndexMap<u32, f64>> = vec![IndexMap::new(); counts.iter().sum()];
        let tree = Bvh::new(tris);
        let reach = (super::gltf::max_extent(&self.pos) * 2e-3).clamp(1e-6, 0.2);
        for (t, &m) in self.worn.iter().enumerate() {
            let n = self.facet(t);
            let twice = n.iter().map(|v| v * v).sum::<f64>().sqrt();
            if twice <= 0.0 {
                continue;
            }
            let n = n.map(|v| v / twice);
            let [a, b, c] = [0, 1, 2].map(|k| self.point(self.idx[3 * t + k]));
            let from = [0, 1, 2].map(|k| (a[k] + b[k] + c[k]) / 3.0 + n[k] * reach);
            if let Some((hit, _)) = tree.first_hit(from, n.map(|v| -v), 0.0, 2.0 * reach, usize::MAX, |_| true) {
                *votes[hit.body].entry(m).or_default() += twice;
            }
        }
        let mixed = votes.iter().any(|v| {
            let all: f64 = v.values().sum();
            v.values().filter(|&&a| a > 0.02 * all).count() > 1
        });
        let best = |v: &IndexMap<u32, f64>| v.iter().max_by(|a, b| a.1.total_cmp(b.1)).map_or(BARE, |(m, _)| *m);
        let mut won = votes.iter().map(best);
        (counts.iter().map(|&n| won.by_ref().take(n).collect()).collect(), mixed)
    }
}

fn bits(v: f64) -> u32 {
    let v = v as f32;
    if v == 0.0 {
        0
    } else {
        v.to_bits()
    }
}

/// Whether a material that the triangles wear has a picture that lies by their coordinates.
fn pictured<'a>(meshes: impl IntoIterator<Item = &'a Mesh>, materials: &[Material]) -> bool {
    meshes.into_iter().filter(|m| !m.uv.is_empty()).any(|mesh| {
        let used: HashSet<u32> = mesh.worn.iter().copied().collect();
        used.iter().any(|&i| materials.get(i as usize).is_some_and(|m| !m.pictures.is_empty()))
    })
}

fn settle(mesh: &mut Mesh, materials: &[Material]) -> Result<(), String> {
    if !mesh.whole() {
        return Err("a triangle references a vertex that does not exist".into());
    }
    for m in &mut mesh.worn {
        if *m as usize >= materials.len() {
            *m = BARE;
        }
    }
    Ok(())
}

/// The named objects of a scene, each a body of its own.
pub fn imported_objects(
    mut objects: Vec<(String, Mesh)>,
    mut materials: Vec<Material>,
    mut notes: Vec<String>,
) -> Result<Imported, String> {
    let (kept, flat): (Vec<_>, Vec<_>) = objects.into_iter().partition(|(_, m)| m.stands());
    objects = kept;
    if !flat.is_empty() {
        let names: Vec<String> = flat.into_iter().map(|(n, _)| n).collect();
        notes.push(format!("These objects have no size and were left out: {}", few(&names)));
    }
    if objects.len() < 2 {
        let mesh = objects.pop().map(|o| o.1).unwrap_or_default();
        return imported(Scene { mesh, materials, notes }, super::mesh::editable);
    }
    materials.truncate(MAX_MATERIALS);
    for (_, m) in &mut objects {
        settle(m, &materials)?;
    }
    let ntri: usize = objects.iter().map(|(_, m)| m.idx.len() / 3).sum();
    super::scan::admit(ntri as u64)?;
    super::stage::report(super::stage::BUILD, -1, -1);
    let pictured = pictured(objects.iter().map(|o| &o.1), &materials);
    let mut solids = None;
    if !pictured && super::scan::route(ntri as u64) == super::scan::Route::Editable {
        let soups: Vec<super::mesh::MeshObject> = objects
            .iter()
            .map(|(_, m)| super::mesh::MeshObject { pos: m.pos.clone(), idx: m.idx.clone(), ..Default::default() })
            .collect();
        solids = match super::mesh::object_shapes(&soups) {
            Err(super::mesh::Unfit::Dense(_)) => None,
            shapes => Some(shapes?),
        };
    }
    let (mut out, worn) = match solids {
        Some(shapes) => {
            let whole = Imported { shape: kernel::compound(shapes.iter()), fields: Map::new() };
            let mut out = super::outward(whole);
            let bodies = kernel::children(&out.shape);
            let (mut worn, mut any_mixed) = (Vec::new(), false);
            for ((_, m), body) in objects.iter().zip(&bodies) {
                let first = m.worn[0];
                if m.worn.iter().all(|&w| w == first) {
                    worn.push(vec![first; kernel::count(body, kernel::Kind::Face)]);
                    continue;
                }
                let (mut faces, mixed) = m.vote(std::slice::from_ref(body));
                worn.push(faces.pop().unwrap_or_default());
                any_mixed |= mixed;
            }
            if any_mixed {
                super::push_note(&mut out.fields, MIXED_NOTE.into());
            }
            (out, worn)
        }
        None => {
            let made: Vec<(Shape, Vec<u32>)> = objects.iter().map(|(_, m)| m.grouped()).collect::<Result<_, _>>()?;
            let (shapes, worn): (Vec<Shape>, Vec<Vec<u32>>) = made.into_iter().unzip();
            let note = if pictured { PICTURES_NOTE } else { super::scan::REFERENCE_NOTE };
            (super::scan::reference(kernel::compound(shapes.iter()), ntri, note), worn)
        }
    };
    let rows: Vec<(Option<&str>, Option<[u8; 3]>)> = objects.iter().map(|(n, _)| (Some(n.as_str()), None)).collect();
    let bodies = kernel::children(&out.shape);
    super::mesh::list_parts(&mut out.fields, &rows, &bodies);
    dressed(&mut out.fields, &materials, worn, notes);
    Ok(out)
}

fn dressed(fields: &mut Map<String, Value>, materials: &[Material], worn: Vec<Vec<u32>>, notes: Vec<String>) {
    if worn.iter().flatten().any(|&m| m != BARE) {
        dress(fields, materials, worn);
    }
    for n in notes {
        super::push_note(fields, n);
    }
}

/// The scene as one import, `editable` making a solid of its triangles where they allow one.
pub fn imported(
    scene: Scene,
    editable: impl FnOnce(&[f64], &[u32]) -> Result<Option<Imported>, String>,
) -> Result<Imported, String> {
    let Scene { mut mesh, mut materials, notes } = scene;
    if mesh.idx.is_empty() {
        return Err("no geometry found in the mesh file".into());
    }
    materials.truncate(MAX_MATERIALS);
    settle(&mut mesh, &materials)?;
    let used: HashSet<u32> = mesh.worn.iter().copied().collect();
    let pictured = pictured([&mesh], &materials);
    let solid = if pictured { None } else { editable(&mesh.pos, &mesh.idx)?.map(super::outward) };
    let (mut out, worn) = match solid {
        Some(solid) => {
            let own = occ::explode_solids(&solid.shape).map_err(|e| format!("{e:?}"))?;
            let bodies = if own.is_empty() { vec![solid.shape.clone()] } else { own };
            let (worn, mixed) = if used.len() > 1 {
                mesh.vote(&bodies)
            } else {
                let m = mesh.worn[0];
                (bodies.iter().map(|b| vec![m; kernel::count(b, kernel::Kind::Face)]).collect(), false)
            };
            let mut solid = solid;
            if mixed {
                super::push_note(&mut solid.fields, MIXED_NOTE.into());
            }
            (solid, worn)
        }
        None => {
            let ntri = mesh.idx.len() / 3;
            super::scan::admit(ntri as u64)?;
            let (shape, worn) = mesh.grouped()?;
            let note = if pictured { PICTURES_NOTE } else { super::scan::REFERENCE_NOTE };
            (super::scan::reference(shape, ntri, note), vec![worn])
        }
    };
    dressed(&mut out.fields, &materials, worn, notes);
    Ok(out)
}

/// The materials the faces ended up in, renumbered.
fn dress(fields: &mut Map<String, Value>, materials: &[Material], worn: Vec<Vec<u32>>) {
    let mut kept: IndexMap<u32, ()> = IndexMap::new();
    let worn: Vec<Vec<Option<usize>>> = worn
        .into_iter()
        .map(|b| b.into_iter().map(|m| (m != BARE).then(|| kept.insert_full(m, ()).0)).collect())
        .collect();
    fields.insert("materials".into(), kept.keys().map(|&m| materials[m as usize].row()).collect());
    fields.insert("worn".into(), json!(worn));
}
