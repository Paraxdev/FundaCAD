//! The bodies a material's Displacement moves: for the Render workspace alone, each one's mesh is split and its
//! corners moved on a thread, and both renderers draw that in its place. What is picked, measured, saved and exported
//! stays the body's own mesh. Until the moved mesh is there the same height shows as a bump.

use std::collections::{HashMap, VecDeque};
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use fundacad_client::NO_UV;
use fundacad_tracer::graph_heights::GraphHeights;
use fundacad_tracer::graph_preview::Failure;
use fundacad_tracer::scene::Relief;
use fundacad_tracer::{near, relief as split, wear, Mesh};
use glam::Vec3;

use super::material::Finish;
use super::near::Grid;
use super::scene::{Body, Scene, SceneBody};
use super::shader_program::Program;
use super::trace::{avail, feed};

#[cfg(test)]
#[path = "relief_tests.rs"]
mod tests;

/// The most triangles one moved body has, and all of them together.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const PER_BODY: usize = 400_000;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const IN_ALL: usize = 2_000_000;
#[cfg(any(target_os = "android", target_os = "ios"))]
const PER_BODY: usize = 100_000;
#[cfg(any(target_os = "android", target_os = "ios"))]
const IN_ALL: usize = 400_000;
/// How often a body the GPU was too busy for is tried again, and the wait before the first time, doubled each time up
/// to the longest.
const BUSY_TRIES: u32 = 12;
const BUSY_WAIT: Duration = Duration::from_millis(500);
const BUSY_MOST: Duration = Duration::from_secs(8);
/// How long a device that could not be made is left alone.
const NO_DEVICE: Duration = Duration::from_secs(10);

/// A body as its Displacement moved it.
pub struct Raised {
    /// The engine's body it was made from.
    pub origin: Arc<Body>,
    /// The moved mesh as the Realtime view draws it, `body.source` the same as the tracer takes it.
    pub body: SceneBody,
    lifts: Vec<f32>,
    base: Arc<Mesh>,
    /// No two have the same.
    pub number: u64,
}

impl Raised {
    /// What the tracer needs to know of the mesh before it moved.
    pub fn relief(&self) -> Relief {
        Relief { lifts: self.lifts.clone(), base: self.base.clone() }
    }
}

/// The moved body of each scene body, None where the scene's own is drawn.
#[derive(Clone, Default)]
pub struct Shown(Vec<Option<Arc<Raised>>>);

impl Shown {
    pub fn get(&self, i: usize) -> Option<&Arc<Raised>> {
        self.0.get(i)?.as_ref()
    }

    /// The moved body of `body`, which stands at `i`.
    pub fn of(&self, i: usize, body: &SceneBody) -> Option<&Arc<Raised>> {
        self.get(i).filter(|r| Arc::ptr_eq(&r.origin, &body.source))
    }

    pub fn clear(&mut self, i: usize) {
        if let Some(r) = self.0.get_mut(i) {
            *r = None;
        }
    }

    /// The body drawn for `body`, which stands at `i`.
    pub fn drawn<'a>(&'a self, i: usize, body: &'a SceneBody) -> &'a SceneBody {
        self.of(i, body).map_or(body, |r| &r.body)
    }

    /// The box around the scene as drawn, body `i` standing `apart[i]` from its place.
    pub fn aabb(&self, scene: &Scene, apart: &[Vec3]) -> Option<(Vec3, Vec3)> {
        let at = |i: usize| apart.get(i).copied().unwrap_or_default();
        let bodies = scene.bodies.iter().enumerate();
        let boxes = bodies.filter_map(|(i, b)| self.drawn(i, b).extent().map(|(lo, hi)| (lo + at(i), hi + at(i))));
        boxes.reduce(|(l, h), (a, b)| (l.min(a), h.max(b)))
    }
}

impl PartialEq for Shown {
    fn eq(&self, o: &Self) -> bool {
        let at = |s: &Self, i: usize| s.get(i).map(|r| r.number);
        (0..self.0.len().max(o.0.len())).all(|i| at(self, i) == at(o, i))
    }
}

impl std::fmt::Debug for Shown {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_list().entries(self.0.iter().map(|r| r.as_ref().map(|r| r.number))).finish()
    }
}

/// What moves a body: the heights of the material it wears and of those on single faces, None for a face that stays.
#[derive(Clone, Debug, PartialEq)]
struct Moves {
    body: Option<Arc<Program>>,
    faces: Vec<(u32, Option<Arc<Program>>)>,
    /// What is near the body, where a height asks for it.
    near: Option<Arc<Grid>>,
    budget: usize,
}

