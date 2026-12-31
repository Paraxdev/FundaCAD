//! Which bodies are traced and what a change rebuilds. Meshes are keyed like blasCache.ts keys a BLAS, so an edit
//! rebuilds one BLAS, a move or hide the TLAS, and a colour or material change only restarts the accumulation.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use crate::material::{Group, PageMaterial};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub groups: Vec<Group>,
    /// Linear rgb per vertex, paint with the procedural bake composed in.
    pub colors: Option<Vec<[f32; 3]>>,
    /// The B-rep face of each triangle, empty when the mesh has none; the denoise stops at a change of face.
    pub faces: Vec<u32>,
    pub relief: Option<Relief>,
    /// The texture coordinates of each vertex, v down, 1e30 where a face has none.
    pub uvs: Option<Vec<[f32; 2]>>,
}

/// What a material's Displacement moved a mesh from.
#[derive(Debug, Clone, PartialEq)]
pub struct Relief {
    /// How far each vertex went along its normal, in mm.
    pub lifts: Vec<f32>,
    /// The body's own mesh, whose box and edges its patterns go by.
    pub base: std::sync::Arc<Mesh>,
}

impl Mesh {
    /// The mesh the body has without its relief.
    pub fn base(&self) -> &Mesh {
        self.relief.as_ref().map_or(self, |r| &r.base)
    }

    pub fn tri_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// The face of each triangle: `faces` when it covers them, else the smooth patches, triangles joined where they
    /// share a vertex of the same position and normal, so a crease or a separate part counts as a face.
    pub fn face_ids(&self) -> Vec<u32> {
        let n = self.tri_count();
        if self.faces.len() == n {
            return self.faces.clone();
        }
        let mut parent: Vec<u32> = (0..n as u32).collect();
        fn root(p: &mut [u32], mut i: u32) -> u32 {
            while p[i as usize] != i {
                p[i as usize] = p[p[i as usize] as usize];
                i = p[i as usize];
            }
            i
        }
        let q = |v: f32| (v * 1024.0).round() as i32;
        let mut first: std::collections::HashMap<([u32; 3], [i32; 3]), u32> =
            std::collections::HashMap::with_capacity(self.positions.len());
        for (t, tri) in self.indices.chunks_exact(3).enumerate() {
            for &v in tri {
                let p = self.positions.get(v as usize).copied().unwrap_or_default().map(f32::to_bits);
                let nv = self.normals.get(v as usize).copied().unwrap_or_default().map(q);
                let other = *first.entry((p, nv)).or_insert(t as u32);
                let (a, b) = (root(&mut parent, t as u32), root(&mut parent, other));
                if a != b {
                    parent[a.max(b) as usize] = a.min(b);
                }
            }
        }
        let mut number = std::collections::HashMap::new();
        (0..n as u32)
            .map(|t| {
                let r = root(&mut parent, t);
                let next = number.len() as u32;
                *number.entry(r).or_insert(next)
            })
            .collect()
    }
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BodyDesc {
    pub id: String,
    pub key: String,
    /// three.js matrixWorld.elements, column major.
    pub matrix: [f32; 16],
    #[serde(default = "yes")]
    pub visible: bool,
    #[serde(default)]
    pub materials: Vec<PageMaterial>,
    #[serde(default = "yes")]
    pub cast_shadow: bool,
    #[serde(default = "yes")]
    pub receive_shadow: bool,
    /// Seen by camera rays.
    #[serde(default = "yes")]
    pub camera: bool,
    /// Camera rays show the background where it is.
    #[serde(default)]
    pub holdout: bool,
    /// [`crate::near::field`] of it in its own space, for a material that looks for what is near it.
    #[serde(skip)]
    pub near: Option<std::sync::Arc<Vec<[f32; 4]>>>,
}

impl Default for BodyDesc {
    fn default() -> Self {
        Self {
            id: String::new(),
            key: String::new(),
            matrix: [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
            visible: true,
            materials: vec![],
            cast_shadow: true,
            receive_shadow: true,
            camera: true,
            holdout: false,
            near: None,
        }
    }
}

impl BodyDesc {
    /// The ray mask the shader culls by: RAY_CAMERA, RAY_SHADOW, RAY_GLASS or RAY_NO_SHADOW, and RAY_BOUNCE.
    pub fn ray_mask(&self) -> u32 {
        let clear = |m: &PageMaterial| {
            m.opacity.unwrap_or(1.0) < 1.0 || m.transmission.unwrap_or(0.0) * (1.0 - m.metalness.unwrap_or(0.0)) > 0.0
        };
        let glass = self.materials.iter().any(clear);
        RAY_BOUNCE
            | if self.camera { RAY_CAMERA } else { 0 }
            | match (self.cast_shadow, glass) {
                (false, _) => RAY_NO_SHADOW,
                (true, false) => RAY_SHADOW,
                (true, true) => RAY_GLASS,
            }
    }

