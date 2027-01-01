use crate::vec3::*;
use std::collections::{HashMap, HashSet};
use std::fmt;

/// Faces run counterclockwise seen from outside. An open edge is always sharp, so `creases` only names inner ones.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cage {
    pub points: Vec<P3>,
    pub faces: Vec<Vec<u32>>,
    pub creases: Vec<[u32; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    Empty,
    /// A face names a point that is not there.
    MissingPoint {
        face: usize,
    },
    /// A face with fewer than three points or one point twice.
    BrokenFace {
        face: usize,
    },
    NotFinite {
        point: usize,
    },
    /// More than two faces meet at one edge, or two run the same way round.
    CrowdedEdge {
        edge: [u32; 2],
    },
    /// Two parts of the body touch in nothing but this point.
    PinchedPoint {
        point: usize,
    },
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::Empty => write!(f, "the freeform body has no faces"),
            Problem::MissingPoint { face } => write!(f, "face {face} names a point that does not exist"),
            Problem::BrokenFace { face } => write!(f, "face {face} needs at least three different points"),
            Problem::NotFinite { point } => write!(f, "point {point} is not a number"),
            Problem::CrowdedEdge { edge: [a, b] } => write!(
                f,
                "the edge from point {a} to point {b} has more than two faces, or two that face opposite ways"
            ),
            Problem::PinchedPoint { point } => write!(f, "two parts of the body touch only at point {point}"),
        }
    }
}

impl std::error::Error for Problem {}

pub(crate) fn key(a: u32, b: u32) -> [u32; 2] {
    if a < b {
        [a, b]
    } else {
        [b, a]
    }
}

pub(crate) fn sides(face: &[u32]) -> impl Iterator<Item = (u32, u32)> + '_ {
    (0..face.len()).map(|i| (face[i], face[(i + 1) % face.len()]))
}

impl Cage {
    pub fn check(&self) -> Result<(), Problem> {
        if self.faces.is_empty() {
            return Err(Problem::Empty);
        }
        if let Some(point) = self.points.iter().position(|p| p.iter().any(|x| !x.is_finite())) {
            return Err(Problem::NotFinite { point });
        }
        let mut directed = HashSet::new();
        for (i, face) in self.faces.iter().enumerate() {
            if face.iter().any(|&v| v as usize >= self.points.len()) {
                return Err(Problem::MissingPoint { face: i });
            }
            if face.len() < 3 || face.iter().collect::<HashSet<_>>().len() != face.len() {
                return Err(Problem::BrokenFace { face: i });
            }
            for (a, b) in sides(face) {
                if !directed.insert((a, b)) {
                    return Err(Problem::CrowdedEdge { edge: key(a, b) });
                }
            }
        }
        self.check_pinches()
    }

    fn check_pinches(&self) -> Result<(), Problem> {
        // Per point the way from one neighbor to the next across each face, one chain or one ring when it is sound.
        let mut onward: Vec<Vec<(u32, u32)>> = vec![Vec::new(); self.points.len()];
        for face in &self.faces {
            let n = face.len();
            for i in 0..n {
                onward[face[i] as usize].push((face[(i + 1) % n], face[(i + n - 1) % n]));
            }
        }
        for (point, links) in onward.iter().enumerate() {
            let Some(&first) = links.first() else { continue };
            let from: HashMap<u32, u32> = links.iter().copied().collect();
            let back: HashMap<u32, u32> = links.iter().map(|&(a, b)| (b, a)).collect();
            let mut seen = 1;
            let mut at = first.1;
            while at != first.0 {
                let Some(&next) = from.get(&at) else { break };
                seen += 1;
                at = next;
            }
            if at != first.0 {
                at = first.0;
                while let Some(&before) = back.get(&at) {
                    seen += 1;
                    at = before;
                }
            }
            if seen != links.len() {
                return Err(Problem::PinchedPoint { point });
            }
        }
        Ok(())
    }

    /// Every edge once, the smaller point first, in the order the faces name them.
    pub fn edges(&self) -> Vec<[u32; 2]> {
        let mut seen = HashSet::new();
        self.faces.iter().flat_map(|f| sides(f)).map(|(a, b)| key(a, b)).filter(|&e| seen.insert(e)).collect()
    }

