//! The mesher's lattice with cubes of half or quarter size where the part needs them, joined by the octree pattern of
//! Labelle and Shewchuk (SIGGRAPH 2007, section 5 and figure 10). The angles are measured, not promised.

use std::collections::{HashMap, HashSet};
use std::hash::BuildHasherDefault;

use super::tetmesh::{
    norm, sub, Grid, KeyHasher, Lattice, MeshError, Neighbor, Surface, ALPHA_LONG, ALPHA_SHORT, MARGIN, TICK_EVERY,
};
use super::Need;

type V3 = [f64; 3];
type Cell = [i32; 3];

/// Halvings of the lattice size at most. Three were never measured.
const LEVELS: usize = 2;
/// Points are whole numbers of eighths of the lattice size, the half side of the smallest cube.
const UNITS: i32 = 8;
/// A point beside a change of size moves this share of an edge at most. At 0.30 the warp turned an element over in more
/// random parts, which refuses the mesh, at 0.25 many more flat ones came out.
const ALPHA_GRADED: f64 = 0.27;
/// Bits of one coordinate in a point's key.
const KEY_BITS: u32 = 21;

fn side(level: usize) -> i32 {
    UNITS >> level
}

fn key(p: Cell) -> u64 {
    p.iter().rev().fold(0, |k, &x| k << KEY_BITS | x as u64)
}

fn cell_of(k: u64) -> Cell {
    [0, 1, 2].map(|a| (k >> (a as u32 * KEY_BITS) & ((1 << KEY_BITS) - 1)) as i32)
}

fn moved(p: Cell, axis: usize, by: i32) -> Cell {
    let mut q = p;
    q[axis] += by;
    q
}

type Keys = HashSet<u64, BuildHasherDefault<KeyHasher>>;

/// The cubes of each level by the key of their lowest corner.
struct Cubes([Keys; LEVELS + 1]);

impl Cubes {
    fn has(&self, level: usize, corner: Cell) -> bool {
        corner.iter().all(|&x| x >= 0) && self.0[level].contains(&key(corner))
    }

    /// Adds a cube and those around it up to the lattice.
    fn add(&mut self, level: usize, corner: Cell) {
        for l in (0..=level).rev() {
            let s = side(l);
            if !self.0[l].insert(key(corner.map(|x| x / s * s))) {
                break;
            }
        }
    }

    fn sorted(&self, level: usize) -> Vec<Cell> {
        let mut keys: Vec<u64> = self.0[level].iter().copied().collect();
        keys.sort_unstable();
        keys.into_iter().map(cell_of).collect()
    }

    fn count(&self) -> usize {
        self.0.iter().map(HashSet::len).sum()
    }

    /// Adds the cubes one size up around the middle of every cube's edges, so sizes change by one step at a time.
    fn balance(&mut self) {
        for level in (1..=LEVELS).rev() {
            let (s, up) = (side(level), side(level - 1));
            for c in self.sorted(level) {
                for a in 0..3 {
                    let (b, d) = ((a + 1) % 3, (a + 2) % 3);
                    for (i, j) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let m = moved(moved(moved(c, a, s / 2), b, i * s), d, j * s);
                        let lo = m.map(|x| if x % up == 0 { x - up } else { x / up * up });
                        for at in 0..8 {
                            let q = [0, 1, 2].map(|k| if at >> k & 1 == 1 { lo[k] + up } else { lo[k] });
                            if (0..3).all(|k| q[k] >= 0 && q[k] <= m[k]) {
                                self.add(level - 1, q);
                            }
                        }
                    }
                }
            }
        }
    }
}

pub(super) struct Graded {
    base: V3,
    unit: f64,
    points: Vec<Cell>,
    tets: Vec<[u32; 4]>,
    /// Points where every tetrahedron is one of the even lattice's, which keep its larger warp limits.
    even: Vec<bool>,
    /// The neighbors of point `v` are `beside[first[v]..first[v + 1]]`.
    first: Vec<u32>,
    beside: Vec<u32>,
}