impl Moves {
    fn of(finish: Option<&Finish>, faces: &[(u32, Finish)]) -> Option<Moves> {
        let height = |f: &Finish| f.graph.2.clone();
        let body = finish.and_then(height);
        let faces: Vec<_> = faces.iter().map(|(f, m)| (*f, height(m))).collect();
        let any = body.is_some() || faces.iter().any(|(_, p)| p.is_some());
        any.then_some(Moves { body, faces, near: None, budget: 0 })
    }

    /// With the body's grid when one of the heights reads it.
    fn beside(self, near: Option<&Arc<Grid>>) -> Moves {
        let looks = |p: &Option<Arc<Program>>| p.as_ref().is_some_and(|p| near::reach(p.used()) > 0.0);
        let looks = looks(&self.body) || self.faces.iter().any(|(_, p)| looks(p));
        Moves { near: near.filter(|_| looks).cloned(), ..self }
    }

    fn on(&self, face: u32) -> Option<&Arc<Program>> {
        self.faces.iter().find(|(f, _)| *f == face).map_or(self.body.as_ref(), |(_, p)| p.as_ref())
    }
}

struct Held {
    origin: Arc<Body>,
    moves: Moves,
    /// None when it could not be made, so the bump stays.
    raised: Option<Arc<Raised>>,
}

struct Asked {
    origin: Arc<Body>,
    stop: Arc<AtomicBool>,
}

impl Drop for Asked {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

struct Job {
    origin: Arc<Body>,
    moves: Moves,
    stop: Arc<AtomicBool>,
    out: Sender<Held>,
}

/// A window's moved bodies, by body id. The mesh of an earlier height stays up while the next one is made.
pub struct Reliefs {
    held: HashMap<String, Held>,
    asked: HashMap<String, Asked>,
    done: (Sender<Held>, Receiver<Held>),
}

impl Default for Reliefs {
    fn default() -> Self {
        Reliefs { held: HashMap::new(), asked: HashMap::new(), done: channel() }
    }
}

impl Reliefs {
    /// Asks for what the scene's materials move now, `on` while a view draws it. True while a thread still works.
    pub fn step(
        &mut self,
        scene: &Scene,
        on: bool,
        finishes: &[Option<Finish>],
        faces: &[Vec<(u32, Finish)>],
        nears: &super::near::Shown,
    ) -> bool {
        self.land();
        if !on {
            self.asked.clear();
            return false;
        }
        let of = |i: usize| Moves::of(finishes.get(i)?.as_ref(), faces.get(i).map_or(&[][..], |f| f));
        let wanted: Vec<(usize, Moves)> =
            (0..scene.bodies.len()).filter_map(|i| Some((i, of(i)?.beside(nears.get(i))))).collect();
        let budget = PER_BODY.min(IN_ALL / wanted.len().max(1));
        let bodies = wanted.iter().map(|(i, _)| &scene.bodies[*i].source);
        let ids: HashMap<&String, &Arc<Body>> = bodies.map(|b| (&b.id, b)).collect();
        self.held.retain(|k, _| ids.contains_key(k));
        self.asked.retain(|k, a| ids.get(k).is_some_and(|b| Arc::ptr_eq(b, &a.origin)));
        for (i, mut moves) in wanted {
            let origin = &scene.bodies[i].source;
            moves.budget = budget;
            let same = |h: &Held| Arc::ptr_eq(&h.origin, origin) && h.moves == moves;
            // One at a time, so a drag shows each mesh as it lands and does not start over with every step.
            if self.held.get(&origin.id).is_some_and(same) || self.asked.contains_key(&origin.id) {
                continue;
            }
            let stop = Arc::new(AtomicBool::new(false));
            let job = Job { origin: origin.clone(), moves, stop: stop.clone(), out: self.done.0.clone() };
            if send(job) {
                self.asked.insert(origin.id.clone(), Asked { origin: origin.clone(), stop });
            }
        }
        !self.asked.is_empty()
    }

    fn land(&mut self) {
        while let Ok(h) = self.done.1.try_recv() {
            if self.asked.get(&h.origin.id).is_some_and(|a| Arc::ptr_eq(&a.origin, &h.origin)) {
                self.asked.remove(&h.origin.id);
                self.held.insert(h.origin.id.clone(), h);
            }
        }
    }

