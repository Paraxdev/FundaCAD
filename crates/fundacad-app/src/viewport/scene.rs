use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use glam::Vec3;
use gpui_wgpu::wgpu;

pub use fundacad_client::Body;
use fundacad_client::NO_UV;

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub face: u32,
    /// How far a material's Displacement moved it along its normal, in mm.
    pub lift: f32,
    /// Its place on the body's own texture coordinates, 1e30 where it has none.
    pub uv: [f32; 2],
}

impl Vertex {
    pub const ATTRIBUTES: [wgpu::VertexAttribute; 5] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Uint32, 5 => Float32, 6 => Float32x2];

    pub fn position(&self) -> Vec3 {
        Vec3::from(self.position)
    }

    pub fn normal(&self) -> Vec3 {
        Vec3::from(self.normal)
    }
}

/// The body's triangles with no vertex shared between two faces.
fn split(b: &Body, lifts: &[f32]) -> (Vec<Vertex>, Vec<u32>) {
    let at = |v: u32| {
        let i = v as usize * 3;
        Vec3::new(b.positions[i], b.positions[i + 1], b.positions[i + 2])
    };
    let given = |v: u32| {
        b.normals.as_ref().map(|n| {
            let i = v as usize * 3;
            Vec3::new(n[i], n[i + 1], n[i + 2])
        })
    };
    let uv = |v: u32| {
        let i = v as usize * 2;
        b.uvs.as_ref().and_then(|t| Some([*t.get(i)?, *t.get(i + 1)?])).unwrap_or([NO_UV; 2])
    };
    let mut split: HashMap<(u32, u32), u32> = HashMap::new();
    let mut vertices = Vec::with_capacity(b.positions.len() / 3);
    let mut indices = Vec::with_capacity(b.indices.len());
    for (t, tri) in b.indices.chunks_exact(3).enumerate() {
        let face = b.face_ids.get(t).copied().unwrap_or(t as u32);
        let flat = (at(tri[1]) - at(tri[0])).cross(at(tri[2]) - at(tri[0])).normalize_or_zero();
        for &v in tri {
            let index = *split.entry((v, face)).or_insert_with(|| {
                let lift = lifts.get(v as usize).copied().unwrap_or(0.0);
                let (position, normal) = (at(v).into(), given(v).unwrap_or(flat).into());
                vertices.push(Vertex { position, normal, face, lift, uv: uv(v) });
                vertices.len() as u32 - 1
            });
            indices.push(index);
        }
    }
    (vertices, indices)
}

/// A body as the viewport draws and picks it: no vertex is shared between two faces, so each vertex knows its face.
pub struct SceneBody {
    pub source: Arc<Body>,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    /// The box around every vertex as built, so the scene box folds one box per body instead of every vertex.
    pub(super) extent: Option<(Vec3, Vec3)>,
    /// The padded box around every vertex, the cheap cull before the tree.
    pub(super) reach: Option<(Vec3, Vec3)>,
    /// Built off the UI thread by `Scene::warm_trees`, a pick before then tests every triangle.
    tree: Arc<OnceLock<super::bvh::Bvh>>,
    tree_queued: Arc<AtomicBool>,
    /// Built here rather than at upload so a streamed import pays for them on its build threads, not the UI thread.
    pub(super) segments: Vec<super::wire::Segment>,
    pub(super) lines: super::edges::Lines,
    pub(super) lines_reach: Option<(Vec3, Vec3)>,
    pub(super) line_groups: Arc<Vec<super::edges::Group>>,
    pub(super) closed: bool,
    sharp: Arc<OnceLock<super::edge_sharp::Sharpness>>,
    runs: OnceLock<super::face_runs::Runs>,
    spots: OnceLock<Vec<Option<Vec3>>>,
}

impl SceneBody {
    pub fn new(source: Arc<Body>) -> Self {
        let (vertices, indices) = split(&source, &[]);
        let segments = super::wire::segments(&source);
        let closed = closed(&source);
        let lines = super::edges::polylines(&source);
        Self::made(source, vertices, indices, segments, lines, closed)
    }

    /// What a material's Displacement made of a body, `lifts` by the vertices of `source`. It has no edges.
    pub(super) fn raised(source: Arc<Body>, lifts: &[f32], closed: bool) -> Self {
        let (vertices, indices) = split(&source, lifts);
        Self::made(source, vertices, indices, vec![], vec![], closed)
    }

