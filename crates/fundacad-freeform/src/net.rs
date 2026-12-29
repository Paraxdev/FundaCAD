use crate::cage::{key, Cage, Problem};
use crate::vec3::*;
use std::collections::HashMap;

pub(crate) const NONE: u32 = u32::MAX;

/// How a cage hangs together, without its places, so a drag only works the places out again.
///
/// Everything is told by corner: corner `k` is one point of one face, `side[k]` the edge from it to the next one round.
#[derive(Clone, Debug)]
pub(crate) struct Net {
    pub points: usize,
    pub starts: Vec<u32>,
    pub vert: Vec<u32>,
    pub face: Vec<u32>,
    pub side: Vec<u32>,
    pub edges: Vec<[u32; 2]>,
    /// The corners whose side runs along the edge from its first point and from its second.
    pub wings: Vec<[u32; 2]>,
    pub sharp: Vec<bool>,
    /// Points the surface runs right through, with no rounding.
    pub fixed: Vec<bool>,
}

/// What lies round a point, counterclockwise. `rim[i]` and `rim[i + 1]` are the neighbors across face `i`, `far[i]`
/// the point opposite in it. A closed fan has as many of one as of the other, an open one a neighbor more.
#[derive(Debug, Default)]
pub(crate) struct Fan {
    pub rim: Vec<u32>,
    pub far: Vec<u32>,
    pub open: bool,
    /// Which face of the fan was asked about.
    pub at: usize,
}

impl Net {
    pub fn new(cage: &Cage) -> Result<Net, Problem> {
        cage.check()?;
        Ok(Net::unchecked(cage))
    }

    /// For a part cut out of a sound cage, whose rim may touch itself in a point.
    pub fn unchecked(cage: &Cage) -> Net {
        let corners: usize = cage.faces.iter().map(Vec::len).sum();
        let mut net = Net {
            points: cage.points.len(),
            starts: Vec::with_capacity(cage.faces.len() + 1),
            vert: Vec::with_capacity(corners),
            face: Vec::with_capacity(corners),
            side: Vec::with_capacity(corners),
            edges: Vec::new(),
            wings: Vec::new(),
            sharp: Vec::new(),
            fixed: vec![false; cage.points.len()],
        };
        let mut ids: HashMap<[u32; 2], u32> = HashMap::with_capacity(corners);
        for (f, face) in cage.faces.iter().enumerate() {
            net.starts.push(net.vert.len() as u32);
            for (i, &a) in face.iter().enumerate() {
                let b = face[(i + 1) % face.len()];
                let id = *ids.entry(key(a, b)).or_insert_with(|| {
                    net.edges.push(key(a, b));
                    net.wings.push([NONE; 2]);
                    net.edges.len() as u32 - 1
                });
                net.wings[id as usize][usize::from(a > b)] = net.vert.len() as u32;
                net.vert.push(a);
                net.face.push(f as u32);
                net.side.push(id);
            }
        }
        net.starts.push(net.vert.len() as u32);
        net.sharp = net.wings.iter().map(|w| w.contains(&NONE)).collect();
        for &[a, b] in &cage.creases {
            if let Some(&e) = ids.get(&key(a, b)) {
                net.sharp[e as usize] = true;
            }
        }
        let mut faces = vec![0u32; net.points];
        let mut open = vec![false; net.points];
        for &v in &net.vert {
            faces[v as usize] += 1;
        }
        for (e, w) in net.edges.iter().zip(&net.wings) {
            if w.contains(&NONE) {
                open[e[0] as usize] = true;
                open[e[1] as usize] = true;
            }
        }
        let sharp = net.sharp_counts();
        for v in 0..net.points {
            net.fixed[v] = sharp[v] >= 3 || (open[v] && faces[v] == 1);
        }
        net
    }

    pub fn faces(&self) -> usize {
        self.starts.len() - 1
    }

    pub fn all_quads(&self) -> bool {
        self.starts.windows(2).all(|w| w[1] - w[0] == 4)
    }

    pub fn next(&self, k: u32) -> u32 {
        let f = self.face[k as usize] as usize;
        if k + 1 == self.starts[f + 1] {
            self.starts[f]
        } else {
            k + 1
        }
    }