    /// What there is to draw in place of the scene's bodies.
    pub fn shown(&self, scene: &Scene, finishes: &[Option<Finish>], faces: &[Vec<(u32, Finish)>]) -> Shown {
        if self.held.is_empty() {
            return Shown::default();
        }
        let of = |(i, b): (usize, &SceneBody)| {
            Moves::of(finishes.get(i)?.as_ref(), faces.get(i).map_or(&[][..], |f| f))?;
            self.held.get(&b.source.id).filter(|h| Arc::ptr_eq(&h.origin, &b.source))?.raised.clone()
        };
        Shown(scene.bodies.iter().enumerate().map(of).collect())
    }
}

/// Hands a job to the one thread that has a device for it. False when it could not start.
fn send(job: Job) -> bool {
    static JOBS: OnceLock<Option<Mutex<Sender<Job>>>> = OnceLock::new();
    let jobs = JOBS.get_or_init(|| {
        let (tx, rx) = channel();
        let run = move || work(rx);
        std::thread::Builder::new().name("displacement".into()).spawn(run).ok().map(|_| Mutex::new(tx))
    });
    let Some(tx) = jobs else { return false };
    tx.lock().unwrap_or_else(|e| e.into_inner()).send(job).is_ok()
}

/// The jobs there are, those the GPU was too busy for at the end until their time comes.
#[derive(Default)]
struct Queue(VecDeque<(Job, u32, Option<Instant>)>);

impl Queue {
    fn put(&mut self, job: Job) {
        self.0.push_back((job, 0, None));
    }

    /// Puts a job back that found no room, false once it did so often enough.
    fn later(&mut self, job: Job, tries: u32) -> bool {
        let due = Instant::now() + (BUSY_WAIT * 2u32.pow(tries.min(8))).min(BUSY_MOST);
        let again = tries < BUSY_TRIES;
        if again {
            self.0.push_back((job, tries + 1, Some(due)));
        }
        again
    }

    fn next(&mut self) -> Option<(Job, u32)> {
        self.0.retain(|(j, ..)| !j.stop.load(Ordering::Relaxed));
        let now = Instant::now();
        let at = self.0.iter().position(|(.., due)| due.is_none_or(|d| d <= now))?;
        self.0.remove(at).map(|(job, tries, _)| (job, tries))
    }

