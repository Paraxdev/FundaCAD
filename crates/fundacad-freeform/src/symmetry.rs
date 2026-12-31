use crate::cage::{key, sides, Cage};
use crate::edit::Refusal;
use crate::vec3::*;
use std::collections::{HashMap, HashSet};

/// Which point stands opposite which across the planes through the origin that a cage is symmetric about.
#[derive(Clone, Debug, Default)]
pub struct Mirror {
    planes: Vec<(usize, Vec<u32>)>,
}

impl Mirror {
    pub const NONE: Mirror = Mirror { planes: Vec::new() };

    /// None when the cage does not match its own mirror image. `axes` are the directions that turn round, 0 for X.
    pub fn new(cage: &Cage, axes: &[usize]) -> Option<Mirror> {
        let size = cage.points.iter().map(|p| length(*p)).fold(0.0, f64::max);
        let cell = (size * 1e-6).max(1e-9);
        let place = |p: P3| p.map(|x| (x / cell / 4.0).round() as i64);
        let mut at: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
        for (i, p) in cage.points.iter().enumerate() {
            at.entry(place(*p)).or_default().push(i as u32);
        }
        let faces: HashSet<Vec<u32>> = cage.faces.iter().map(|f| sorted(f.clone())).collect();
        let mut planes = Vec::new();
        for &axis in axes {
            let mut map = Vec::with_capacity(cage.points.len());
            for &p in &cage.points {
                let q = turned(p, axis);
                let c = place(q);
                let mut best = None;
                for n in 0..27 {
                    let near = [c[0] + n % 3 - 1, c[1] + n / 3 % 3 - 1, c[2] + n / 9 - 1];
                    for &i in at.get(&near).into_iter().flatten() {
                        let d = distance(cage.points[i as usize], q);
                        if d <= 4.0 * cell && best.is_none_or(|(_, b)| d < b) {
                            best = Some((i, d));
                        }
                    }
                }
                map.push(best?.0);
            }
            let matches =
                cage.faces.iter().all(|f| faces.contains(&sorted(f.iter().map(|&v| map[v as usize]).collect())));
            if !matches || (0..map.len()).any(|i| map[map[i] as usize] as usize != i) {
                return None;
            }
            planes.push((axis, map));
        }
        Some(Mirror { planes })
    }

    pub fn is_none(&self) -> bool {
        self.planes.is_empty()
    }

    /// The points themselves and all their mirror images.
    pub fn points(&self, of: &[u32]) -> Vec<u32> {
        self.images(of.iter().map(|&v| [v]).collect()).into_iter().map(|[v]| v).collect()
    }

    pub fn edges(&self, of: &[[u32; 2]]) -> Vec<[u32; 2]> {
        let mut seen = HashSet::new();
        self.images(of.to_vec()).into_iter().filter(|&[a, b]| seen.insert(key(a, b))).collect()
    }

    pub fn faces(&self, cage: &Cage, of: &[usize]) -> Vec<usize> {
        let mut seen = HashSet::new();
        let mut out: Vec<usize> = of.iter().copied().filter(|f| seen.insert(*f)).collect();
        if self.is_none() {
            return out;
        }
        let known = by_points(cage);
        for (_, map) in &self.planes {
            for i in 0..out.len() {
                if let Some(f) = image(cage, &known, map, out[i]).filter(|f| seen.insert(*f)) {
                    out.push(f);
                }
            }
        }
        out
    }

    /// Two faces and the pairs of their images, a pair that is its own image only once.
    pub(crate) fn face_pairs(&self, cage: &Cage, of: [usize; 2]) -> Vec<[usize; 2]> {
        let mut out = vec![of];
        let known = by_points(cage);
        for (_, map) in &self.planes {
            for i in 0..out.len() {
                let [Some(a), Some(b)] = out[i].map(|f| image(cage, &known, map, f)) else { continue };
                if !out.contains(&[a, b]) && !out.contains(&[b, a]) {
                    out.push([a, b]);
                }
            }
        }
        out
    }

    /// The points together, and each image of all of them.
    pub(crate) fn groups(&self, of: &[u32]) -> Vec<Vec<u32>> {
        let mut out = vec![of.to_vec()];
        for (_, map) in &self.planes {
            for i in 0..out.len() {
                out.push(out[i].iter().map(|v| map[*v as usize]).collect());
            }
        }
        out
    }

    /// `p`, on every plane that `group` lies evenly across.
    pub(crate) fn centered(&self, group: &HashSet<u32>, mut p: P3) -> P3 {
        for (axis, map) in &self.planes {
            if group.iter().all(|v| group.contains(&map[*v as usize])) {
                p[*axis] = 0.0;
            }
        }
        p
    }