    /// The INST_ bits the render flags add, the ray mask in bits 8 to 15.
    pub fn render_bits(&self) -> u32 {
        (self.ray_mask() << 8)
            | if self.receive_shadow { 0 } else { INST_NO_RECEIVE }
            | if self.holdout { INST_HOLDOUT } else { 0 }
    }

    /// Row major 3x4, the layout a TLAS instance takes.
    pub fn xf(&self) -> [f32; 12] {
        let e = &self.matrix;
        [e[0], e[4], e[8], e[12], e[1], e[5], e[9], e[13], e[2], e[6], e[10], e[14]]
    }
}

pub struct Instance<'a, B> {
    pub blas: &'a B,
    pub body: &'a BodyDesc,
    pub xf: [f32; 12],
}

/// `GpuInst::extra[2]` bits: the body carries layer line relief (tracer-relief).
pub const INST_RELIEF: u32 = 1;
/// `GpuInst::extra[2]` bits: the body has emitters in the light table.
pub const INST_EMITTERS: u32 = 2;
/// `GpuInst::extra[2]` bits: light samples from the body skip the shadow test.
pub const INST_NO_RECEIVE: u32 = 4;
/// `GpuInst::extra[2]` bits: camera rays show the background where the body is.
pub const INST_HOLDOUT: u32 = 8;
/// Ray mask bits, the TLAS instance mask and `GpuInst::extra[2]` bits 8 to 15.
pub const RAY_CAMERA: u32 = 1;
pub const RAY_SHADOW: u32 = 2;
pub const RAY_BOUNCE: u32 = 4;
/// Only bodies that cast no shadow, so a light sample can tell whether a bounce ray would stop short of it.
pub const RAY_NO_SHADOW: u32 = 8;
/// Bodies casting shadows that let light through, which light samples walk through in order.
pub const RAY_GLASS: u32 = 16;
/// `GpuInst::extra[3]` for a body without an emitter table.
pub const NO_EMITTERS: u32 = u32::MAX;

/// Nine vec4s, 144 bytes, the layout the shader's `Inst` struct reads.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpuInst {
    /// Object to world, row major 3x4.
    pub o2w: [f32; 12],
    pub w2o: [f32; 12],
    /// vertex base, index base, material base, triangle base
    pub base: [u32; 4],
    /// node base, material count, INST_ flag bits, emitter table offset
    pub extra: [u32; 4],
    /// One more than the row of the position buffer the texture coordinates start at, 0 for none.
    pub coords: [u32; 4],
}

/// One instance of a body whose mesh starts at `mesh` (vertex, index,
/// triangle and node base) and whose materials start at `mat_base`.
pub fn pack_inst(xf: &[f32; 12], mesh: [u32; 4], mat_base: u32, mat_count: u32) -> GpuInst {
    GpuInst {
        o2w: *xf,
        w2o: inverse(xf),
        base: [mesh[0], mesh[1], mat_base, mesh[2]],
        extra: [mesh[3], mat_count, 0, NO_EMITTERS],
        coords: [0; 4],
    }
}

/// Row major 3x4 affine inverse.
fn inverse(m: &[f32; 12]) -> [f32; 12] {
    let (a, b, c) = (m[0], m[1], m[2]);
    let (d, e, f) = (m[4], m[5], m[6]);
    let (g, h, i) = (m[8], m[9], m[10]);
    let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
    let k = if det.abs() > 1e-30 { 1.0 / det } else { 0.0 };
    let r = [
        (e * i - f * h) * k,
        (c * h - b * i) * k,
        (b * f - c * e) * k,
        (f * g - d * i) * k,
        (a * i - c * g) * k,
        (c * d - a * f) * k,
        (d * h - e * g) * k,
        (b * g - a * h) * k,
        (a * e - b * d) * k,
    ];
    let t = [m[3], m[7], m[11]];
    let mut out = [0.0; 12];
    for row in 0..3 {
        out[row * 4] = r[row * 3];
        out[row * 4 + 1] = r[row * 3 + 1];
        out[row * 4 + 2] = r[row * 3 + 2];
        out[row * 4 + 3] = -(r[row * 3] * t[0] + r[row * 3 + 1] * t[1] + r[row * 3 + 2] * t[2]);
    }
    out
}

