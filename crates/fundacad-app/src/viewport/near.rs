//! What the Near node reads of each body: its distances to the bodies around it, for the Render workspace alone. A
//! thread works them out, and both renderers read the same grid. Bodies count as the model has them, without what a
//! Displacement adds.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use fundacad_tracer::near::{self, Surface};
use glam::Vec3;

use super::material::Finish;
use super::scene::{Body, Scene, SceneBody};
use super::shader_program::Program;
use super::trace::feed;

#[cfg(test)]
#[path = "near_tests.rs"]
mod tests;

/// The most rows one body's grid has, and those of every material that reads one together.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const PER_BODY: usize = 8192;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const IN_ALL: usize = 65536;
#[cfg(any(target_os = "android", target_os = "ios"))]
const PER_BODY: usize = 4096;
#[cfg(any(target_os = "android", target_os = "ios"))]
const IN_ALL: usize = 16384;

/// A body's distances as `fundacad_tracer::near::field` lays them out.
pub struct Grid {
    pub rows: Arc<Vec<[f32; 4]>>,
    /// No two have the same.
    pub number: u64,
}

impl Grid {
    pub fn new(rows: Vec<[f32; 4]>) -> Arc<Grid> {
        static NUMBER: AtomicU64 = AtomicU64::new(1);
        Arc::new(Grid { rows: Arc::new(rows), number: NUMBER.fetch_add(1, Ordering::Relaxed) })
    }
}

impl PartialEq for Grid {
    fn eq(&self, o: &Self) -> bool {
        self.number == o.number
    }
}

impl std::fmt::Debug for Grid {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Grid {}", self.number)
    }
}

/// The grid of each scene body, None where no material asks for one or it is not there yet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown(Vec<Option<Arc<Grid>>>);

impl Shown {
    pub fn get(&self, i: usize) -> Option<&Arc<Grid>> {
        self.0.get(i)?.as_ref()
    }
}

/// How far a program and the one that moves the surface look for other bodies, 0 for not at all.
fn reach(p: &Program) -> f32 {
    p.2.iter().map(|h| near::reach(h.used())).fold(near::reach(p.used()), f32::max)
}

#[derive(Clone)]
struct Wanted {
    own: Arc<Body>,
    others: Vec<Arc<Body>>,
    reach: f32,
    most: usize,
}

impl PartialEq for Wanted {
    fn eq(&self, o: &Self) -> bool {
        let same = |(a, b): (&Arc<Body>, &Arc<Body>)| Arc::ptr_eq(a, b);
        (self.reach, self.most, self.others.len()) == (o.reach, o.most, o.others.len())
            && Arc::ptr_eq(&self.own, &o.own)
            && self.others.iter().zip(&o.others).all(same)
    }
}

/// The bodies whose materials look for others, by their place in the scene, and how far, then the rows each may have.
fn looking(scene: &Scene, finishes: &[Option<Finish>], faces: &[Vec<(u32, Finish)>]) -> (Vec<(usize, f32)>, usize) {
    let mut readers = 0;
    let mut far = |i: usize| {
        let worn = finishes.get(i).into_iter().flatten().chain(faces.get(i).into_iter().flatten().map(|(_, f)| f));
        worn.map(|f| reach(&f.graph)).filter(|r| *r > 0.0).inspect(|_| readers += 1).fold(0.0, f32::max)
    };
    let looking = (0..scene.bodies.len()).map(|i| (i, far(i))).filter(|(_, r)| *r > 0.0).collect();
    (looking, PER_BODY.min(IN_ALL / readers.max(1)))
}

/// What those bodies ask for.
fn wanted(scene: &Scene, looking: &[(usize, f32)], most: usize) -> Vec<Arc<Wanted>> {
    let of = |&(i, reach): &(usize, f32)| {
        let (lo, hi) = scene.bodies[i].extent()?;
        let close = |b: &SceneBody| {
            b.extent().is_some_and(|(l, h)| (lo - h).max(l - hi).max(Vec3::ZERO).length_squared() <= reach * reach)
        };
        let others = scene.bodies.iter().enumerate().filter(|(j, b)| *j != i && close(b));
        let others = others.map(|(_, b)| b.source.clone()).collect();
        Some(Arc::new(Wanted { own: scene.bodies[i].source.clone(), others, reach, most }))
    };
    looking.iter().filter_map(of).collect()
}

/// What was asked for last, and of which scene, so a frame that changes neither works nothing out.
struct Last {
    bodies: Vec<Arc<Body>>,
    looking: (Vec<(usize, f32)>, usize),
    wanted: Vec<Arc<Wanted>>,
}

impl Last {
    fn is_of(&self, scene: &Scene, looking: &(Vec<(usize, f32)>, usize)) -> bool {
        let same = |(a, b): (&Arc<Body>, &SceneBody)| Arc::ptr_eq(a, &b.source);
        self.looking == *looking
            && self.bodies.len() == scene.bodies.len()
            && self.bodies.iter().zip(&scene.bodies).all(same)
    }
}

struct Held {
    of: Arc<Wanted>,
    grid: Option<Arc<Grid>>,
}

struct Asked(Arc<AtomicBool>);