    /// Whether `cage` is symmetric about the same planes.
    pub(crate) fn fits(&self, cage: &Cage) -> bool {
        let axes: Vec<usize> = self.planes.iter().map(|(a, _)| *a).collect();
        Mirror::new(cage, &axes).is_some()
    }

    fn images<const N: usize>(&self, of: Vec<[u32; N]>) -> Vec<[u32; N]> {
        let mut seen: HashSet<[u32; N]> = HashSet::new();
        let mut out: Vec<[u32; N]> = of.into_iter().filter(|x| seen.insert(*x)).collect();
        for (_, map) in &self.planes {
            for i in 0..out.len() {
                let image = out[i].map(|v| map[v as usize]);
                if seen.insert(image) {
                    out.push(image);
                }
            }
        }
        out
    }

    /// Adds the mirrored half of a move. A point on a plane stays on it, and what was asked for first wins.
    pub fn places(&self, of: &[(u32, P3)]) -> Vec<(u32, P3)> {
        let mut seen = HashSet::new();
        let mut out: Vec<(u32, P3)> = of.iter().copied().filter(|(v, _)| seen.insert(*v)).collect();
        for (axis, map) in &self.planes {
            for i in 0..out.len() {
                let (v, p) = out[i];
                let image = map[v as usize];
                if image == v {
                    out[i].1[*axis] = 0.0;
                } else if seen.insert(image) {
                    out.push((image, turned(p, *axis)));
                }
            }
        }
        out
    }
}

fn sorted(mut f: Vec<u32>) -> Vec<u32> {
    f.sort_unstable();
    f
}

fn by_points(cage: &Cage) -> HashMap<Vec<u32>, usize> {
    cage.faces.iter().enumerate().map(|(i, f)| (sorted(f.clone()), i)).collect()
}

fn image(cage: &Cage, known: &HashMap<Vec<u32>, usize>, map: &[u32], face: usize) -> Option<usize> {
    known.get(&sorted(cage.faces[face].iter().map(|&v| map[v as usize]).collect())).copied()
}

fn turned(mut p: P3, axis: usize) -> P3 {
    p[axis] = -p[axis];
    p
}

impl Cage {
    /// Keeps the half on the positive side of the plane and makes the other half its mirror image.
    pub fn make_symmetric(&mut self, axis: usize) -> Result<(), Refusal> {
        let mut out = self.clone();
        let size = out.points.iter().map(|p| length(*p)).fold(0.0, f64::max);
        for p in &mut out.points {
            if p[axis].abs() <= size * 1e-6 {
                p[axis] = 0.0;
            }
        }
        let mut cuts: HashMap<[u32; 2], u32> = HashMap::new();
        for [a, b] in out.edges() {
            let (x, y) = (out.points[a as usize][axis], out.points[b as usize][axis]);
            if x * y < 0.0 {
                let mut p = mix(out.points[a as usize], out.points[b as usize], x / (x - y));
                p[axis] = 0.0;
                cuts.insert([a, b], out.points.len() as u32);
                out.points.push(p);
            }
        }
        out.split_creases(&cuts);
        let on = |v: u32, points: &[P3]| points[v as usize][axis];
        let mut kept = Vec::new();
        for face in std::mem::take(&mut out.faces) {
            let mut ring = Vec::with_capacity(face.len() + 2);
            for (a, b) in sides(&face) {
                ring.push(a);
                ring.extend(cuts.get(&key(a, b)));
            }
            ring.retain(|&v| on(v, &out.points) >= 0.0);
            if ring.len() >= 3 && ring.iter().any(|&v| on(v, &out.points) > 0.0) {
                kept.push(ring);
            }
        }
        if kept.is_empty() {
            return Err(Refusal::NothingLeft);
        }
        let mut image: HashMap<u32, u32> = HashMap::new();
        for &v in kept.iter().flatten() {
            image.entry(v).or_insert_with(|| {
                let p = out.points[v as usize];
                if p[axis] == 0.0 {
                    return v;
                }
                out.points.push(turned(p, axis));
                out.points.len() as u32 - 1
            });
        }
        let other: Vec<Vec<u32>> = kept.iter().map(|f| f.iter().rev().map(|v| image[v]).collect()).collect();
        let creases: Vec<[u32; 2]> =
            out.creases.iter().filter_map(|[a, b]| Some([*image.get(a)?, *image.get(b)?])).collect();
        out.creases.extend(creases);
        out.faces = kept;
        out.faces.extend(other);
        self.accept(out)?;
        Ok(())
    }
}
