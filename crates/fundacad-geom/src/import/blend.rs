//! .blend files, every version since 2.8, packed or not: the mesh objects of the open scene where their transforms
//! put them, in millimetres, each with its material slots and texture coordinates.

mod material;
mod table;
#[cfg(test)]
#[path = "blend_tests.rs"]
mod tests;

use std::collections::{HashMap, HashSet};
use std::path::Path;

use fundacad_protocol::body::NO_UV;
use glam::{DMat4, DQuat, DVec3};

use super::blobstore::BlobStore;
use super::scene::{self, Mesh, Pictures, BARE};
use super::Imported;
use table::{File, Rec};

/// Parents nested deeper than this, or in a circle, place nothing.
const MAX_DEPTH: usize = 256;
const HIDDEN_OBJECT: i64 = 1 | 4;
const HIDDEN_COLLECTION: i64 = 1 | 8;
/// Sets of texture coordinates one mesh wears at a time.
const MAX_MAPS: usize = 8;
/// Corners looked at in the search for ears, over the whole file.
const MAX_EAR_STEPS: usize = 400_000_000;
/// `CustomDataLayer.type` of texture coordinates, as pairs of floats and as the older struct.
const UV_LAYERS: [i64; 2] = [49, 16];

pub fn read_blend(path: &Path, store: &BlobStore) -> Result<Imported, String> {
    let file = File::read(std::fs::read(path).map_err(|e| e.to_string())?)?;
    let mut pictures = Pictures::new(store, path);
    let mut read = Reader { file: &file, left: Left::default(), slots: HashMap::new(), looks: Vec::new() };
    let objects = read.objects();
    let mut meshes = read.meshes(&objects, &mut pictures)?;
    if meshes.is_empty() {
        return Err("this .blend file has no mesh objects to import".into());
    }
    let mm = read.unit(&meshes);
    for (_, m) in &mut meshes {
        m.pos.iter_mut().for_each(|v| *v *= mm);
    }
    if meshes.iter().any(|(_, m)| m.pos.iter().any(|v| !v.is_finite() || v.abs() > 1e12)) {
        return Err("this .blend file places a mesh too far away to import".into());
    }
    let mut notes = read.left.notes();
    notes.extend(pictures.note());
    scene::imported_objects(meshes, read.looks, notes)
}

/// What the file holds that does not come along.
#[derive(Default)]
struct Left {
    hidden: Vec<String>,
    shapes: Vec<String>,
    linked: Vec<String>,
    copies: Vec<String>,
    modified: Vec<String>,
    held: Vec<String>,
    nodes: Vec<String>,
    cut_out: bool,
}

fn once(list: &mut Vec<String>, name: String) {
    if !list.contains(&name) {
        list.push(name);
    }
}

impl Left {
    fn notes(&self) -> Vec<String> {
        let rows = [
            (&self.modified, "These objects have modifiers, which are not applied, only the mesh under them came in: "),
            (&self.held, "These objects follow a bone, a vertex or a constraint, check where they landed: "),
            (&self.shapes, "Only meshes are read, these curves, texts and other shapes stayed behind: "),
            (&self.copies, "These objects show the content of a collection again, which stayed behind: "),
            (&self.linked, "These objects come from another file and stayed behind: "),
            (&self.hidden, "These hidden objects were left out: "),
            (&self.nodes, "These material nodes are not supported, what they fed uses its own value instead: "),
        ];
        let mut out: Vec<String> =
            rows.iter().filter(|(l, _)| !l.is_empty()).map(|(l, text)| format!("{text}{}", scene::few(l))).collect();
        if self.cut_out {
            out.push("A picture that cuts holes into a surface is drawn without the holes".into());
        }
        out
    }
}

struct Reader<'a> {
    file: &'a File,
    left: Left,
    /// The materials read so far by where they stand in the file.
    slots: HashMap<usize, (u32, Option<String>)>,
    looks: Vec<scene::Material>,
}

