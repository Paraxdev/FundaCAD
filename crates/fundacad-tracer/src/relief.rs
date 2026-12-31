//! The mesh a material's Displacement is drawn on: a body's triangles split until the pattern has corners to stand on,
//! each corner then moved by its height. The body's own mesh, what is picked, measured and exported, stays as it is.

use std::collections::HashMap;

use glam::Vec3;

use crate::graph_preview::features;

#[cfg(test)]
#[path = "relief_tests.rs"]
mod tests;

/// Triangle edges across one feature of the smallest pattern; what is finer shows as a bump.
const PER_FEATURE: f32 = 10.0;
/// The longest and the shortest edge as a share of the body's diagonal.
const COARSE: f32 = 1.0 / 60.0;
const FINE: f32 = 1.0 / 2500.0;
/// Corner normals closer than this many degrees belong to one smooth surface.
const SMOOTH_DEG: f32 = 8.0;
/// How far a corner between faces may move past its height, so faces that meet keep their distance up to their edge.
const MITRE: f32 = 2.5;

/// A body's triangles split for its relief. Corners of one place share their `weld`.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Fine {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub indices: Vec<u32>,
    /// The body's triangle each one is a part of.
    pub from: Vec<u32>,
    pub weld: Vec<u32>,
    pub places: usize,
    /// The two corners each one past the body's own stands between.
    pub between: Vec<[u32; 2]>,
}

/// The edge length in mm the relief `program` wants on a body of this diagonal.
pub fn edge_wanted(program: &[[f32; 4]], diagonal: f32) -> f32 {
    let least = features(program).fold(f32::INFINITY, f32::min) / PER_FEATURE;
    least.clamp(diagonal * FINE, diagonal * COARSE)
}

/// The edge length from `wanted` up that keeps the `raised` triangles of the mesh within `budget`.
pub fn edge_within(positions: &[Vec3], indices: &[u32], raised: &[bool], wanted: f32, budget: usize) -> f32 {
    let at = |i: u32| positions.get(i as usize).copied().unwrap_or_default();
    let sizes: Vec<[f32; 3]> = indices
        .chunks_exact(3)
        .zip(raised)
        .filter(|(_, r)| **r)
        .map(|(t, _)| {
            let [a, b, c] = [at(t[0]), at(t[1]), at(t[2])];
            let mut sides = [a.distance(b), b.distance(c), c.distance(a)];
            sides.sort_by(f32::total_cmp);
            sides
        })
        .collect();
    // As `refine` goes: in four while every side is too long, then as a strip along the two that still are.
    let parts = |sides: &[f32; 3], e: f32| -> f64 {
        let [short, mid, long] = sides.map(|s| (s / e).log2().ceil().clamp(0.0, 30.0) as i32);
        4f64.powi(short) * (2f64.powi(long - short) + 2f64.powi(mid - short) - 1.0)
    };
    let fits = |e: f32| -> bool { sizes.iter().map(|s| parts(s, e)).sum::<f64>() <= budget as f64 };
    let mut e = wanted.max(1e-6);
    for _ in 0..64 {
        if fits(e) {
            break;
        }
        e *= 1.15;
    }
    e
}

#[derive(Clone, Copy)]
struct Edge {
    /// The corner normals on the sides that meet here, at the lower and the higher weld.
    sides: [[Vec3; 2]; 2],
    count: u8,
    split: bool,
}

/// Where the curve along an edge leaves `n`'s end: in the smooth surface, or along the crease of two faces.
fn leaves(along: Vec3, n: [Vec3; 2], count: u8) -> Vec3 {
    let smooth = count < 2 || n[0].dot(n[1]) > SMOOTH_DEG.to_radians().cos();
    if count > 2 {
        return along;
    }
    if smooth {
        let m = if count < 2 { n[0] } else { (n[0] + n[1]).normalize_or_zero() };
        return along - m * along.dot(m);
    }
    let t = n[0].cross(n[1]).normalize_or_zero();
    if t == Vec3::ZERO {
        along
    } else {
        t * along.dot(t)
    }
}

fn weld(positions: &[Vec3]) -> (Vec<u32>, Vec<Vec3>) {
    let (lo, hi) = positions.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(l, h), p| (l.min(*p), h.max(*p)));
    let step = ((hi - lo).length() * 1e-6).max(1e-7);
    let mut cells: HashMap<[i32; 3], u32> = HashMap::with_capacity(positions.len());
    let mut places: Vec<Vec3> = vec![];
    let ids = positions
        .iter()
        .map(|&p| {
            let q = ((p - lo) / step).floor().as_ivec3();
            // A place just past a cell's side is looked for in the cell beside it too.
            let near = (0..27).map(|i| [q.x + i % 3 - 1, q.y + i / 3 % 3 - 1, q.z + i / 9 - 1]);
            let held = near.filter_map(|c| cells.get(&c)).find(|&&i| places[i as usize].distance(p) <= step);
            if let Some(i) = held {
                return *i;
            }
            places.push(p);
            let i = places.len() as u32 - 1;
            cells.entry(q.to_array()).or_insert(i);
            i
        })
        .collect();
    (ids, places)
}