impl Drop for Asked {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

struct Job {
    of: Arc<Wanted>,
    stop: Arc<AtomicBool>,
    out: Sender<Held>,
}

/// A window's grids, by body id. An earlier one stays up while the next is made.
pub struct Nears {
    held: HashMap<String, Held>,
    asked: HashMap<String, Asked>,
    last: Option<Last>,
    done: (Sender<Held>, Receiver<Held>),
}

impl Default for Nears {
    fn default() -> Self {
        Nears { held: HashMap::new(), asked: HashMap::new(), last: None, done: channel() }
    }
}

impl Nears {
    /// Asks for what the scene's materials look for now, `on` while a view draws it. True while a thread still works.
    pub fn step(&mut self, scene: &Scene, on: bool, finishes: &[Option<Finish>], faces: &[Vec<(u32, Finish)>]) -> bool {
        while let Ok(h) = self.done.1.try_recv() {
            if self.asked.remove(&h.of.own.id).is_some() {
                self.held.insert(h.of.own.id.clone(), h);
            }
        }
        if !on {
            self.asked.clear();
            self.last = None;
            return false;
        }
        let looking = looking(scene, finishes, faces);
        if looking.0.is_empty() {
            (self.held, self.asked, self.last) = Default::default();
            return false;
        }
        if !self.last.as_ref().is_some_and(|l| l.is_of(scene, &looking)) {
            let wanted = wanted(scene, &looking.0, looking.1);
            let ids: HashSet<&String> = wanted.iter().map(|w| &w.own.id).collect();
            self.held.retain(|k, _| ids.contains(k));
            self.asked.retain(|k, _| ids.contains(k));
            let bodies = scene.bodies.iter().map(|b| b.source.clone()).collect();
            self.last = Some(Last { bodies, looking, wanted });
        }
        for of in self.last.iter().flat_map(|l| &l.wanted) {
            let id = &of.own.id;
            // One at a time, so a drag shows each grid as it lands and does not start over with every step.
            let same = |h: &Held| Arc::ptr_eq(&h.of, of) || h.of == *of;
            if self.held.get(id).is_some_and(same) || self.asked.contains_key(id) {
                continue;
            }
            // Nothing to work out, so a body alone does not wait for the thread.
            if of.others.is_empty() {
                self.held.insert(id.clone(), Held { of: of.clone(), grid: None });
                continue;
            }
            let stop = Arc::new(AtomicBool::new(false));
            if send(Job { of: of.clone(), stop: stop.clone(), out: self.done.0.clone() }) {
                self.asked.insert(id.clone(), Asked(stop));
            }
        }
        !self.asked.is_empty()
    }

    /// The grids there are for the scene's bodies.
    pub fn shown(&self, scene: &Scene) -> Shown {
        if self.held.is_empty() {
            return Shown::default();
        }
        Shown(scene.bodies.iter().map(|b| self.held.get(&b.source.id)?.grid.clone()).collect())
    }
}

/// Hands a job to the one thread that works them out. False when it could not start.
fn send(job: Job) -> bool {
    static JOBS: OnceLock<Option<Mutex<Sender<Job>>>> = OnceLock::new();
    let jobs = JOBS.get_or_init(|| {
        let (tx, rx) = channel();
        let run = move || work(rx);
        std::thread::Builder::new().name("near bodies".into()).spawn(run).ok().map(|_| Mutex::new(tx))
    });
    let Some(tx) = jobs else { return false };
    tx.lock().unwrap_or_else(|e| e.into_inner()).send(job).is_ok()
}

fn work(jobs: Receiver<Job>) {
    let mut surfaces = Surfaces::default();
    for job in jobs {
        let rows = rows(&job.of, &mut surfaces, &|| job.stop.load(Ordering::Relaxed));
        if let Some(rows) = rows {
            let _ = job.out.send(Held { of: job.of, grid: Some(Grid::new(rows)) });
        }
    }
}

/// The surfaces of the bodies looked at so far, each as long as its body is there.
#[derive(Default)]
struct Surfaces(Vec<(Weak<Body>, Option<Arc<Surface>>)>);

impl Surfaces {
    fn of(&mut self, b: &Arc<Body>) -> Option<Arc<Surface>> {
        self.0.retain(|(w, _)| w.strong_count() > 0);
        if let Some((_, s)) = self.0.iter().find(|(w, _)| w.as_ptr() == Arc::as_ptr(b)) {
            return s.clone();
        }
        let mesh = feed::mesh_of(b, &[]);
        let made = Surface::new(&mesh.positions, &mesh.indices).map(Arc::new);
        self.0.push((Arc::downgrade(b), made.clone()));
        made
    }
}

fn rows(of: &Wanted, surfaces: &mut Surfaces, stop: &dyn Fn() -> bool) -> Option<Vec<[f32; 4]>> {
    let began = std::time::Instant::now();
    if stop() {
        return None;
    }
    let Some(own) = surfaces.of(&of.own) else { return Some(near::NONE.to_vec()) };
    let mut others = vec![];
    for b in &of.others {
        if stop() {
            return None;
        }
        others.extend(surfaces.of(b));
    }
    let others: Vec<&Surface> = others.iter().map(|s| &**s).collect();
    let rows = near::field(&own, &others, of.reach, of.most, stop)?;
    let ms = began.elapsed().as_secs_f64() * 1e3;
    log::info!("what is near {}: {} bodies, {} rows, {ms:.0} ms", of.own.id, others.len(), rows.len());
    Some(rows)
}