/// One value per vertex, corner or face, or a single one for all.
struct Column<'a> {
    bytes: &'a [u8],
    width: usize,
    same: bool,
}

impl<'a> Column<'a> {
    fn new(bytes: &'a [u8], width: usize, n: usize) -> Option<Column<'a>> {
        (bytes.len() / width >= n).then_some(Column { bytes, width, same: false })
    }

    fn word(&self, i: usize, at: usize) -> [u8; 4] {
        let from = if self.same { at } else { i * self.width + at };
        self.bytes.get(from..from + 4).and_then(|b| b.try_into().ok()).unwrap_or_default()
    }

    fn int(&self, i: usize, at: usize) -> i32 {
        i32::from_le_bytes(self.word(i, at))
    }

    fn float(&self, i: usize, at: usize) -> f32 {
        f32::from_le_bytes(self.word(i, at))
    }
}

impl<'a> Reader<'a> {
    fn scene(&self) -> Option<Rec<'a>> {
        let open = self.file.all(b"GLOB").next().and_then(|g| g.to("curscene", "Scene"));
        open.or_else(|| self.file.all(b"SC\0\0").next())
    }

    /// The objects of the open scene that are not hidden, or all of a file that keeps no scene.
    fn objects(&mut self) -> Vec<Rec<'a>> {
        let Some(root) = self.scene().and_then(|s| s.to("master_collection", "Collection")) else {
            return self.file.all(b"OB\0\0").collect();
        };
        let (mut out, mut seen, mut queue) = (Vec::new(), HashSet::new(), vec![(root, false)]);
        let mut held = HashSet::new();
        while let Some((c, hidden)) = queue.pop() {
            if !seen.insert((c.id(), hidden)) {
                continue;
            }
            for o in c.list("gobject", "CollectionObject") {
                let Some(o) = o.to("ob", "Object") else {
                    self.linked(o.at(o.pointer("ob"), "ID"));
                    continue;
                };
                if hidden || o.int("restrictflag") & HIDDEN_OBJECT != 0 {
                    if o.to("data", "Mesh").is_some() {
                        once(&mut self.left.hidden, o.title());
                    }
                } else if held.insert(o.id()) {
                    out.push(o);
                }
            }
            for child in c.list("children", "CollectionChild").iter().rev() {
                if let Some(child) = child.to("collection", "Collection") {
                    queue.push((child, hidden || child.int("flag") & HIDDEN_COLLECTION != 0));
                }
            }
        }
        // An object in a hidden collection and a shown one is shown.
        let shown: HashSet<String> = out.iter().map(|o| o.title()).collect();
        self.left.hidden.retain(|n| !shown.contains(n));
        out
    }

    fn linked(&mut self, id: Option<Rec<'a>>) {
        if let Some(id) = id {
            once(&mut self.left.linked, id.text("name").chars().skip(2).collect());
        }
    }

    fn meshes(&mut self, objects: &[Rec<'a>], pictures: &mut Pictures<'_>) -> Result<Vec<(String, Mesh)>, String> {
        let mut placed = HashMap::new();
        let mut left = super::scan::MAX_SCAN_TRIANGLES as usize;
        let mut points = left * 3;
        let mut steps = MAX_EAR_STEPS;
        let mut out = Vec::new();
        for &o in objects {
            let name = o.title();
            if o.pointer("dup_group") != 0 || o.pointer("instance_collection") != 0 {
                once(&mut self.left.copies, name.clone());
            }
            let Some(mesh) = o.to("data", "Mesh") else {
                let data = o.pointer("data");
                if o.at(data, "ID").is_some() {
                    once(&mut self.left.linked, name);
                } else if ["Curve", "MetaBall", "Curves", "PointCloud", "Volume", "GreasePencil"]
                    .iter()
                    .any(|k| o.at(data, k).is_some())
                {
                    once(&mut self.left.shapes, name);
                }
                continue;
            };
            let at = self.world(o, &mut placed, 0);
            let count = |key: &str| usize::try_from(mesh.int(key)).unwrap_or(0);
            let (nvert, npoly, ncorner) = (count("totvert"), count("totpoly"), count("totloop"));
            // A third of the corners at least, so that a false count of faces lets in no more of them.
            let ntri = ncorner.saturating_sub(npoly.saturating_mul(2)).max(ncorner.div_ceil(3));
            if npoly == 0 || ncorner == 0 {
                continue;
            }
            left = left.checked_sub(ntri).ok_or_else(|| super::scan::too_dense_for_a_scan(ntri as u64))?;
            points = points.checked_sub(nvert).ok_or_else(|| super::scan::too_dense_for_a_scan(ntri as u64))?;
            if o.inner("modifiers").is_some_and(|l| l.pointer("first") != 0) {
                once(&mut self.left.modified, name.clone());
            }
            let slots = self.wear(o, mesh, pictures);
            let read = triangles(mesh, [nvert, npoly, ncorner], at, &slots, &mut steps)
                .ok_or_else(|| format!("the mesh of '{}' in this .blend file is damaged", super::clean(&name)))?;
            if !read.idx.is_empty() {
                out.push((name, read));
            }
        }
        Ok(out)
    }

    /// The materials of an object's slots with the coordinates their pictures ask for.
    fn wear(&mut self, o: Rec<'a>, mesh: Rec<'a>, pictures: &mut Pictures<'_>) -> Vec<(u32, Option<String>)> {
        let (own, shared) = (o.pointers(o.pointer("mat")), mesh.pointers(mesh.pointer("mat")));
        let by_object = o.bytes(o.pointer("matbits")).unwrap_or(&[]);
        let n = own.len().max(shared.len()).min(1 << 15);
        (0..n)
            .map(|i| {
                let from = if by_object.get(i).is_some_and(|&b| b != 0) { &own } else { &shared };
                let m = from.get(i).and_then(|&p| o.at(p, "Material"));
                m.map_or((BARE, None), |m| self.look(m, pictures))
            })
            .collect()
    }

    fn look(&mut self, m: Rec<'a>, pictures: &mut Pictures<'_>) -> (u32, Option<String>) {
        if let Some(known) = self.slots.get(&m.id()) {
            return known.clone();
        }
        let (row, coordinates) = material::read(self.file, m, pictures, &mut self.left);
        let made = (self.looks.len() as u32, coordinates);
        self.looks.push(row);
        self.slots.insert(m.id(), made.clone());
        made
    }

    /// Only a unitless scene can leave the choice between metres and millimetres to the size of the mesh.
    fn unit(&self, meshes: &[(String, Mesh)]) -> f64 {
        let unit = self.scene().and_then(|s| s.inner("unit"));
        let scale = unit.and_then(|u| u.num("scale_length"));
        let scale = scale.filter(|s| s.is_finite() && *s > 0.0).unwrap_or(1.0);
        let extent = meshes.iter().map(|(_, m)| super::gltf::max_extent(&m.pos)).fold(0.0, f64::max);
        if unit.is_none_or(|u| u.int("system") == 0)
            && scale == 1.0
            && extent * 1000.0 > super::mesh::GLB_MM_AS_UNITS_ABOVE
        {
            1.0
        } else {
            scale * 1000.0
        }
    }

    fn world(&mut self, o: Rec<'a>, placed: &mut HashMap<usize, DMat4>, depth: usize) -> DMat4 {
        if let Some(m) = placed.get(&o.id()) {
            return *m;
        }
        let mut at = local(o);
        if let Some(parent) = o.to("parent", "Object").filter(|_| depth < MAX_DEPTH) {
            // 0 follows the object, 4 an armature as a whole, the rest its bones and vertices.
            if !matches!(o.int("partype") & 15, 0 | 4) {
                once(&mut self.left.held, o.title());
            }
            let inverse = o.nums::<16>("parentinv").map_or(DMat4::IDENTITY, |m| DMat4::from_cols_array(&m));
            at = self.world(parent, placed, depth + 1) * inverse * at;
        }
        if o.inner("constraints").is_some_and(|l| l.pointer("first") != 0) {
            once(&mut self.left.held, o.title());
        }
        placed.insert(o.id(), at);
        at
    }
}