    pub(crate) fn directed(&self) -> HashMap<(u32, u32), usize> {
        let mut out = HashMap::new();
        for (i, face) in self.faces.iter().enumerate() {
            out.extend(sides(face).map(|s| (s, i)));
        }
        out
    }

    pub fn open_edges(&self) -> Vec<[u32; 2]> {
        let directed = self.directed();
        self.edges()
            .into_iter()
            .filter(|&[a, b]| !(directed.contains_key(&(a, b)) && directed.contains_key(&(b, a))))
            .collect()
    }

    pub fn is_closed(&self) -> bool {
        !self.faces.is_empty() && self.open_edges().is_empty()
    }

    pub fn is_crease(&self, a: u32, b: u32) -> bool {
        self.creases.iter().any(|&[x, y]| key(x, y) == key(a, b))
    }

    /// Of the cage itself, negative when its faces look inward.
    pub fn volume(&self) -> f64 {
        let mut six = 0.0;
        for face in &self.faces {
            let o = self.points[face[0] as usize];
            for w in face[1..].windows(2) {
                six += dot(o, cross(self.points[w[0] as usize], self.points[w[1] as usize]));
            }
        }
        six / 6.0
    }

    /// The parts that share no point, each a cage of its own.
    pub fn pieces(&self) -> Vec<Cage> {
        fn root(of: &mut [usize], mut i: usize) -> usize {
            while of[i] != i {
                of[i] = of[of[i]];
                i = of[i];
            }
            i
        }
        let mut of: Vec<usize> = (0..self.points.len()).collect();
        for face in &self.faces {
            let a = root(&mut of, face[0] as usize);
            for &v in &face[1..] {
                let b = root(&mut of, v as usize);
                of[b] = a;
            }
        }
        let mut out: Vec<Cage> = Vec::new();
        let mut piece = vec![usize::MAX; self.points.len()];
        for face in &self.faces {
            let r = root(&mut of, face[0] as usize);
            if piece[r] == usize::MAX {
                piece[r] = out.len();
                out.push(Cage::default());
            }
            for &v in face {
                piece[v as usize] = piece[r];
            }
        }
        let mut own = vec![0; self.points.len()];
        for (i, &at) in piece.iter().enumerate().filter(|(_, at)| **at != usize::MAX) {
            own[i] = out[at].points.len() as u32;
            out[at].points.push(self.points[i]);
        }
        for face in &self.faces {
            out[piece[face[0] as usize]].faces.push(face.iter().map(|&v| own[v as usize]).collect());
        }
        for &[a, b] in &self.creases {
            let at = |v: u32| piece.get(v as usize).copied().unwrap_or(usize::MAX);
            if at(a) == at(b) && at(a) != usize::MAX {
                out[at(a)].creases.push([own[a as usize], own[b as usize]]);
            }
        }
        for piece in &mut out {
            piece.tidy();
        }
        out
    }

    pub fn flip(&mut self) {
        for face in &mut self.faces {
            face.reverse();
        }
    }

    /// Drops points no face uses and creases that are no edge any more. Says where each old point went.
    pub fn tidy(&mut self) -> Vec<Option<u32>> {
        let mut used = vec![false; self.points.len()];
        for &v in self.faces.iter().flatten() {
            used[v as usize] = true;
        }
        let mut map = vec![None; self.points.len()];
        let mut kept = Vec::with_capacity(self.points.len());
        for (i, p) in self.points.iter().enumerate() {
            if used[i] {
                map[i] = Some(kept.len() as u32);
                kept.push(*p);
            }
        }
        self.points = kept;
        for v in self.faces.iter_mut().flatten() {
            *v = map[*v as usize].unwrap_or(0);
        }
        let edges: HashSet<[u32; 2]> = self.edges().into_iter().collect();
        let mut seen = HashSet::new();
        self.creases = std::mem::take(&mut self.creases)
            .into_iter()
            .filter_map(|[a, b]| {
                let at = |v: u32| map.get(v as usize).copied().flatten();
                Some(key(at(a)?, at(b)?))
            })
            .filter(|e| edges.contains(e) && seen.insert(*e))
            .collect();
        map
    }

    pub fn map_points(&mut self, f: impl Fn(P3) -> P3) {
        for p in &mut self.points {
            *p = f(*p);
        }
    }
}