impl Graded {
    /// The lattice of spacing `h` around `surf`, finer where `needs` reach. At most about `cap` points.
    pub(super) fn new(
        surf: &Surface,
        h: f64,
        needs: &[Need],
        cap: usize,
        tick: &mut dyn FnMut() -> bool,
    ) -> Result<Graded, MeshError> {
        let too_many = MeshError::TooManyElements { max_tets: cap };
        let longest = Lattice::cells(surf.lo, surf.hi, h).into_iter().fold(0.0, f64::max);
        if Lattice::vertices(surf.lo, surf.hi, h) > cap as f64 || longest * UNITS as f64 >= (1u64 << KEY_BITS) as f64 {
            return Err(too_many);
        }
        let lat = Lattice::new(surf.lo, surf.hi, h);
        let base = surf.lo.map(|x| x - MARGIN as f64 * h);
        let unit = h / UNITS as f64;
        let mut cubes = Cubes(Default::default());
        touched(surf, &lat, &mut cubes, tick)?;
        refine(&mut cubes, needs, base, &lat, cap, tick)?;
        cubes.balance();
        if cubes.count() > cap {
            return Err(too_many);
        }
        if !tick() {
            return Err(MeshError::Cancelled);
        }

        let mut keys: Vec<u64> = Vec::new();
        for level in 0..=LEVELS {
            let s = side(level);
            for c in cubes.sorted(level) {
                keys.extend((0..8).map(|k| key([0, 1, 2].map(|a| c[a] + (k >> a & 1) * s))));
                keys.push(key(c.map(|x| x + s / 2)));
            }
        }
        keys.sort_unstable();
        keys.dedup();
        let index: HashMap<u64, u32, BuildHasherDefault<KeyHasher>> =
            keys.iter().enumerate().map(|(i, &k)| (k, i as u32)).collect();
        if !tick() {
            return Err(MeshError::Cancelled);
        }

        let mut even = vec![true; keys.len()];
        let mut tets: Vec<[u32; 4]> = Vec::new();
        for level in 0..=LEVELS {
            for (i, c) in cubes.sorted(level).into_iter().enumerate() {
                if i % TICK_EVERY == 0 && !tick() {
                    return Err(MeshError::Cancelled);
                }
                fill_cube(&cubes, level, c, &|p| index.contains_key(&key(p)), &mut |t, is_even| {
                    let t = t.map(|p| index[&key(p)]);
                    if !is_even {
                        t.iter().for_each(|&v| even[v as usize] = false);
                    }
                    tets.push(t);
                });
            }
        }

        let mut edges: Vec<[u32; 2]> = Vec::with_capacity(tets.len() * 12);
        for t in &tets {
            for i in 0..4 {
                edges.extend((0..4).filter(|&j| j != i).map(|j| [t[i], t[j]]));
            }
        }
        edges.sort_unstable();
        edges.dedup();
        let mut first = vec![0u32; keys.len() + 1];
        edges.iter().for_each(|e| first[e[0] as usize + 1] += 1);
        for v in 0..keys.len() {
            first[v + 1] += first[v];
        }
        let beside = edges.into_iter().map(|e| e[1]).collect();
        Ok(Graded { base, unit, points: keys.into_iter().map(cell_of).collect(), tets, even, first, beside })
    }
}

/// The lattice's cubes the part touches, and one ring around them so the surface stays off the open faces.
fn touched(surf: &Surface, lat: &Lattice, cubes: &mut Cubes, tick: &mut dyn FnMut() -> bool) -> Result<(), MeshError> {
    let reach = lat.h * 3f64.sqrt() * 0.5 * (1.0 + 1e-9);
    let mut prev: Option<(V3, f64)> = None;
    for z in MARGIN..lat.n[2] - MARGIN {
        if !tick() {
            return Err(MeshError::Cancelled);
        }
        for y in MARGIN..lat.n[1] - MARGIN {
            for x in MARGIN..lat.n[0] - MARGIN {
                let p = lat.position(lat.red([x, y, z]));
                let bound = prev.map_or(f64::INFINITY, |(q, d)| d + norm(sub(p, q)));
                let f = surf.signed(p, bound).0;
                prev = Some((p, f.abs()));
                if f > reach {
                    continue;
                }
                for k in 0..27 {
                    let at = [x + k % 3 - 1, y + k / 3 % 3 - 1, z + k / 9 - 1];
                    cubes.0[0].insert(key(at.map(|c| c as i32 * UNITS)));
                }
            }
        }
    }
    Ok(())
}