fn three(o: Rec<'_>, name: &str, plain: f64) -> DVec3 {
    DVec3::from(o.nums::<3>(name).unwrap_or([plain; 3]))
}

fn local(o: Rec<'_>) -> DMat4 {
    let quat = |name: &str| {
        let q = o.nums::<4>(name).map(|[w, x, y, z]| DQuat::from_xyzw(x, y, z, w));
        q.filter(|q| q.length_squared() > 1e-12).map_or(DQuat::IDENTITY, DQuat::normalize)
    };
    let about = |axis: &str, angle: &str| {
        let axis = three(o, axis, 0.0).try_normalize();
        axis.map_or(DQuat::IDENTITY, |a| DQuat::from_axis_angle(a, o.nums::<1>(angle).map_or(0.0, |[v]| v)))
    };
    let euler = |name: &str| {
        let v = three(o, name, 0.0);
        let turns = [DQuat::from_rotation_x(v.x), DQuat::from_rotation_y(v.y), DQuat::from_rotation_z(v.z)];
        let order = match o.int("rotmode") {
            2 => [0, 2, 1],
            3 => [1, 0, 2],
            4 => [1, 2, 0],
            5 => [2, 0, 1],
            6 => [2, 1, 0],
            _ => [0, 1, 2],
        };
        turns[order[2]] * turns[order[1]] * turns[order[0]]
    };
    let turn = match o.int("rotmode") {
        0 => quat("dquat") * quat("quat"),
        -1 => about("drotAxis", "drotAngle") * about("rotAxis", "rotAngle"),
        _ => euler("drot") * euler("rot"),
    };
    let size = three(o, "size", 1.0) * three(o, "dscale", 1.0);
    DMat4::from_scale_rotation_translation(size, turn, three(o, "loc", 0.0) + three(o, "dloc", 0.0))
}