    /// From parts that already match `source`.
    pub(super) fn made(
        source: Arc<Body>,
        vertices: Vec<Vertex>,
        indices: Vec<u32>,
        segments: Vec<super::wire::Segment>,
        lines: Vec<Vec<Vec3>>,
        closed: bool,
    ) -> Self {
        let extent = span(vertices.iter().map(Vertex::position));
        let reach = extent.map(|(lo, hi)| {
            let pad = (hi - lo).max_element().max(lo.abs().max(hi.abs()).max_element()) * 1e-5 + 1e-12;
            (lo - Vec3::splat(pad), hi + Vec3::splat(pad))
        });
        let lines = Arc::new(lines);
        let lines_reach = super::edges::span_of(&lines);
        let line_groups = Arc::new(super::edges::groups(&lines));
        Self {
            source,
            vertices,
            indices,
            extent,
            reach,
            tree: Arc::default(),
            tree_queued: Arc::default(),
            segments,
            lines,
            lines_reach,
            line_groups,
            closed,
            sharp: Arc::default(),
            runs: OnceLock::new(),
            spots: OnceLock::new(),
        }
    }

    /// Waits for a build in flight rather than starting a second one.
    #[cfg(test)]
    pub(super) fn tree(&self) -> &super::bvh::Bvh {
        self.tree.get_or_init(|| super::bvh::Bvh::build_body(&self.source))
    }

    pub(super) fn ready_tree(&self) -> Option<&super::bvh::Bvh> {
        self.tree.get()
    }

    #[cfg(test)]
    pub(super) fn tree_built(&self) -> bool {
        self.tree.get().is_some()
    }

    pub(super) fn extent(&self) -> Option<(Vec3, Vec3)> {
        self.extent
    }

    /// Which of the body's edges drag into a fillet, once `Scene::warm_trees` has read them beside the picking tree.
    pub(super) fn sharpness(&self) -> Option<&super::edge_sharp::Sharpness> {
        self.sharp.get()
    }

    pub(super) fn warm_sharpness(&self) {
        self.sharp.get_or_init(|| super::edge_sharp::of_body(&self.source, &self.lines));
    }

    /// Lets go of the cell a build in flight fills, so it stays empty.
    #[cfg(test)]
    pub(super) fn forget_sharpness(&mut self) {
        self.sharp = Arc::default();
    }

    pub(super) fn runs(&self) -> &super::face_runs::Runs {
        self.runs.get_or_init(|| super::face_runs::runs_of(&self.source))
    }

    pub fn owner(&self, face: u32) -> Option<&str> {
        self.source.face_owners.get(face as usize)?.as_deref()
    }

    /// The body as a push reads it.
    pub fn faces(&self) -> crate::plastic::Faces<'_> {
        let owners = &self.source.face_owners;
        let spots = self.spots.get_or_init(|| {
            let mut spots = vec![None; owners.len()];
            for v in &self.vertices {
                if let Some(spot) = spots.get_mut(v.face as usize) {
                    spot.get_or_insert(v.position());
                }
            }
            spots
        });
        crate::plastic::Faces { id: &self.source.id, owners, spots }
    }
}

/// Below this many triangles one thread is quicker than starting more.
pub(super) const PARALLEL_FROM: usize = 200_000;

/// How many threads build `bodies` new bodies of `triangles` in all, on a machine with `cores`.
pub fn build_threads(bodies: usize, triangles: usize, cores: usize) -> usize {
    if triangles < PARALLEL_FROM {
        1
    } else {
        cores.min(8).min(bodies).max(1)
    }
}

/// `SceneBody::new` for each, in order. Measured on the UI thread alone it took 0.9 s for a 7.1M triangle import.
pub fn build_all(sources: Vec<Arc<Body>>) -> Vec<SceneBody> {
    let triangles = sources.iter().map(|b| b.indices.len() / 3).sum();
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let threads = build_threads(sources.len(), triangles, cores);
    if threads <= 1 {
        return sources.into_iter().map(SceneBody::new).collect();
    }
    let per = sources.len().div_ceil(threads);
    std::thread::scope(|s| {
        let parts: Vec<_> = sources
            .chunks(per)
            .map(|part| s.spawn(move || part.iter().cloned().map(SceneBody::new).collect::<Vec<_>>()))
            .collect();
        parts.into_iter().flat_map(|p| p.join().expect("a scene body build panicked")).collect()
    })
}