    /// How long until the next one's time comes, None while there is none.
    fn wait(&self) -> Option<Duration> {
        self.0.iter().filter_map(|(.., due)| *due).min().map(|d| d.saturating_duration_since(Instant::now()))
    }
}

fn work(jobs: Receiver<Job>) {
    let mut gpu = Gpu::default();
    let mut queue = Queue::default();
    loop {
        jobs.try_iter().for_each(|j| queue.put(j));
        let Some((job, tries)) = queue.next() else {
            let found = match queue.wait() {
                Some(t) => jobs.recv_timeout(t),
                None => jobs.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match found {
                Ok(j) => queue.put(j),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            continue;
        };
        let raised = match make(&job, &mut gpu) {
            Ok(raised) => raised,
            Err(Busy) => {
                let (origin, moves, out) = (job.origin.clone(), job.moves.clone(), job.out.clone());
                if !queue.later(job, tries) {
                    let _ = out.send(Held { origin, moves, raised: None });
                }
                continue;
            }
        };
        if !job.stop.load(Ordering::Relaxed) {
            let _ = job.out.send(Held { origin: job.origin, moves: job.moves, raised: raised.map(Arc::new) });
        }
    }
}

#[derive(Default)]
struct Gpu {
    device: Option<GraphHeights>,
    failed: Option<Instant>,
}

impl Gpu {
    fn get(&mut self) -> Option<&GraphHeights> {
        if self.device.is_none() && self.failed.is_none_or(|t| t.elapsed() > NO_DEVICE) {
            // Note: a second device made while the tracer makes its own can deadlock it in the driver.
            while avail::get().starting() {
                std::thread::sleep(Duration::from_millis(100));
            }
            let made = panic::catch_unwind(|| GraphHeights::new(avail::adapter().as_deref()));
            let made = made.unwrap_or_else(|_| Err("the driver failed".into()));
            self.device = made.inspect_err(|e| log::warn!("displacement: no device, {e}")).ok();
            self.failed = self.device.is_none().then(Instant::now);
        }
        self.device.as_ref()
    }
}

/// The GPU has no time for it now.
struct Busy;

fn make(job: &Job, gpu: &mut Gpu) -> Result<Option<Raised>, Busy> {
    let stop = || job.stop.load(Ordering::Relaxed);
    // A device that is gone is made anew once.
    for _ in 0..2 {
        let Some(device) = gpu.get().filter(|_| !stop()) else { return Ok(None) };
        match panic::catch_unwind(AssertUnwindSafe(|| raise(&job.origin, &job.moves, device, &stop))) {
            Ok(Ok(raised)) => return Ok(raised),
            Ok(Err(Failure::Busy)) => {
                log::info!("displacement: the GPU is busy");
                return Err(Busy);
            }
            Ok(Err(Failure::Failed(e))) => {
                log::warn!("displacement: {e}");
                return Ok(None);
            }
            Ok(Err(Failure::Lost(e))) => {
                log::warn!("displacement: the device is gone, {e}");
                gpu.device = None;
            }
            Err(_) => {
                log::warn!("displacement: the device failed");
                gpu.device = None;
                return Ok(None);
            }
        }
    }
    Ok(None)
}

fn raise(
    origin: &Arc<Body>,
    moves: &Moves,
    gpu: &GraphHeights,
    stop: &dyn Fn() -> bool,
) -> Result<Option<Raised>, Failure> {
    static NUMBER: AtomicU64 = AtomicU64::new(1);
    let began = std::time::Instant::now();
    let base = feed::mesh_of(origin, &[]);
    let positions: Vec<Vec3> = base.positions.iter().map(|&p| p.into()).collect();
    let normals: Vec<Vec3> = base.normals.iter().map(|&n| n.into()).collect();
    let face = |t: u32| origin.face_ids.get(t as usize).copied().unwrap_or(t);
    let raised: Vec<bool> = (0..base.tri_count() as u32).map(|t| moves.on(face(t)).is_some()).collect();
    let Some((lo, hi)) = super::scene::span(positions.iter().copied()).filter(|_| raised.contains(&true)) else {
        return Ok(None);
    };
    let mut programs: Vec<Arc<Program>> = vec![];
    for p in moves.faces.iter().map(|(_, p)| p).chain([&moves.body]).flatten() {
        if !programs.contains(p) {
            programs.push(p.clone());
        }
    }
    let diagonal = (hi - lo).length();
    let wanted = programs.iter().map(|p| split::edge_wanted(p.used(), diagonal)).fold(f32::INFINITY, f32::min);
    let edge = split::edge_within(&positions, &base.indices, &raised, wanted, moves.budget);
    let most = base.tri_count() + moves.budget * 3 / 2;
    let Some(fine) = split::refine(&positions, &normals, &base.indices, &raised, edge, most, stop) else {
        return Ok(None);
    };
    let (ways, spots) = (fine.ways(), fine.spots());
    let uvs = base.uvs.as_ref().map(|own| fine.carried(own));
    let mut laid = vec![[NO_UV; 2]; uvs.as_ref().map_or(0, |_| fine.places)];
    fine.weld.iter().zip(uvs.iter().flatten()).for_each(|(&w, &uv)| laid[w as usize] = uv);
    let mut heights = vec![0.0f32; fine.places];
    let mut parts = vec![0.0f32; fine.places];
    // A place between faces of different heights goes halfway, one beside a face that stays as well.
    fine.touched(|t| moves.on(face(t)).is_none()).into_iter().for_each(|p| parts[p as usize] += 1.0);
    gpu.set_pictures(&super::pictures::atlas(programs.iter().map(|p| p.used())));
    let worn = programs.iter().any(|p| wear::reach(p.used()) != [0.0; 2]);
    let edges = if worn { wear::field(&base) } else { vec![] };
    for program in &programs {
        let places = fine.touched(|t| moves.on(face(t)) == Some(program));
        let mut rows = vec![];
        let near = moves.near.as_ref().map(|g| (&**g, Vec3::ZERO));
        program.place((lo, hi), fundacad_tracer::body_number(&origin.id), near, &mut rows);
        let point = |&p: &u32| (spots[p as usize].into(), ways[p as usize].normalize_or_zero().into());
        let points: Vec<([f32; 3], [f32; 3])> = places.iter().map(point).collect();
        let laid: Vec<[f32; 2]> = places.iter().filter_map(|&p| laid.get(p as usize).copied()).collect();
        let found = gpu.heights(&rows, &edges, &points, &laid, edge, stop)?;
        if found.len() != places.len() {
            return Ok(None);
        }
        for (&p, h) in places.iter().zip(found) {
            heights[p as usize] += if h.is_finite() { h } else { 0.0 };
            parts[p as usize] += 1.0;
        }
    }
    heights.iter_mut().zip(&parts).for_each(|(h, n)| *h /= n.max(1.0));
    let (moved, lifts) = fine.raise(&ways, &heights);
    let number = NUMBER.fetch_add(1, Ordering::Relaxed);
    let source = Arc::new(Body {
        id: origin.id.clone(),
        name: origin.name.clone(),
        etag: format!("{}~{number}", origin.etag),
        positions: moved.iter().flat_map(|p| p.to_array()).collect(),
        normals: Some(fine.normals.iter().flat_map(|n| n.to_array()).collect()),
        indices: fine.indices,
        face_ids: fine.from.iter().map(|&t| face(t)).collect(),
        face_owners: origin.face_owners.clone(),
        uvs: uvs.map(|t| t.concat()),
        ..Default::default()
    });
    let body = SceneBody::raised(source, &lifts, super::scene::closed(origin));
    log::info!(
        "displacement of {}: {} triangles, {:.2} mm apart, {:.0} ms",
        origin.id,
        body.indices.len() / 3,
        edge,
        began.elapsed().as_secs_f64() * 1e3
    );
    Ok(Some(Raised { origin: origin.clone(), body, lifts, base: Arc::new(base), number }))
}