/// The attribute or layer `name` of a mesh, whichever way this version keeps it.
fn column<'a>(mesh: Rec<'a>, layers: &str, name: &str, width: usize, n: usize) -> Option<Column<'a>> {
    let store = mesh.inner("attribute_storage").into_iter().flat_map(|s| {
        let n = usize::try_from(s.int("dna_attributes_num")).unwrap_or(0);
        mesh.run(s.pointer("dna_attributes"), "Attribute", n)
    });
    for a in store {
        if mesh.name_at(a.pointer("name")) != name {
            continue;
        }
        if let Some(one) = a.to("data", "AttributeSingle") {
            let bytes = mesh.bytes(one.pointer("data"))?;
            return (bytes.len() >= width).then_some(Column { bytes, width, same: true });
        }
        let array = a.to("data", "AttributeArray")?;
        let bytes = mesh.bytes(array.pointer("data"))?;
        if array.int("is_single") != 0 {
            return (bytes.len() >= width).then_some(Column { bytes, width, same: true });
        }
        return Column::new(bytes, width, n).filter(|_| bytes.len() == n * width);
    }
    let layer = self::layers(mesh, layers).into_iter().find(|l| l.text("name") == name)?;
    Column::new(mesh.bytes(layer.pointer("data"))?, width, n)
}

fn layers<'a>(mesh: Rec<'a>, key: &str) -> Vec<Rec<'a>> {
    let held = mesh.inner(key).map(|d| (d.pointer("layers"), usize::try_from(d.int("totlayer")).unwrap_or(0)));
    held.map_or_else(Vec::new, |(at, n)| mesh.run(at, "CustomDataLayer", n))
}

/// The structs that versions before the named attributes kept, on the mesh or in a layer.
fn kept<'a>(mesh: Rec<'a>, layers: &str, on_mesh: &str, kind: &str, n: usize) -> Vec<Rec<'a>> {
    let all = |at: u64| Some(mesh.run(at, kind, n)).filter(|r| r.len() == n);
    let in_layers = || self::layers(mesh, layers).into_iter().find_map(|l| all(l.pointer("data")));
    all(mesh.pointer(on_mesh)).or_else(in_layers).unwrap_or_default()
}