#[derive(Default)]
pub struct Scene {
    pub bodies: Vec<SceneBody>,
    /// Bumped on every change, so the renderer knows to sync.
    pub revision: u64,
    ids: HashMap<String, usize>,
    /// Bodies built ahead for the next `set`, replacements for shown ones that must not show before it.
    spare: Vec<SceneBody>,
    /// The engine's bodies that a stand in covers, by index.
    under: Vec<(usize, SceneBody)>,
    /// The Divide Face steps of the document, whose pieces stay apart.
    pub(super) divides: HashSet<String>,
}

impl Scene {
    pub fn set(&mut self, bodies: &[Arc<Body>]) {
        let mut old: Vec<Option<SceneBody>> = std::mem::take(&mut self.bodies).into_iter().map(Some).collect();
        old.extend(std::mem::take(&mut self.spare).into_iter().map(Some));
        old.extend(std::mem::take(&mut self.under).into_iter().map(|(_, b)| Some(b)));
        let mut slots: Vec<Option<SceneBody>> = bodies
            .iter()
            .map(|b| old.iter_mut().find(|o| o.as_ref().is_some_and(|o| Arc::ptr_eq(&o.source, b)))?.take())
            .collect();
        let fresh: Vec<usize> = (0..slots.len()).filter(|&i| slots[i].is_none()).collect();
        let built = build_all(fresh.iter().map(|&i| bodies[i].clone()).collect());
        for (i, body) in fresh.into_iter().zip(built) {
            slots[i] = Some(body);
        }
        self.bodies = slots.into_iter().flatten().collect();
        self.ids.clear();
        for (i, b) in self.bodies.iter().enumerate() {
            self.ids.entry(b.source.id.clone()).or_insert(i);
        }
        self.revision += 1;
    }

    /// Shows `body` in place of the one at `i` until the next `set` or `uncover`.
    pub(super) fn cover(&mut self, i: usize, body: SceneBody) {
        let was = std::mem::replace(&mut self.bodies[i], body);
        if !self.under.iter().any(|(at, _)| *at == i) {
            self.under.push((i, was));
        }
        self.revision += 1;
    }

    /// Puts the engine's own bodies back. False when none was covered.
    pub(super) fn uncover(&mut self) -> bool {
        let any = !self.under.is_empty();
        for (i, b) in std::mem::take(&mut self.under) {
            self.bodies[i] = b;
        }
        self.revision += u64::from(any);
        any
    }

    /// Takes back the stand in made from `source`, if one is up.
    pub(super) fn take_cover(&mut self, source: &Arc<Body>) -> Option<SceneBody> {
        let k = self.under.iter().position(|(i, _)| Arc::ptr_eq(&self.bodies[*i].source, source))?;
        let (i, was) = self.under.swap_remove(k);
        self.revision += 1;
        Some(std::mem::replace(&mut self.bodies[i], was))
    }

    pub(super) fn covered(&self) -> bool {
        !self.under.is_empty()
    }

    /// The engine's body at `i`, also while a stand in covers it.
    pub(super) fn engine_body(&self, i: usize) -> &SceneBody {
        self.under.iter().find(|(at, _)| *at == i).map_or(&self.bodies[i], |(_, b)| b)
    }

    /// Adds bodies built off the UI thread after every body already shown, so no shown index moves.
    pub fn append(&mut self, built: Vec<SceneBody>) {
        if built.is_empty() {
            return;
        }
        for b in built {
            self.ids.entry(b.source.id.clone()).or_insert(self.bodies.len());
            self.bodies.push(b);
        }
        self.revision += 1;
    }

    /// Bodies whose id is already shown wait for the next `set`, the rest join at once.
    pub fn append_or_stash(&mut self, built: Vec<SceneBody>) {
        let (stash, join): (Vec<_>, Vec<_>) = built.into_iter().partition(|b| self.ids.contains_key(&b.source.id));
        self.spare.extend(stash);
        self.append(join);
    }