/// Halves the cubes the balls of `needs` touch while they are larger than asked.
fn refine(
    cubes: &mut Cubes,
    needs: &[Need],
    base: V3,
    lat: &Lattice,
    cap: usize,
    tick: &mut dyn FnMut() -> bool,
) -> Result<(), MeshError> {
    let h = lat.h;
    let unit = h / UNITS as f64;
    let lattice: Keys = cubes.0[0].clone();
    for (i, need) in needs.iter().enumerate() {
        if i % TICK_EVERY == 0 && !tick() {
            return Err(MeshError::Cancelled);
        }
        if cubes.count() > cap {
            return Err(MeshError::TooManyElements { max_tets: cap });
        }
        let at = [0, 1, 2].map(|a| (need.at[a] - base[a]) / unit);
        let reach = need.reach / unit;
        for level in 1..=LEVELS {
            if h / (1 << (level - 1)) as f64 <= need.size {
                break;
            }
            let s = side(level);
            let lo = at.map(|x| (((x - reach) / s as f64).floor() as i32).max(0));
            let hi = [0, 1, 2].map(|a| {
                let last = lat.n[a] as i32 * (UNITS / s) - 1;
                (((at[a] + reach) / s as f64).floor() as i32).min(last)
            });
            for z in lo[2]..=hi[2] {
                for y in lo[1]..=hi[1] {
                    for x in lo[0]..=hi[0] {
                        let c = [x * s, y * s, z * s];
                        let off = [0, 1, 2].map(|a| {
                            let (l, r) = (c[a] as f64, (c[a] + s) as f64);
                            (l - at[a]).max(at[a] - r).max(0.0)
                        });
                        if norm(off) <= reach && lattice.contains(&key(c.map(|x| x / UNITS * UNITS))) {
                            cubes.add(level, c);
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

/// The tetrahedra of cube `c`, each with whether it is one of the even lattice's. One between two equal cubes comes
/// from the lower of them alone.
fn fill_cube(cubes: &Cubes, level: usize, c: Cell, known: &dyn Fn(Cell) -> bool, out: &mut dyn FnMut([Cell; 4], bool)) {
    let s = side(level);
    let half = s / 2;
    let center = c.map(|x| x + half);
    for a in 0..3 {
        let (b, d) = ((a + 1) % 3, (a + 2) % 3);
        for high in [false, true] {
            let corner = moved(c, a, if high { s } else { 0 });
            let ring = [corner, moved(corner, b, s), moved(moved(corner, b, s), d, s), moved(corner, d, s)];
            let across = moved(c, a, if high { s } else { -s });
            let middle = moved(center, a, if high { half } else { -half });
            let edges = (0..4).map(|i| {
                let (p, q) = (ring[i], ring[(i + 1) % 4]);
                (p, q, [0, 1, 2].map(|k| (p[k] + q[k]) / 2))
            });
            if !known(middle) {
                if cubes.has(level, across) {
                    if !high {
                        continue;
                    }
                    let n = across.map(|x| x + half);
                    for (p, q, m) in edges {
                        if known(m) {
                            out([p, m, center, n], false);
                            out([m, q, center, n], false);
                        } else {
                            out([p, q, center, n], true);
                        }
                    }
                } else {
                    // The diagonal runs through a corner or the center of the cube around this one.
                    let up = 2 * s;
                    let on_it = |p: Cell| {
                        level > 0 && {
                            let r = [0, 1, 2].map(|k| p[k] - c[k] / up * up);
                            r.iter().all(|&x| x == s) || r.iter().all(|&x| x % up == 0)
                        }
                    };
                    let k = usize::from(on_it(ring[1]) || on_it(ring[3]));
                    let (p, q) = (ring[k], ring[k + 2]);
                    out([p, ring[k + 1], q, center], false);
                    out([p, q, ring[(k + 3) % 4], center], false);
                }
            } else {
                for (p, q, m) in edges {
                    if !known(m) {
                        out([p, q, middle, center], false);
                        continue;
                    }
                    for end in [p, q] {
                        let child = [0, 1, 2].map(|k| if end[k] > c[k] { c[k] + half } else { c[k] });
                        if level == LEVELS || !cubes.has(level + 1, child) {
                            out([end, m, middle, center], false);
                        }
                    }
                }
            }
        }
    }
}

impl Grid for Graded {
    fn count(&self) -> usize {
        self.points.len()
    }

    fn position(&self, v: usize) -> V3 {
        [0, 1, 2].map(|a| self.base[a] + self.unit * self.points[v][a] as f64)
    }

    fn neighbors(&self, v: usize, out: &mut Vec<Neighbor>) {
        out.clear();
        let p = self.points[v];
        for &to in &self.beside[self.first[v] as usize..self.first[v + 1] as usize] {
            let q = self.points[to as usize];
            let off = [0, 1, 2].map(|a| (q[a] - p[a]) as f64);
            let along_an_axis = off.iter().filter(|&&x| x != 0.0).count() == 1;
            let warp = match (self.even[v], along_an_axis) {
                (false, _) => ALPHA_GRADED,
                (true, true) => ALPHA_LONG,
                (true, false) => ALPHA_SHORT,
            };
            out.push(Neighbor { to: to as usize, len: norm(off) * self.unit, warp });
        }
    }

    fn each_tet(&self, tick: &mut dyn FnMut() -> bool, sign: &[i8], fill: &mut dyn FnMut([usize; 4])) -> bool {
        for (i, t) in self.tets.iter().enumerate() {
            if i % TICK_EVERY == 0 && !tick() {
                return false;
            }
            if t.iter().any(|&v| sign[v as usize] >= 0) {
                fill(t.map(|v| v as usize));
            }
        }
        true
    }

    /// The deeper end, which orders the points, so the diagonals around a prism can never run in a circle.
    fn diagonal_end(&self, val: &[f64], a: usize, b: usize, _: usize) -> usize {
        if (val[a], a) < (val[b], b) {
            a
        } else {
            b
        }
    }
}

#[cfg(test)]
#[path = "background_tests.rs"]
mod tests;