/// The texture coordinates called `name`, or the ones the file renders with.
fn coordinates(mesh: Rec<'_>, name: Option<&str>, n: usize) -> Option<Vec<[f32; 2]>> {
    let held: Vec<Rec> = layers(mesh, "ldata").into_iter().filter(|l| UV_LAYERS.contains(&l.int("type"))).collect();
    let marked = mesh.name_at(mesh.pointer("default_uv_map_attribute"));
    let first = held.first().map(|l| usize::try_from(l.int("active_rnd")).unwrap_or(0));
    let shown = first.and_then(|i| held.get(i).or(held.first())).map(|l| l.text("name"));
    let name =
        name.map(str::to_string).filter(|n| !n.is_empty()).or(Some(marked).filter(|m| !m.is_empty())).or(shown)?;
    if let Some(l) = held.iter().find(|l| l.text("name") == name) {
        let old = mesh.run(l.pointer("data"), "MLoopUV", n);
        if old.len() == n {
            return old.iter().map(|r| Some(r.nums::<2>("uv")?.map(|v| v as f32))).collect();
        }
    }
    let c = column(mesh, "ldata", &name, 8, n)?;
    Some((0..n).map(|i| [c.float(i, 0), c.float(i, 4)]).collect())
}

/// The faces of a mesh as triangles where `at` puts them, None when its parts do not fit together.
fn triangles(
    mesh: Rec<'_>,
    [nvert, npoly, ncorner]: [usize; 3],
    at: DMat4,
    slots: &[(u32, Option<String>)],
    steps: &mut usize,
) -> Option<Mesh> {
    if npoly > ncorner {
        return None;
    }
    let mut out = Mesh::default();
    let points: Vec<DVec3> = match column(mesh, "vdata", "position", 12, nvert) {
        Some(c) => (0..nvert).map(|i| DVec3::from([0, 4, 8].map(|k| f64::from(c.float(i, k))))).collect(),
        None => {
            let old = kept(mesh, "vdata", "mvert", "MVert", nvert);
            old.iter().map(|v| v.nums::<3>("co").map(DVec3::from)).collect::<Option<_>>()?
        }
    };
    let corners: Vec<u32> = match column(mesh, "ldata", ".corner_vert", 4, ncorner) {
        Some(c) => (0..ncorner).map(|i| c.int(i, 0) as u32).collect(),
        None => {
            let old = kept(mesh, "ldata", "mloop", "MLoop", ncorner);
            old.iter().map(|l| u32::try_from(l.int("v")).ok()).collect::<Option<_>>()?
        }
    };
    if points.len() != nvert || corners.len() != ncorner || corners.iter().any(|&c| c as usize >= nvert) {
        return None;
    }
    let offsets = mesh.bytes(mesh.pointer("poly_offset_indices")).and_then(|b| Column::new(b, 4, npoly + 1));
    let old = if offsets.is_none() { kept(mesh, "pdata", "mpoly", "MPoly", npoly) } else { Vec::new() };
    let named = column(mesh, "pdata", "material_index", 4, npoly);
    let polygon = |p: usize| {
        let whole = |v: i64| usize::try_from(v).ok();
        let (from, to) = match &offsets {
            Some(o) => (whole(o.int(p, 0).into())?, whole(o.int(p + 1, 0).into())?),
            None => {
                let from = whole(old.get(p)?.int("loopstart"))?;
                (from, from.checked_add(whole(old[p].int("totloop"))?)?)
            }
        };
        let slot = match &named {
            Some(c) => i64::from(c.int(p, 0)),
            None => old.get(p).map_or(0, |o| o.int("mat_nr")),
        };
        // Slots past the last one wear the last.
        let slot = usize::try_from(slot).unwrap_or(0).min(slots.len().saturating_sub(1));
        (from <= to && to <= ncorner).then_some((from..to, slot))
    };
    let flipped = at.determinant() < 0.0;
    let mut laid: Vec<(Option<&str>, u32)> = Vec::new();
    let mut uv_idx = Vec::new();
    let mut budget = ncorner;
    for p in 0..npoly {
        let (range, slot) = polygon(p)?;
        // Faces that share corners would make more triangles than the mesh was let in with.
        budget = budget.checked_sub(range.len())?;
        if (out.worn.len() + range.len()) as u64 > super::scan::MAX_SCAN_TRIANGLES + 2 {
            return None;
        }
        let (look, map) = slots.get(slot).map_or((BARE, None), |(m, uv)| (*m, uv.as_deref()));
        let from = match laid.iter().find(|(name, _)| *name == map).or(laid.get(MAX_MAPS - 1)) {
            Some((_, from)) => *from,
            None => {
                let from = (out.uv.len() / 2) as u32;
                let blank = || vec![[NO_UV; 2]; ncorner];
                let uv = coordinates(mesh, map, ncorner).unwrap_or_else(blank);
                out.uv.extend(uv.into_iter().flat_map(|[u, v]| if u == NO_UV { [u, v] } else { [u, 1.0 - v] }));
                laid.push((map, from));
                from
            }
        };
        let ring: Vec<DVec3> = range.clone().map(|c| points[corners[c] as usize]).collect();
        for t in ears(&ring, steps) {
            let t = if flipped { [t[0], t[2], t[1]] } else { t };
            out.idx.extend(t.map(|k| corners[range.start + k]));
            uv_idx.extend(t.map(|k| from + (range.start + k) as u32));
            out.worn.push(look);
        }
    }
    out.pos = points.iter().flat_map(|p| at.transform_point3(*p).to_array()).collect();
    if out.uv.iter().all(|&v| v == NO_UV) {
        out.uv.clear();
    } else {
        out.uv_idx = Some(uv_idx);
    }
    Some(out)
}

