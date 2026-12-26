//! The stretches that can be the nearest ones, kept per small cell of the body's surface, so a shaded point tests a
//! handful of them and not a whole tree. What a cell holds is never a guess: where too many could be nearest it holds
//! none and graph.wgsl walks the tree there.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, LazyLock, Mutex};
use std::time::Duration;

use glam::Vec3;

use super::{at, Stretch};
use crate::scene::Mesh;

#[cfg(test)]
#[path = "wear_cells_tests.rs"]
mod tests;

/// graph.wgsl G_ROUND.
const ROUND: f32 = 1.3;
/// Stretches a cell is split over, unless it is no wider than half the reach. Those hold up to [`MOST`], a fine
/// toothing would need far too many cells otherwise.
const FEW: usize = 6;
const MOST: usize = 48;
/// The cells looked at before the rest is left to the tree.
const BUDGET: usize = 150_000;
/// Meshes past this many triangles keep the tree alone.
const DENSE: usize = 1_500_000;
/// Rows of a node, 4 by 4 by 4 children of one number each.
const NODE: usize = 16;

/// What a stretch's gap can be anywhere on a small piece of surface, graph.wgsl's g_gap.
struct Piece {
    c: Vec3,
    /// How far the piece reaches from `c`.
    rho: f32,
    n: Vec3,
    /// How far the normal turns from `n`.
    spread: f32,
}

impl Piece {
    /// The least and the most g_gap comes to, None where an inner stretch does not count.
    fn gap(&self, s: &Stretch, inner: bool) -> Option<(f32, f32)> {
        let ab = s.b - s.a;
        let len = ab.length().max(1e-12);
        let up = self.n.dot(ab).abs() / len;
        if inner && up > 0.7 + self.spread + 1e-4 {
            return None;
        }
        let to = s.a + ab * ((self.c - s.a).dot(ab) / (len * len)).clamp(0.0, 1.0) - self.c;
        let d = to.length();
        let flat = |d: f32| (d * d - s.radius * s.radius).max(0.0).sqrt();
        let off = (self.n.dot(to).abs() - s.radius).abs();
        let e = self.rho * (up + self.spread) + (d + self.rho) * self.spread;
        let most =
            if inner && up > 0.7 - self.spread - 1e-4 { f32::INFINITY } else { flat(d + self.rho) + 2.0 * (off + e) };
        Some((flat((d - self.rho).max(0.0)) + 2.0 * (off - e).max(0.0), most))
    }

    /// The end of `s` that is its nearest point all over the piece.
    fn end(&self, s: &Stretch) -> Option<Vec3> {
        let ab = s.b - s.a;
        let (t, far) = ((self.c - s.a).dot(ab), self.rho * ab.length());
        let len = ab.length_squared();
        (t <= -far).then_some(s.a).or((t >= len + far).then_some(s.b))
    }
}

/// A walk over the tree of [`super::field`], `visit` says how far a stretch may still lie to matter.
fn walk(rows: &[[f32; 4]], span: [f32; 2], p: Vec3, mut near: f32, mut visit: impl FnMut(Stretch) -> Option<f32>) {
    let v = |i: usize| Vec3::new(rows[i][0], rows[i][1], rows[i][2]);
    let (mut i, end) = (span[0] as usize, span[1] as usize);
    while i < end {
        let (a, b, r) = (v(i), v(i + 1), rows[i + 1][3]);
        if rows[i][3] > 0.5 {
            let gap = (a - p).max(p - b).max(Vec3::ZERO).length();
            i = if gap > near + r { rows[i][3] as usize } else { i + 2 };
            continue;
        }
        let Some(n) = visit(Stretch { a, b, radius: r }) else { return };
        near = n;
        i += 2;
    }
}

/// Adds every stretch that is the nearest somewhere on `piece` for some reach up to `want`, false past `cap` of them.
fn gather(rows: &[[f32; 4]], side: usize, piece: &Piece, want: f32, cap: usize, out: &mut Vec<Stretch>) -> bool {
    let span = [rows[0][2 * side], rows[0][2 * side + 1]];
    let inner = side == 1;
    // A reach also skips rounds too wide for it, so the nearest narrower one counts too, as far as such a reach goes.
    let (mut below, mut limit) = (f32::INFINITY, want);
    loop {
        let mut best = limit;
        walk(rows, span, piece.c, best, |s| {
            if s.radius < below {
                if let Some((_, most)) = piece.gap(&s, inner) {
                    best = best.min(most);
                }
            }
            Some(best)
        });
        let bound = best * (1.0 + 1e-4) + 1e-6;
        let mut found = vec![];
        walk(rows, span, piece.c, bound + piece.rho, |s| {
            if s.radius < below && piece.gap(&s, inner).is_some_and(|(least, _)| least <= bound) {
                found.push(s);
            }
            (found.len() <= 4 * MOST).then_some(bound + piece.rho)
        });
        if found.len() > 4 * MOST {
            return false;
        }
        let widest = found.iter().fold(0.0f32, |m, s| m.max(s.radius));
        keep(piece, &found, out);
        if out.len() > cap {
            return false;
        }
        if widest <= 0.0 {
            return true;
        }
        (below, limit) = (widest, limit.min(widest / ROUND));
    }
}