/// A triangle with two sides to split and a third that is short enough, corners from where the two meet along each.
/// Halving such a one again and again would make far more triangles than its length needs.
struct Strip {
    sides: [Vec<u32>; 2],
    from: u32,
}

impl Strip {
    fn edges(&self) -> impl Iterator<Item = [u32; 2]> + '_ {
        self.sides.iter().flat_map(|s| s.windows(2).map(|w| [w[0], w[1]]))
    }

    fn fill(&self, f: &mut Fine) {
        let [l, r] = &self.sides;
        f.indices.extend([l[0], l[1], r[1]]);
        f.from.push(self.from);
        let (mut i, mut j) = (1, 1);
        while i + 1 < l.len() || j + 1 < r.len() {
            let gap = |i: usize, j: usize| match (l.get(i), r.get(j)) {
                (Some(&a), Some(&b)) => f.positions[a as usize].distance(f.positions[b as usize]),
                _ => f32::INFINITY,
            };
            if gap(i + 1, j) <= gap(i, j + 1) {
                f.indices.extend([l[i], l[i + 1], r[j]]);
                i += 1;
            } else {
                f.indices.extend([l[i], r[j + 1], r[j]]);
                j += 1;
            }
            f.from.push(self.from);
        }
    }
}

/// Splits the triangles `raised` names until no edge of theirs is longer than `edge`, and the ones beside them along
/// the edges they share, so the mesh has no gaps. Curved faces and rims are rounded by their normals as they split.
/// Stops at `most` triangles, None when `stop` says so.
pub fn refine(
    positions: &[Vec3],
    normals: &[Vec3],
    indices: &[u32],
    raised: &[bool],
    edge: f32,
    most: usize,
    stop: &dyn Fn() -> bool,
) -> Option<Fine> {
    let (weld, mut places) = weld(positions);
    let mut f = Fine {
        positions: positions.to_vec(),
        normals: (0..positions.len()).map(|i| normals.get(i).copied().unwrap_or(Vec3::Z)).collect(),
        indices: vec![],
        from: vec![],
        weld,
        places: 0,
        between: vec![],
    };
    for (t, tri) in indices.chunks_exact(3).enumerate() {
        if tri.iter().all(|&i| (i as usize) < positions.len()) {
            f.indices.extend_from_slice(tri);
            f.from.push(t as u32);
        }
    }
    let up = |t: u32| raised.get(t as usize).copied().unwrap_or(false);
    let mut strips: Vec<Strip> = vec![];
    loop {
        if stop() {
            return None;
        }
        let mut edges: HashMap<(u32, u32), Edge> = HashMap::with_capacity(f.indices.len() / 2);
        let mut splits = 0usize;
        let mut parts = f.from.len();
        let mut meet = |[mut a, mut b]: [u32; 2], from: u32| {
            if f.weld[a as usize] > f.weld[b as usize] {
                std::mem::swap(&mut a, &mut b);
            }
            let id = (f.weld[a as usize], f.weld[b as usize]);
            if id.0 == id.1 {
                return;
            }
            let e = edges.entry(id).or_insert(Edge { sides: [[Vec3::ZERO; 2]; 2], count: 0, split: false });
            if let Some(side) = e.sides.get_mut(e.count as usize) {
                *side = [f.normals[a as usize], f.normals[b as usize]];
            }
            e.count = e.count.saturating_add(1);
            if !e.split && up(from) && places[id.0 as usize].distance(places[id.1 as usize]) > edge {
                e.split = true;
                splits += 1;
            }
        };
        for (tri, &from) in f.indices.chunks_exact(3).zip(&f.from) {
            (0..3).for_each(|k| meet([tri[k], tri[(k + 1) % 3]], from));
        }
        for s in &strips {
            s.edges().for_each(|e| meet(e, s.from));
            parts += s.sides[0].len() + s.sides[1].len() - 3;
        }
        if splits == 0 || parts + 2 * splits > most {
            break;
        }
        let mut middles: HashMap<(u32, u32), u32> = HashMap::with_capacity(splits);
        for (&id, e) in edges.iter().filter(|(_, e)| e.split) {
            let (a, b) = (places[id.0 as usize], places[id.1 as usize]);
            let along = b - a;
            let ends = [0, 1].map(|k| leaves(along, [e.sides[0][k], e.sides[1][k]], e.count));
            middles.insert(id, places.len() as u32);
            places.push((a + b) * 0.5 + (ends[0] - ends[1]) * 0.125);
        }
        let old = std::mem::take(&mut f.indices);
        let froms = std::mem::take(&mut f.from);
        f.indices.reserve(old.len() + 6 * splits);
        f.from.reserve(froms.len() + 2 * splits);
        let mut corners: HashMap<(u32, u32), u32> = HashMap::with_capacity(splits * 2);
        let mut middle = |f: &mut Fine, a: u32, b: u32| {
            let (wa, wb) = (f.weld[a as usize], f.weld[b as usize]);
            let place = *middles.get(&(wa.min(wb), wa.max(wb)))?;
            Some(*corners.entry((a.min(b), a.max(b))).or_insert_with(|| {
                let (na, nb) = (f.normals[a as usize], f.normals[b as usize]);
                f.positions.push(places[place as usize]);
                f.normals.push((na + nb).try_normalize().unwrap_or(na));
                f.weld.push(place);
                f.between.push([a, b]);
                f.positions.len() as u32 - 1
            }))
        };
        for side in strips.iter_mut().flat_map(|s| &mut s.sides) {
            let mut out = Vec::with_capacity(side.len() * 2);
            for (k, &a) in side.iter().enumerate() {
                out.push(a);
                out.extend(side.get(k + 1).and_then(|&b| middle(&mut f, a, b)));
            }
            *side = out;
        }
        for (tri, from) in old.chunks_exact(3).zip(froms) {
            let mid = [0, 1, 2].map(|k| middle(&mut f, tri[k], tri[(k + 1) % 3]));
            let mut put = |t: [u32; 3]| {
                f.indices.extend(t);
                f.from.push(from);
            };
            // Turned so the split edges come first.
            let n = mid.iter().flatten().count();
            let r = match n {
                1 => mid.iter().position(Option::is_some).unwrap_or(0),
                2 => (mid.iter().position(Option::is_none).unwrap_or(0) + 1) % 3,
                _ => 0,
            };
            let [a, b, c] = [0, 1, 2].map(|k| tri[(k + r) % 3]);
            match [0, 1, 2].map(|k| mid[(k + r) % 3]) {
                [Some(x), Some(y), Some(z)] => [[a, x, z], [x, b, y], [z, y, c], [x, y, z]].into_iter().for_each(put),
                [Some(x), Some(y), None] => strips.push(Strip { sides: [vec![b, y, c], vec![b, x, a]], from }),
                [Some(x), None, None] => [[a, x, c], [x, b, c]].into_iter().for_each(put),
                _ => put([a, b, c]),
            }
        }
    }
    strips.iter().for_each(|s| s.fill(&mut f));
    f.places = places.len();
    Some(f)
}