/// A flat or nearly flat polygon cut into triangles, ears first so that a hollow outline stays hollow.
fn ears(ring: &[DVec3], steps: &mut usize) -> Vec<[usize; 3]> {
    let n = ring.len();
    let fan = |from: usize| (1..n.saturating_sub(1)).map(move |k| [from % n, (from + k) % n, (from + k + 1) % n]);
    let up: DVec3 = (0..n).map(|i| (ring[i] - ring[0]).cross(ring[(i + 1) % n] - ring[0])).sum();
    let turn = |a: usize, b: usize, c: usize| (ring[b] - ring[a]).cross(ring[c] - ring[a]).dot(up);
    if n < 4 || (0..n).all(|i| turn(i, (i + 1) % n, (i + 2) % n) >= 0.0) {
        // A bent quad folds along its shorter diagonal.
        let from = usize::from(n == 4 && ring[0].distance_squared(ring[2]) > ring[1].distance_squared(ring[3]));
        return fan(from).collect();
    }
    let mut left: Vec<usize> = (0..n).collect();
    let mut out = Vec::with_capacity(n - 2);
    while left.len() > 3 {
        let m = left.len();
        let ear = (0..m).find(|&i| {
            let [a, b, c] = [left[(i + m - 1) % m], left[i], left[(i + 1) % m]];
            *steps = steps.saturating_sub(m);
            *steps == 0
                || turn(a, b, c) > 0.0
                    && !left.iter().any(|&p| {
                        ![a, b, c].contains(&p) && turn(a, b, p) >= 0.0 && turn(b, c, p) >= 0.0 && turn(c, a, p) >= 0.0
                    })
        });
        let i = ear.unwrap_or(0);
        out.push([left[(i + m - 1) % m], left[i], left[(i + 1) % m]]);
        left.remove(i);
        if *steps == 0 {
            break;
        }
    }
    out.extend((1..left.len() - 1).map(|k| [left[0], left[k], left[k + 1]]));
    out
}
