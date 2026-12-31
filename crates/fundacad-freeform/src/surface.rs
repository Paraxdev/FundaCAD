use crate::cage::{Cage, Problem};
use crate::net::Net;
use crate::vec3::*;

/// The smooth surface of one cage at one fineness. Building it is the slow part, a drag only asks for new shapes.
#[derive(Clone, Debug)]
pub struct Smooth {
    pub(crate) nets: Vec<Net>,
    slots: Slots,
}

/// Places on the smooth surface, at every point of the finest net.
#[derive(Clone, Debug, Default)]
pub struct Shape {
    pub spots: Vec<P3>,
}

/// Triangles to draw or to pick from. `faces` names the cage face of each.
#[derive(Clone, Debug, Default)]
pub struct Skin {
    pub positions: Vec<P3>,
    pub normals: Vec<P3>,
    pub triangles: Vec<[u32; 3]>,
    pub faces: Vec<u32>,
}

/// A point on a sharp edge is drawn once for each side of it, so light breaks there.
#[derive(Clone, Debug, Default)]
struct Slots {
    of_corner: Vec<u32>,
    vert: Vec<u32>,
    face: Vec<u32>,
}

/// The nets from the cage down to the wanted fineness, a cage with other than four sided faces takes one round more.
pub(crate) fn chain(cage: &Cage, rounds: usize) -> Result<Vec<Net>, Problem> {
    let first = Net::new(cage)?;
    let extra = usize::from(!first.all_quads());
    let mut nets = vec![first];
    for _ in 0..rounds + extra {
        let next = nets[nets.len() - 1].refine();
        nets.push(next);
    }
    Ok(nets)
}

pub(crate) fn walk(nets: &[Net], points: &[P3]) -> Vec<P3> {
    let mut at = points.to_vec();
    for net in &nets[..nets.len() - 1] {
        at = net.refine_points(&at);
    }
    at
}

impl Smooth {
    pub fn new(cage: &Cage, rounds: usize) -> Result<Smooth, Problem> {
        let nets = chain(cage, rounds)?;
        let slots = Slots::new(&nets);
        Ok(Smooth { nets, slots })
    }

    /// `points` are the points of the cage this was made from, in any place.
    pub fn shape(&self, points: &[P3]) -> Shape {
        let last = &self.nets[self.nets.len() - 1];
        Shape { spots: last.settle(&walk(&self.nets, points)) }
    }

    pub fn skin(&self, shape: &Shape) -> Skin {
        let net = &self.nets[self.nets.len() - 1];
        let p = &shape.spots;
        let mut skin = Skin {
            positions: self.slots.vert.iter().map(|&v| p[v as usize]).collect(),
            normals: vec![[0.0; 3]; self.slots.vert.len()],
            triangles: Vec::with_capacity(2 * net.faces()),
            faces: Vec::with_capacity(2 * net.faces()),
        };
        for f in 0..net.faces() {
            let q: [P3; 4] = std::array::from_fn(|i| p[net.vert[4 * f + i] as usize]);
            let s: [u32; 4] = std::array::from_fn(|i| self.slots.of_corner[4 * f + i]);
            for i in 0..4 {
                let n = cross(sub(q[(i + 1) % 4], q[i]), sub(q[(i + 3) % 4], q[i]));
                let at = &mut skin.normals[s[i] as usize];
                *at = add(*at, n);
            }
            let folds = |a: usize| distance(q[a], q[(a + 2) % 4]);
            let turn = usize::from(folds(1) < folds(0));
            for [a, b, c] in [[0, 1, 2], [0, 2, 3]] {
                skin.triangles.push([s[(a + turn) % 4], s[(b + turn) % 4], s[(c + turn) % 4]]);
                skin.faces.push(self.slots.face[f]);
            }
        }
        for n in &mut skin.normals {
            *n = unit(*n);
        }
        skin
    }

    /// Where each edge of the cage lies on the surface, in the order of [`Cage::edges`].
    pub fn curves(&self, shape: &Shape) -> Vec<Vec<P3>> {
        (0..self.nets[0].edges.len() as u32)
            .map(|e| {
                let [a, b] = self.nets[0].edges[e as usize];
                let mut ids = vec![a];
                self.trace(0, e, false, &mut ids);
                debug_assert_eq!(ids.last(), Some(&b));
                ids.into_iter().map(|v| shape.spots[v as usize]).collect()
            })
            .collect()
    }

    fn trace(&self, level: usize, edge: u32, backward: bool, out: &mut Vec<u32>) {
        let net = &self.nets[level];
        if level + 1 == self.nets.len() {
            out.push(net.edges[edge as usize][usize::from(!backward)]);
            return;
        }
        let (first, second) = if backward { (1, 0) } else { (0, 1) };
        // Each half runs from the old point to the new middle.
        self.trace(level + 1, 2 * edge + first, false, out);
        self.trace(level + 1, 2 * edge + second, true, out);
    }
}

impl Cage {
    /// Where each point of the cage lies on the smooth surface.
    pub fn spots(&self) -> Result<Vec<P3>, Problem> {
        Ok(Smooth::new(self, 0)?.shape(&self.points).spots[..self.points.len()].to_vec())
    }
}

impl Slots {
    fn new(nets: &[Net]) -> Slots {
        let net = &nets[nets.len() - 1];
        let mut face: Vec<u32> = (0..nets[0].faces() as u32).collect();
        for coarse in &nets[..nets.len() - 1] {
            face = coarse.face.iter().map(|&f| face[f as usize]).collect();
        }
        const OPEN: u32 = u32::MAX;
        let mut of_corner = vec![OPEN; net.vert.len()];
        let mut vert = Vec::with_capacity(net.points);
        let sharp = net.sharp_counts();
        let mut single = vec![OPEN; net.points];
        for k in 0..net.vert.len() {
            let v = net.vert[k] as usize;
            if sharp[v] < 2 {
                if single[v] == OPEN {
                    single[v] = vert.len() as u32;
                    vert.push(v as u32);
                }
                of_corner[k] = single[v];
            } else if of_corner[k] == OPEN {
                let slot = vert.len() as u32;
                vert.push(v as u32);
                net.sector(k as u32, |c| of_corner[c as usize] = slot);
            }
        }
        Slots { of_corner, vert, face }
    }
}

impl Net {
    /// Every corner at the point of `k` that can be reached without crossing a sharp edge.
    fn sector(&self, k: u32, mut each: impl FnMut(u32)) {
        each(k);
        let mut c = k;
        while !self.sharp[self.side[self.prev(c) as usize] as usize] {
            match self.across(self.prev(c)) {
                Some(n) if n != k => c = n,
                _ => break,
            }
            each(c);
        }
        c = k;
        while !self.sharp[self.side[c as usize] as usize] {
            match self.across(c).map(|o| self.next(o)) {
                Some(n) if n != k => c = n,
                _ => break,
            }
            each(c);
        }
    }
}