/// Moves `found` to `out` without the stretches another one always lies as near as: one met at its end alone, where a
/// stretch along the piece starts too.
fn keep(piece: &Piece, found: &[Stretch], out: &mut Vec<Stretch>) {
    let mut ends: Vec<Vec3> = vec![];
    for s in found {
        if out.contains(s) {
            continue;
        }
        let end = piece.end(s).filter(|_| s.radius == 0.0 && piece.spread == 0.0);
        if let Some(e) = end {
            let near = |p: Vec3| p.distance_squared(e) <= 1e-10 * (1.0 + e.length_squared());
            let along = |o: &Stretch| piece.n.dot(o.b - o.a).abs() <= 1e-4 * o.a.distance(o.b);
            let other = |o: &&Stretch| *o != s && o.radius == 0.0 && (near(o.a) || near(o.b)) && along(o);
            if ends.iter().any(|p| near(*p)) || found.iter().filter(other).any(|o| piece.end(o).is_none()) {
                continue;
            }
            if along(s) {
                ends.push(e);
            } else if found.iter().filter(other).count() > 0 {
                continue;
            }
        }
        out.push(*s);
    }
}

/// The part of a triangle in the cube at `lo`, empty when there is none.
fn clipped(t: &[Vec3; 3], lo: Vec3, size: f32, a: &mut Vec<Vec3>, b: &mut Vec<Vec3>) {
    a.clear();
    a.extend(t);
    for axis in 0..3 {
        for (sign, edge) in [(1.0, lo[axis]), (-1.0, -(lo[axis] + size))] {
            b.clear();
            let deep = |p: Vec3| sign * p[axis] - edge;
            for i in 0..a.len() {
                let (p, q) = (a[i], a[(i + 1) % a.len()]);
                let (dp, dq) = (deep(p), deep(q));
                if dp >= 0.0 {
                    b.push(p);
                }
                if (dp >= 0.0) != (dq >= 0.0) {
                    b.push(p + (q - p) * (dp / (dp - dq)));
                }
            }
            std::mem::swap(a, b);
        }
    }
}

struct Face {
    p: [Vec3; 3],
    n: Vec3,
    spread: f32,
}

struct Group {
    lo: Vec3,
    hi: Vec3,
    /// A point on the face, which the middle of `lo` and `hi` need not be.
    on: Vec3,
    n: Vec3,
    spread: f32,
}

struct Cell {
    /// The number in the rows that says what the cell holds.
    at: [usize; 2],
    lo: Vec3,
    size: f32,
    tris: Vec<u32>,
}

enum Held {
    Nothing,
    Split,
    Leaf([Vec<Stretch>; 2]),
}

struct Build<'a> {
    rows: &'a [[f32; 4]],
    faces: Vec<Face>,
    want: [f32; 2],
    fine: f32,
    least: f32,
}