    pub fn prev(&self, k: u32) -> u32 {
        let f = self.face[k as usize] as usize;
        if k == self.starts[f] {
            self.starts[f + 1] - 1
        } else {
            k - 1
        }
    }

    pub fn sharp_counts(&self) -> Vec<u8> {
        let mut out = vec![0u8; self.points];
        for (e, _) in self.edges.iter().zip(&self.sharp).filter(|(_, s)| **s) {
            for &v in e {
                out[v as usize] = out[v as usize].saturating_add(1);
            }
        }
        out
    }

    /// The corner at the same point in the next face counterclockwise.
    fn onward(&self, k: u32) -> Option<u32> {
        let p = self.prev(k);
        self.across(p)
    }

    /// The corner at the same point in the next face clockwise.
    fn backward(&self, k: u32) -> Option<u32> {
        self.across(k).map(|other| self.next(other))
    }

    /// The corner of the other face that runs the same edge the other way.
    pub fn across(&self, k: u32) -> Option<u32> {
        let [a, b] = self.wings[self.side[k as usize] as usize];
        let other = if a == k { b } else { a };
        (other != NONE).then_some(other)
    }

    /// `split` stops the fan at sharp edges, which is right for a point with two or more of them.
    pub fn fan(&self, k: u32, split: bool) -> Fan {
        let wall = |e: u32| split && self.sharp[e as usize];
        let mut first = k;
        let mut at = 0;
        let mut open = false;
        loop {
            if wall(self.side[first as usize]) {
                open = true;
                break;
            }
            match self.backward(first) {
                Some(b) if b == k => break,
                Some(b) => {
                    first = b;
                    at += 1;
                }
                None => {
                    open = true;
                    break;
                }
            }
        }
        if !open {
            first = k;
            at = 0;
        }
        let mut fan = Fan { open, at, ..Fan::default() };
        let mut c = first;
        loop {
            fan.rim.push(self.vert[self.next(c) as usize]);
            fan.far.push(self.vert[self.next(self.next(c)) as usize]);
            let before = self.prev(c);
            let last = self.vert[before as usize];
            if open && wall(self.side[before as usize]) {
                fan.rim.push(last);
                break;
            }
            match self.onward(c) {
                Some(n) if n == first => {
                    if open {
                        fan.rim.push(last);
                    }
                    break;
                }
                Some(n) => c = n,
                None => {
                    fan.rim.push(last);
                    break;
                }
            }
        }
        fan
    }

    /// One round of subdivision. Old points keep their numbers, then follow the face points and the edge points. The
    /// face that grows out of corner `k` is face `k`.
    pub fn refine(&self) -> Net {
        let (v, f, e) = (self.points, self.faces(), self.edges.len());
        let corners = self.vert.len();
        let edge_point = |e: u32| (v + f) as u32 + e;
        let half = |e: u32, at: u32| 2 * e + u32::from(self.edges[e as usize][1] == at);
        let inner = |k: u32| (2 * e) as u32 + k;
        let mut net = Net {
            points: v + f + e,
            starts: (0..=corners as u32).map(|i| 4 * i).collect(),
            vert: Vec::with_capacity(4 * corners),
            face: (0..4 * corners as u32).map(|i| i / 4).collect(),
            side: Vec::with_capacity(4 * corners),
            edges: Vec::with_capacity(2 * e + corners),
            wings: vec![[NONE; 2]; 2 * e + corners],
            sharp: Vec::with_capacity(2 * e + corners),
            fixed: self.fixed.clone(),
        };
        net.fixed.resize(net.points, false);
        for (i, &[a, b]) in self.edges.iter().enumerate() {
            net.edges.push([a, edge_point(i as u32)]);
            net.edges.push([b, edge_point(i as u32)]);
            net.sharp.extend([self.sharp[i]; 2]);
        }
        for k in 0..corners as u32 {
            net.edges.push([edge_point(self.side[k as usize]), v as u32 + self.face[k as usize]]);
            net.sharp.push(false);
        }
        for k in 0..corners as u32 {
            let before = self.prev(k);
            let (here, there) = (self.side[k as usize], self.side[before as usize]);
            let at = self.vert[k as usize];
            net.vert.extend([at, edge_point(here), v as u32 + self.face[k as usize], edge_point(there)]);
            net.side.extend([half(here, at), inner(k), inner(before), half(there, at)]);
        }
        for c in 0..net.vert.len() {
            let id = net.side[c] as usize;
            net.wings[id][usize::from(net.edges[id][0] != net.vert[c])] = c as u32;
        }
        net
    }