    /// Builds the picking tree and the edge sharpness of every body without them on background threads. A body dropped before its turn is
    /// skipped.
    pub fn warm_trees(&self) {
        let jobs: Vec<_> = self
            .bodies
            .iter()
            .chain(&self.spare)
            .filter(|b| b.tree.get().is_none() && !b.tree_queued.swap(true, Ordering::Relaxed))
            .map(|b| TreeJob {
                body: b.source.clone(),
                tree: b.tree.clone(),
                queued: b.tree_queued.clone(),
                sharp: b.sharp.clone(),
                lines: b.lines.clone(),
            })
            .collect();
        if !jobs.is_empty() {
            TREES.add(jobs);
        }
    }

    pub fn unstash(&mut self) {
        self.spare.clear();
    }

    pub fn holds(&self, body: &Arc<Body>) -> bool {
        self.bodies
            .iter()
            .chain(&self.spare)
            .chain(self.under.iter().map(|(_, b)| b))
            .any(|b| Arc::ptr_eq(&b.source, body))
    }

    pub fn body_index(&self, id: &str) -> Option<usize> {
        self.ids.get(id).copied()
    }

    pub fn triangles(&self) -> usize {
        self.bodies.iter().map(|b| b.indices.len() / 3).sum()
    }

    /// Centre and radius of a sphere around every vertex.
    pub fn bounds(&self) -> Option<(Vec3, f32)> {
        let (min, max) = self.aabb()?;
        let centre = (min + max) * 0.5;
        Some((centre, (max - centre).length()))
    }

    /// The box around every vertex, min and max corners.
    pub fn aabb(&self) -> Option<(Vec3, Vec3)> {
        self.bodies.iter().filter_map(|b| b.extent).reduce(|(lo, hi), (l, h)| (lo.min(l), hi.max(h)))
    }
}

/// The box around `points`, None for none.
pub fn span(mut points: impl Iterator<Item = Vec3>) -> Option<(Vec3, Vec3)> {
    let first = points.next()?;
    Some(points.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p))))
}

/// The box around the positions of `bodies`, as the engine built them.
pub fn bodies_box<'a>(bodies: impl IntoIterator<Item = &'a Body>) -> Option<(Vec3, Vec3)> {
    span(bodies.into_iter().flat_map(|b| b.positions.chunks_exact(3).map(Vec3::from_slice)))
}

