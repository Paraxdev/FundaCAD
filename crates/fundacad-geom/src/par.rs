//! A parallel pass must give the serial pass's bytes, so results come back in input order. OCCT is
//! safe across threads only while no two touch one TShape, and moved copies share theirs.

use std::collections::HashMap;
use std::sync::OnceLock;

use opencascade::primitives::Shape;
use opencascade_sys::face_query as fq;
use rayon::prelude::*;

use crate::kernel::Kind;

#[cfg(test)]
#[path = "par_tests.rs"]
mod tests;

/// OCCT readers are const and its handle counters atomic. The one writer, BRepMesh, writes into the
/// faces and edges it is given, and callers pass it shapes that share none of them.
pub struct Shared<T>(pub T);

unsafe impl<T> Send for Shared<T> {}
unsafe impl<T> Sync for Shared<T> {}

impl<T> Shared<T> {
    pub fn get(&self) -> &T {
        &self.0
    }
}

/// `FUNDACAD_THREADS` when set, else every logical processor.
pub fn threads() -> usize {
    std::env::var("FUNDACAD_THREADS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|&n| n > 0)
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get))
}

pub fn worth_it(n: usize) -> bool {
    n > 1 && pool().current_num_threads() > 1
}

/// The engine's own pool sized by `threads()`, not rayon's global one, so a host that also uses
/// rayon does not resize ours.
fn pool() -> &'static rayon::ThreadPool {
    static POOL: OnceLock<rayon::ThreadPool> = OnceLock::new();
    POOL.get_or_init(|| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads())
            .thread_name(|i| format!("fundacad-geom-{i}"))
            .start_handler(|_| fundacad_core::qos::set(fundacad_core::qos::Class::Waited))
            .build()
            .unwrap_or_else(|_| rayon::ThreadPoolBuilder::new().build().expect("a rayon pool"))
    })
}

/// Points OCCT's pool at the same thread count with BRepMesh and BOPAlgo parallel. Once per process
/// before any job, as the pool must not resize while an algorithm holds its threads.
pub fn configure_occt() -> usize {
    static DONE: OnceLock<usize> = OnceLock::new();
    *DONE.get_or_init(|| opencascade_sys::osd_smp::osd_smp_configure(threads() as i32).max(1) as usize)
}

/// `f` over `0..n` in parallel, the results in index order.
pub fn map_indexed<R: Send>(n: usize, f: impl Fn(usize) -> R + Sync + Send) -> Vec<R> {
    if !worth_it(n) {
        return (0..n).map(f).collect();
    }
    // install() so a nested pass joins this pool instead of rayon's global one.
    pool().install(|| (0..n).into_par_iter().map(f).collect())
}

/// `f` over `0..n` in parallel, the results flattened in index order.
pub fn flat_map_indexed<R: Send>(n: usize, f: impl Fn(usize) -> Vec<R> + Sync + Send) -> Vec<R> {
    map_indexed(n, f).into_iter().flatten().collect()
}

/// Groups run beside each other, a group's members in order on one thread, and results come back
/// sorted by index, the order a serial walk gives.
pub fn map_grouped<R: Send>(groups: &[Vec<usize>], f: impl Fn(usize) -> R + Sync + Send) -> Vec<(usize, R)> {
    // The longest group starts first, the placed copies of one part can be most of the wall time.
    let mut order: Vec<usize> = (0..groups.len()).collect();
    order.sort_by_key(|&g| std::cmp::Reverse(groups[g].len()));
    let work = Shared((&f, groups, &order));
    let mut out: Vec<(usize, R)> = flat_map_indexed(groups.len(), move |k| {
        let (f, groups, order) = *work.get();
        groups[order[k]].iter().map(|&i| (i, f(i))).collect()
    });
    out.sort_by_key(|(i, _)| *i);
    out
}

/// Each shape's face `TShape` addresses.
pub fn face_tshapes(shape: &Shape) -> Vec<u64> {
    tshapes(shape, Kind::Face)
}

fn tshapes(shape: &Shape, kind: Kind) -> Vec<u64> {
    crate::kernel::subshapes(shape, kind).iter().map(|s| fq::FQ_tshape(s.raw())).collect()
}

/// Groups that share no face, each in index order, ordered by first member. For work that only reads.
pub fn share_groups(shapes: &[&Shape]) -> Vec<Vec<usize>> {
    groups_by(shapes, face_tshapes)
}

/// [`share_groups`] for work that heals or meshes, which writes into the edges and vertices of what it is
/// given: groups that share none of those either. A placed copy keeps its product's TShape, so copies mesh
/// in order on one thread while the rest run beside them.
pub fn touch_groups(shapes: &[&Shape]) -> Vec<Vec<usize>> {
    groups_by(shapes, |s| [Kind::Face, Kind::Edge, Kind::Vertex].iter().flat_map(|&kind| tshapes(s, kind)).collect())
}

fn groups_by(shapes: &[&Shape], parts: impl Fn(&Shape) -> Vec<u64> + Sync + Send) -> Vec<Vec<usize>> {
    let mut parent: Vec<usize> = (0..shapes.len()).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    // A placed copy repeats the whole list, so keep only a few batches of work in memory.
    let listed = shapes.chunks(threads().saturating_mul(4)).flat_map(|batch| {
        let work = Shared(batch);
        map_indexed(batch.len(), |i| parts(work.get()[i]))
    });
    let mut owner: HashMap<u64, usize> = HashMap::new();
    for (i, parts) in listed.enumerate() {
        for t in parts {
            match owner.entry(t) {
                std::collections::hash_map::Entry::Occupied(e) => {
                    let (a, b) = (find(&mut parent, *e.get()), find(&mut parent, i));
                    if a != b {
                        parent[a.max(b)] = a.min(b);
                    }
                }
                std::collections::hash_map::Entry::Vacant(e) => {
                    e.insert(i);
                }
            }
        }
    }
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut at: HashMap<usize, usize> = HashMap::new();
    for i in 0..shapes.len() {
        let root = find(&mut parent, i);
        match at.get(&root) {
            Some(&g) => groups[g].push(i),
            None => {
                at.insert(root, groups.len());
                groups.push(vec![i]);
            }
        }
    }
    groups
}