    /// The places that go with [`Net::refine`].
    pub fn refine_points(&self, p: &[P3]) -> Vec<P3> {
        let (v, f, e) = (self.points, self.faces(), self.edges.len());
        let mut out = vec![[0.0; 3]; v + f + e];
        for face in 0..f {
            let run = self.starts[face] as usize..self.starts[face + 1] as usize;
            out[v + face] = centroid(self.vert[run].iter().map(|&i| p[i as usize]));
        }
        let mut around = vec![[0.0; 3]; v];
        let mut count = vec![0u32; v];
        let mut crease = vec![[0.0; 3]; v];
        let mut sharp = vec![0u32; v];
        for (i, &[a, b]) in self.edges.iter().enumerate() {
            let (pa, pb) = (p[a as usize], p[b as usize]);
            let ends = add(pa, pb);
            out[v + f + i] = if self.sharp[i] {
                scale(ends, 0.5)
            } else {
                let [l, r] = self.wings[i].map(|k| out[v + self.face[k as usize] as usize]);
                scale(add(ends, add(l, r)), 0.25)
            };
            for (at, other) in [(a as usize, pb), (b as usize, pa)] {
                around[at] = add(around[at], other);
                count[at] += 1;
                if self.sharp[i] {
                    crease[at] = add(crease[at], other);
                    sharp[at] += 1;
                }
            }
        }
        let mut faces = vec![[0.0; 3]; v];
        for (k, &at) in self.vert.iter().enumerate() {
            faces[at as usize] = add(faces[at as usize], out[v + self.face[k] as usize]);
        }
        for i in 0..v {
            out[i] = if self.fixed[i] || count[i] == 0 {
                p[i]
            } else if sharp[i] == 2 {
                scale(add(scale(p[i], 6.0), crease[i]), 0.125)
            } else {
                // Q / n + 2 R / n + (n - 3) S / n, with R half the sum of S and each neighbor.
                let n = count[i] as f64;
                let q = scale(faces[i], 1.0 / (n * n));
                let r = scale(around[i], 1.0 / (n * n));
                add(add(q, r), scale(p[i], (n - 2.0) / n))
            };
        }
        out
    }

    /// Where each point ends up on the smooth surface. Only for a net of four sided faces.
    pub fn settle(&self, p: &[P3]) -> Vec<P3> {
        let mut near = vec![[0.0; 3]; self.points];
        let mut far = vec![[0.0; 3]; self.points];
        let mut count = vec![0u32; self.points];
        let mut crease = vec![[0.0; 3]; self.points];
        let mut sharp = vec![0u32; self.points];
        for (i, &[a, b]) in self.edges.iter().enumerate() {
            for (at, other) in [(a as usize, p[b as usize]), (b as usize, p[a as usize])] {
                near[at] = add(near[at], other);
                count[at] += 1;
                if self.sharp[i] {
                    crease[at] = add(crease[at], other);
                    sharp[at] += 1;
                }
            }
        }
        for k in 0..self.vert.len() {
            let across = (k & !3) | ((k + 2) & 3);
            let at = self.vert[k] as usize;
            far[at] = add(far[at], p[self.vert[across] as usize]);
        }
        (0..self.points)
            .map(|i| {
                if self.fixed[i] || count[i] == 0 {
                    p[i]
                } else if sharp[i] == 2 {
                    scale(add(scale(p[i], 4.0), crease[i]), 1.0 / 6.0)
                } else {
                    let n = count[i] as f64;
                    scale(add(add(scale(p[i], n * n), scale(near[i], 4.0)), far[i]), 1.0 / (n * (n + 5.0)))
                }
            })
            .collect()
    }
}