pub trait Accel {
    type Blas;
    fn build_blas(&mut self, mesh: &Mesh) -> Self::Blas;
    fn build_tlas(&mut self, instances: &[Instance<'_, Self::Blas>]);
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Commit {
    pub blas_built: usize,
    pub tlas_built: bool,
    /// The shading buffers (geometry, colours) need uploading again.
    pub geometry: bool,
    /// The instance and material tables need uploading again.
    pub instances: bool,
    pub reset: bool,
}

struct Entry<B> {
    mesh: Mesh,
    blas: Option<B>,
}

pub struct Scene<A: Accel> {
    pub accel: A,
    meshes: BTreeMap<String, Entry<A::Blas>>,
    bodies: Vec<BodyDesc>,
    generation: u64,
    pending: Commit,
}

impl<A: Accel> Scene<A> {
    pub fn new(accel: A) -> Self {
        Scene { accel, meshes: BTreeMap::new(), bodies: Vec::new(), generation: 0, pending: Commit::default() }
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// A frame traced for an older scene is stale and must not be shown.
    pub fn accepts(&self, generation: u64) -> bool {
        generation == self.generation
    }

    pub fn bodies(&self) -> &[BodyDesc] {
        &self.bodies
    }

    /// Replaces the body list and answers the mesh keys still missing.
    pub fn set_bodies(&mut self, bodies: Vec<BodyDesc>) -> Vec<String> {
        // The render flags ride on the instances and the TLAS mask, so a shadow, camera or holdout toggle rebuilds both.
        let placed = |b: &[BodyDesc]| -> Vec<(String, [f32; 16], u32)> {
            b.iter().filter(|b| b.visible).map(|b| (b.key.clone(), b.matrix, b.render_bits())).collect()
        };
        if placed(&self.bodies) != placed(&bodies) {
            self.pending.tlas_built = true;
            self.pending.instances = true;
        }
        let mats = |b: &[BodyDesc]| -> Vec<(String, Vec<PageMaterial>)> {
            b.iter().map(|b| (b.id.clone(), b.materials.clone())).collect()
        };
        // What is near a body lies behind its materials' programs, and comes later than they do.
        let nears = |b: &[BodyDesc]| -> Vec<_> { b.iter().map(|b| b.near.clone()).collect() };
        if mats(&self.bodies) != mats(&bodies) || nears(&self.bodies) != nears(&bodies) {
            self.pending.instances = true;
        }
        if self.bodies != bodies {
            self.pending.reset = true;
        }
        self.bodies = bodies;
        let mut seen = BTreeSet::new();
        self.bodies
            .iter()
            .filter(|b| !self.meshes.contains_key(&b.key) && seen.insert(b.key.clone()))
            .map(|b| b.key.clone())
            .collect()
    }

    pub fn add_mesh(&mut self, key: &str, mesh: Mesh) {
        self.meshes.insert(key.to_string(), Entry { mesh, blas: None });
        self.pending.geometry = true;
        self.pending.reset = true;
    }

    pub fn set_colors(&mut self, key: &str, colors: Option<Vec<[f32; 3]>>) -> bool {
        let Some(e) = self.meshes.get_mut(key) else { return false };
        e.mesh.colors = colors;
        self.pending.geometry = true;
        self.pending.reset = true;
        true
    }

    /// Restarts the accumulation for a camera or look change.
    pub fn touch(&mut self) {
        self.pending.reset = true;
    }

    pub fn commit(&mut self) -> Commit {
        let used: BTreeSet<&str> = self.bodies.iter().map(|b| b.key.as_str()).collect();
        let before = self.meshes.len();
        self.meshes.retain(|k, _| used.contains(k.as_str()));
        if self.meshes.len() != before {
            self.pending.geometry = true;
        }
        let mut built = 0;
        for e in self.meshes.values_mut() {
            if e.blas.is_none() {
                e.blas = Some(self.accel.build_blas(&e.mesh));
                built += 1;
            }
        }
        let mut c = std::mem::take(&mut self.pending);
        c.blas_built = built;
        if built > 0 {
            c.tlas_built = true;
            c.instances = true;
        }
        if c.tlas_built {
            let inst = instances_of(&self.bodies, &self.meshes);
            self.accel.build_tlas(&inst);
        }
        if c.blas_built > 0 || c.tlas_built || c.geometry || c.instances || c.reset {
            c.reset = true;
            self.generation += 1;
        }
        c
    }

    /// The visible bodies whose mesh has arrived, in body order: TLAS instance
    /// i and instance table row i are the same body.
    pub fn instances(&self) -> Vec<Instance<'_, A::Blas>> {
        instances_of(&self.bodies, &self.meshes)
    }

    pub fn meshes(&self) -> impl Iterator<Item = (&str, &Mesh, Option<&A::Blas>)> {
        self.meshes.iter().map(|(k, e)| (k.as_str(), &e.mesh, e.blas.as_ref()))
    }

    pub fn mesh(&self, key: &str) -> Option<&Mesh> {
        self.meshes.get(key).map(|e| &e.mesh)
    }
}

/// The visible bodies whose mesh has arrived, in body order: TLAS instance i
/// and instance table row i are the same body.
fn instances_of<'a, B>(bodies: &'a [BodyDesc], meshes: &'a BTreeMap<String, Entry<B>>) -> Vec<Instance<'a, B>> {
    bodies
        .iter()
        .filter(|b| b.visible)
        .filter_map(|b| {
            let blas = meshes.get(&b.key)?.blas.as_ref()?;
            Some(Instance { blas, body: b, xf: b.xf() })
        })
        .collect()
}