/// Whether the mesh bounds a solid: after welding positions, every edge is shared by exactly two triangles.
/// Note: the engine splits vertices per face, so the weld (1e-5 of the box diagonal) is what joins faces.
pub fn closed(body: &Body) -> bool {
    let Some((lo, hi)) = bodies_box([body]) else { return false };
    let step = ((hi - lo).length() * 1e-5).max(f32::MIN_POSITIVE);
    let mut cells: HashMap<[i64; 3], Vec<(Vec3, u32)>> = HashMap::new();
    let mut count = 0u32;
    let ids: Vec<u32> = body
        .positions
        .chunks_exact(3)
        .map(|p| {
            let p = Vec3::from_slice(p);
            let cell = ((p - lo) / step).floor().as_i64vec3().to_array();
            let near = (-1..=1).flat_map(|x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| [x, y, z])));
            let found = near
                .filter_map(|d| cells.get(&[cell[0] + d[0], cell[1] + d[1], cell[2] + d[2]]))
                .flatten()
                .find(|(q, _)| q.distance(p) <= step)
                .map(|&(_, id)| id);
            found.unwrap_or_else(|| {
                count += 1;
                cells.entry(cell).or_default().push((p, count - 1));
                count - 1
            })
        })
        .collect();
    let mut edges: HashMap<(u32, u32), u32> = HashMap::new();
    for tri in body.indices.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|i| ids.get(tri[i] as usize).copied());
        let (Some(a), Some(b), Some(c)) = (a, b, c) else { return false };
        if a == b || b == c || a == c {
            continue;
        }
        for (x, y) in [(a, b), (b, c), (c, a)] {
            *edges.entry((x.min(y), x.max(y))).or_default() += 1;
        }
    }
    !edges.is_empty() && edges.values().all(|&n| n == 2)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A box from `min` to `max` with one face per side, every face owned by `owner`. Faces: 0 -X, 1 +X, 2 -Y,
    /// 3 +Y, 4 -Z, 5 +Z.
    pub fn block(min: Vec3, max: Vec3, owner: &str) -> Body {
        let mut positions = Vec::new();
        let mut normals = Vec::new();
        let mut indices = Vec::new();
        let mut face_ids = Vec::new();
        for (face, (axis, high)) in
            [(0, false), (0, true), (1, false), (1, true), (2, false), (2, true)].into_iter().enumerate()
        {
            let n = Vec3::AXES[axis] * if high { 1.0 } else { -1.0 };
            let (u, v) = (Vec3::AXES[(axis + 1) % 3], Vec3::AXES[(axis + 2) % 3]);
            let base = positions.len() as u32 / 3;
            for (a, b) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                let mut p = min + (max - min) * (u * a + v * b);
                p[axis] = if high { max[axis] } else { min[axis] };
                positions.extend(p.to_array());
                normals.extend(n.to_array());
            }
            indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
            face_ids.extend([face as u32, face as u32]);
        }
        Body {
            id: "body1".into(),
            positions,
            normals: Some(normals),
            indices,
            face_ids,
            face_owners: vec![Some(owner.into()); 6],
            ..Default::default()
        }
    }

    #[test]
    fn splits_vertices_between_faces() {
        let mut positions = vec![0.0f32; 12];
        positions[3] = 1.0;
        positions[7] = 1.0;
        positions[11] = 1.0;
        let body = Body {
            positions,
            indices: vec![0, 1, 2, 0, 2, 3],
            face_ids: vec![0, 1],
            face_owners: vec![Some("ex1".into()), None],
            ..Default::default()
        };
        let b = SceneBody::new(Arc::new(body));
        assert_eq!(b.vertices.len(), 6);
        assert_eq!(b.owner(0), Some("ex1"));
        assert_eq!(b.owner(1), None);
        assert!(b.indices[..3].iter().all(|&i| b.vertices[i as usize].face == 0));
        assert!(b.indices[3..].iter().all(|&i| b.vertices[i as usize].face == 1));
    }

    #[test]
    fn keeps_unchanged_bodies() {
        let a = Arc::new(block(Vec3::ZERO, Vec3::ONE, "ex1"));
        let mut scene = Scene::default();
        scene.set(&[a.clone()]);
        let first = scene.bodies[0].vertices.as_ptr();
        scene.set(&[a]);
        assert_eq!(scene.bodies[0].vertices.as_ptr(), first);
        assert_eq!(scene.revision, 2);
    }
}

struct TreeJob {
    body: Arc<Body>,
    tree: Arc<OnceLock<super::bvh::Bvh>>,
    queued: Arc<AtomicBool>,
    sharp: Arc<OnceLock<super::edge_sharp::Sharpness>>,
    lines: super::edges::Lines,
}

/// One pool for every scene, so a streamed import that warms per chunk never runs more builders than cores.
struct TreePool {
    state: Mutex<(std::collections::VecDeque<TreeJob>, usize)>,
}

static TREES: TreePool = TreePool { state: Mutex::new((std::collections::VecDeque::new(), 0)) };

impl TreePool {
    fn add(&'static self, jobs: Vec<TreeJob>) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.0.extend(jobs);
        let triangles = state.0.iter().map(|j| j.body.indices.len() / 3).sum();
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
        let want = build_threads(state.0.len(), triangles, cores);
        while state.1 < want {
            state.1 += 1;
            if let Err(e) = std::thread::Builder::new().name("pick tree".into()).spawn(move || self.work()) {
                log::warn!("pick tree thread: {e}");
                state.1 -= 1;
                if state.1 == 0 {
                    for job in state.0.drain(..) {
                        job.queued.store(false, Ordering::Relaxed);
                    }
                }
                break;
            }
        }
    }

    fn work(&self) {
        loop {
            let job = {
                let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
                match state.0.pop_front() {
                    Some(job) => job,
                    None => {
                        state.1 -= 1;
                        return;
                    }
                }
            };
            if Arc::strong_count(&job.tree) > 1 {
                job.tree.get_or_init(|| super::bvh::Bvh::build_body(&job.body));
            }
            if Arc::strong_count(&job.sharp) > 1 {
                job.sharp.get_or_init(|| super::edge_sharp::of_body(&job.body, &job.lines));
            }
        }
    }
}