impl Build<'_> {
    fn hold(&self, c: &mut Cell) -> Held {
        let cap = if c.size <= self.fine { MOST } else { FEW };
        let pad = c.size * 1e-3;
        let (mut a, mut b) = (vec![], vec![]);
        let mut groups: Vec<Group> = vec![];
        c.tris.retain(|t| {
            let f = &self.faces[*t as usize];
            clipped(&f.p, c.lo - pad, c.size + 2.0 * pad, &mut a, &mut b);
            let Some(first) = a.first() else { return false };
            let (lo, hi) = a.iter().fold((*first, *first), |(l, h), p| (l.min(*p), h.max(*p)));
            let same = |g: &&mut Group| {
                g.spread == 0.0
                    && f.spread == 0.0
                    && g.n.dot(f.n) > 1.0 - 1e-9
                    && (g.on - f.p[0]).dot(g.n).abs() < 1e-4 * c.size
            };
            match groups.iter_mut().find(same) {
                Some(g) => (g.lo, g.hi) = (g.lo.min(lo), g.hi.max(hi)),
                None => groups.push(Group { lo, hi, on: *first, n: f.n, spread: f.spread }),
            }
            true
        });
        if groups.is_empty() {
            return Held::Nothing;
        }
        let over = if c.size <= self.least { Held::Nothing } else { Held::Split };
        if groups.len() > 64 {
            return over;
        }
        let mut out: [Vec<Stretch>; 2] = Default::default();
        for g in &groups {
            let mid = 0.5 * (g.lo + g.hi);
            let piece =
                Piece { c: mid - g.n * g.n.dot(mid - g.on), rho: 0.5 * g.lo.distance(g.hi), n: g.n, spread: g.spread };
            for (side, list) in out.iter_mut().enumerate() {
                let want = self.want[side];
                if want > 0.0 && !gather(self.rows, side, &piece, want, cap, list) {
                    return over;
                }
            }
        }
        Held::Leaf(out)
    }

    /// What each cell holds, worked out on the threads `limit` has free. None once `stop` is set.
    fn hold_all(&self, cells: &mut [Cell], limit: &Limit, stop: &AtomicBool) -> Option<Vec<Held>> {
        let turn = limit.take(cells.len(), stop)?;
        let threads = turn.threads;
        let each = cells.len().div_ceil(limit.most * 16);
        let parts = Mutex::new(cells.chunks_mut(each).enumerate());
        let done = Mutex::new(vec![]);
        std::thread::scope(|s| {
            for _ in 0..threads {
                s.spawn(|| loop {
                    let Some((k, part)) = parts.lock().unwrap().next() else { return };
                    let mut held = vec![];
                    for c in part {
                        if stop.load(Ordering::Relaxed) {
                            return;
                        }
                        held.push(self.hold(c));
                    }
                    done.lock().unwrap().push((k, held));
                });
            }
        });
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        let mut done = done.into_inner().unwrap();
        done.sort_by_key(|(k, _)| *k);
        Some(done.into_iter().flat_map(|(_, held)| held).collect())
    }
}

/// How many threads all bodies together may work on, handed out in the order asked for.
struct Limit {
    most: usize,
    /// Threads at work, the next ticket and the tickets waiting.
    state: Mutex<(usize, u64, VecDeque<u64>)>,
    free: Condvar,
}

/// The threads taken from a [`Limit`], given back when this goes.
pub struct Turn<'a> {
    limit: &'a Limit,
    pub threads: usize,
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.limit.state.lock().unwrap().0 -= self.threads;
        self.limit.free.notify_all();
    }
}

impl Limit {
    fn new(most: usize) -> Self {
        Limit { most, state: Mutex::new((0, 0, VecDeque::new())), free: Condvar::new() }
    }

    /// Waits for at least one free thread and takes up to `want`. None once `stop` is set.
    fn take(&self, want: usize, stop: &AtomicBool) -> Option<Turn<'_>> {
        let mut state = self.state.lock().unwrap();
        let ticket = state.1;
        state.1 += 1;
        state.2.push_back(ticket);
        loop {
            if stop.load(Ordering::Relaxed) {
                state.2.retain(|t| *t != ticket);
                self.free.notify_all();
                return None;
            }
            if state.2.front() == Some(&ticket) && state.0 < self.most {
                state.2.pop_front();
                let threads = want.clamp(1, self.most - state.0);
                state.0 += threads;
                self.free.notify_all();
                return Some(Turn { limit: self, threads });
            }
            // `stop` is set without a wake up.
            state = self.free.wait_timeout(state, Duration::from_millis(20)).unwrap().0;
        }
    }
}

/// Half the cores, so the view keeps the rest.
static LIMIT: LazyLock<Limit> =
    LazyLock::new(|| Limit::new(std::thread::available_parallelism().map_or(1, |n| n.get() / 2).clamp(1, 12)));

/// One thread of the limit the cells work under, for other work on a body. None once `stop` is set.
pub fn turn(stop: &AtomicBool) -> Option<Turn<'static>> {
    LIMIT.take(1, stop)
}

/// Adds the cells of `m` to the rows [`super::field`] gave for it, good for reaches up to `want` for outer and inner
/// edges. Graph.wgsl reads them from rows 1 and 2: where the first node is, the cube, its side and the reaches.
/// Leaves the rows as they are once `stop` is set.
pub fn add(rows: &mut Vec<[f32; 4]>, m: &Mesh, want: [f32; 2], stop: &AtomicBool) {
    add_on(rows, m, want, &LIMIT, stop);
}