impl Fine {
    /// The way each place moves by one mm of height, along the average of the faces that meet there and far enough
    /// that each of them moves that mm.
    pub fn ways(&self) -> Vec<Vec3> {
        let mut faces: Vec<[Vec3; 4]> = vec![[Vec3::ZERO; 4]; self.places];
        for (&w, &n) in self.weld.iter().zip(&self.normals) {
            let held = &mut faces[w as usize];
            for h in held {
                if *h == Vec3::ZERO {
                    *h = n;
                    break;
                }
                if h.dot(n) > SMOOTH_DEG.to_radians().cos() {
                    break;
                }
            }
        }
        faces
            .iter()
            .map(|held| {
                let held = || held.iter().take_while(|n| **n != Vec3::ZERO);
                let way = held().copied().sum::<Vec3>().normalize_or_zero();
                let share = held().map(|n| way.dot(*n)).sum::<f32>() / held().count().max(1) as f32;
                way * (1.0 / share.max(1.0 / MITRE)).max(1.0)
            })
            .collect()
    }

    /// The places the triangles `of` picks touch, by the body's triangle they are a part of.
    pub fn touched(&self, of: impl Fn(u32) -> bool) -> Vec<u32> {
        let mut seen = vec![false; self.places];
        for (tri, &from) in self.indices.chunks_exact(3).zip(&self.from) {
            if of(from) {
                tri.iter().for_each(|&i| seen[self.weld[i as usize] as usize] = true);
            }
        }
        (0..self.places as u32).filter(|&i| seen[i as usize]).collect()
    }

    /// The texture coordinates of the corners from those of the body's own.
    pub fn carried(&self, own: &[[f32; 2]]) -> Vec<[f32; 2]> {
        let mut out = own.to_vec();
        out.resize(self.positions.len() - self.between.len(), [1e30; 2]);
        for &[a, b] in &self.between {
            let (a, b) = (out[a as usize], out[b as usize]);
            out.push([(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5]);
        }
        out
    }

    /// Each place's point.
    pub fn spots(&self) -> Vec<Vec3> {
        let mut out = vec![Vec3::ZERO; self.places];
        self.weld.iter().zip(&self.positions).for_each(|(&w, &p)| out[w as usize] = p);
        out
    }

    /// The corners moved by the `heights` of their places, and how far each went along its own normal.
    pub fn raise(&self, ways: &[Vec3], heights: &[f32]) -> (Vec<Vec3>, Vec<f32>) {
        let by = |w: u32| ways[w as usize] * heights[w as usize];
        let moved = self.positions.iter().zip(&self.weld).map(|(p, &w)| *p + by(w)).collect();
        let lifts = self.normals.iter().zip(&self.weld).map(|(n, &w)| by(w).dot(*n)).collect();
        (moved, lifts)
    }
}