fn add_on(rows: &mut Vec<[f32; 4]>, m: &Mesh, want: [f32; 2], limit: &Limit, stop: &AtomicBool) {
    let count = m.indices.len() / 3;
    if count == 0 || count > DENSE || rows.len() < 4 {
        return;
    }
    let faces: Vec<Face> = m
        .indices
        .chunks_exact(3)
        .map(|t| {
            let p = [0, 1, 2].map(|k| at(&m.positions, t[k]));
            let n = [0, 1, 2].map(|k| at(&m.normals, t[k]).normalize_or_zero());
            let mean = (n[0] + n[1] + n[2]).normalize_or_zero();
            let flat = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or(mean);
            let flat = if flat.dot(mean) < 0.0 { -flat } else { flat };
            let spread = n.iter().chain([&flat]).map(|n| n.distance(mean)).fold(0.0, f32::max);
            Face { p, n: mean, spread: if spread < 1e-4 { 0.0 } else { spread } }
        })
        .collect();
    let first = faces[0].p[0];
    let (lo, hi) = faces.iter().flat_map(|f| f.p).fold((first, first), |(l, h), p| (l.min(p), h.max(p)));
    let side = (hi - lo).max_element() * 1.002;
    if !(side > 0.0 && side.is_finite()) {
        return;
    }
    let lo = 0.5 * (lo + hi) - 0.5 * side;
    let build = Build { rows, faces, want, fine: 0.5 * want[0].max(want[1]), least: side / 65536.0 };
    let base = rows.len();
    let mut new = vec![[0.0f32; 4]; NODE];
    let mut leaves: HashMap<Vec<u32>, usize> = HashMap::new();
    let all = (0..count as u32).collect();
    let mut level = vec![Cell { at: [usize::MAX, 0], lo, size: side, tris: all }];
    let mut held = vec![Held::Split];
    let mut left = BUDGET;
    loop {
        let mut next = vec![];
        for (c, held) in level.iter().zip(held) {
            let root = c.at[0] == usize::MAX;
            let put = match held {
                Held::Nothing => continue,
                Held::Leaf(lists) => {
                    let mut leaf = vec![[lists[0].len() as f32, lists[1].len() as f32, 0.0, 0.0]];
                    for s in lists.iter().flatten() {
                        leaf.extend([super::row(s.a, 0.0), super::row(s.b, s.radius)]);
                    }
                    let key = leaf.iter().flatten().map(|v| v.to_bits()).collect();
                    -((base
                        + *leaves.entry(key).or_insert_with(|| {
                            new.extend(leaf);
                            new.len() - lists.iter().map(Vec::len).sum::<usize>() * 2 - 1
                        })) as f32)
                }
                Held::Split => {
                    let size = c.size / 4.0;
                    let mut kids: Vec<Vec<u32>> = vec![vec![]; 64];
                    for t in &c.tris {
                        let p = build.faces[*t as usize].p;
                        let pad = Vec3::splat(size * 2e-3);
                        let cell = |v: Vec3| ((v - c.lo) / size).clamp(Vec3::ZERO, Vec3::splat(3.0)).as_uvec3();
                        let a = cell(p[0].min(p[1]).min(p[2]) - pad);
                        let b = cell(p[0].max(p[1]).max(p[2]) + pad);
                        for z in a.z..=b.z {
                            for y in a.y..=b.y {
                                for x in a.x..=b.x {
                                    kids[(x + 4 * y + 16 * z) as usize].push(*t);
                                }
                            }
                        }
                    }
                    let kids: Vec<_> = kids.into_iter().enumerate().filter(|(_, t)| !t.is_empty()).collect();
                    if kids.len() > left {
                        continue;
                    }
                    left -= kids.len();
                    let node = if root { 0 } else { new.len() };
                    if !root {
                        new.resize(node + NODE, [0.0; 4]);
                    }
                    for (k, tris) in kids {
                        let step = Vec3::new((k % 4) as f32, (k / 4 % 4) as f32, (k / 16) as f32);
                        next.push(Cell { at: [node + k / 4, k % 4], lo: c.lo + step * size, size, tris });
                    }
                    (base + node) as f32
                }
            };
            if !root {
                new[c.at[0]][c.at[1]] = put;
            }
        }
        if next.is_empty() {
            break;
        }
        let Some(all) = build.hold_all(&mut next, limit, stop) else { return };
        (level, held) = (next, all);
    }
    rows.extend(new);
    rows[1] = [base as f32, lo.x, lo.y, lo.z];
    rows[2] = [side, want[0], want[1], 0.0];
}

/// The reaches to add cells for so that a slider's drag asks for new ones only now and then, 0 for a side not read.
pub fn wanted(reach: [f32; 2]) -> [f32; 2] {
    reach.map(|r| if r > 0.0 { 2f32.powf(r.max(0.01).log2().ceil()) } else { 0.0 })
}
