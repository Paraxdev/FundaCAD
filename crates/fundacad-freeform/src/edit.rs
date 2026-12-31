use crate::cage::{key, sides, Cage, Problem};
use crate::net::Net;
use crate::surface::Smooth;
use crate::symmetry::Mirror;
use crate::vec3::*;
use std::collections::{HashMap, HashSet};
use std::fmt;

/// Why an edit did nothing. The cage is left as it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The selection holds nothing this edit works on.
    Unfit,
    /// Nothing would be left of the body.
    NothingLeft,
    /// The two faces have a different number of sides.
    UnlikeFaces,
    /// The result would touch itself or fold onto itself.
    Broken(Problem),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::Unfit => write!(f, "nothing selected that this works on"),
            Refusal::NothingLeft => write!(f, "nothing would be left of the body"),
            Refusal::UnlikeFaces => write!(f, "the two faces need the same number of sides"),
            Refusal::Broken(p) => write!(f, "{p}"),
        }
    }
}

impl std::error::Error for Refusal {}

impl From<Problem> for Refusal {
    fn from(p: Problem) -> Refusal {
        match p {
            Problem::Empty => Refusal::NothingLeft,
            p => Refusal::Broken(p),
        }
    }
}

type Done<T> = Result<T, Refusal>;

/// Where along the curve of an edge a cut may lie, closer to an end the two points would all but fall together.
const CUT: (f64, f64) = (0.02, 0.98);

impl Cage {
    /// Takes `next` over when it is sound. Says where each of its points went.
    pub(crate) fn accept(&mut self, mut next: Cage) -> Done<Vec<Option<u32>>> {
        let map = next.tidy();
        next.check()?;
        *self = next;
        Ok(map)
    }

    fn has_edge(&self, a: u32, b: u32) -> bool {
        self.faces.iter().any(|f| sides(f).any(|(x, y)| (x, y) == (a, b) || (y, x) == (a, b)))
    }

    pub(crate) fn split_creases(&mut self, cuts: &HashMap<[u32; 2], u32>) {
        self.creases = std::mem::take(&mut self.creases)
            .into_iter()
            .flat_map(|[a, b]| match cuts.get(&key(a, b)) {
                Some(&m) => vec![key(a, m), key(m, b)],
                None => vec![key(a, b)],
            })
            .collect();
    }

    pub fn face_normal(&self, face: usize) -> P3 {
        let f = &self.faces[face];
        let o = self.points[f[0] as usize];
        let sum = f[1..]
            .windows(2)
            .map(|w| cross(sub(self.points[w[0] as usize], o), sub(self.points[w[1] as usize], o)))
            .fold([0.0; 3], add);
        unit(sum)
    }

    fn face_center(&self, face: usize) -> P3 {
        centroid(self.faces[face].iter().map(|&v| self.points[v as usize]))
    }

    /// Moves points of the cage itself.
    pub fn move_points(&mut self, to: &[(u32, P3)], mirror: &Mirror) {
        for (v, p) in mirror.places(to) {
            self.points[v as usize] = p;
        }
    }

    /// Moves places on the surface, the cage follows.
    pub fn move_spots(&mut self, to: &[(u32, P3)], mirror: &Mirror) -> Done<()> {
        Ok(self.pass_through(&mirror.places(to))?)
    }

    /// Cuts a new line of points across the faces either side of an edge and on through the next ones, as far as four
    /// sided faces go. `t` runs from the first point of the edge to the second. The surface keeps its shape.
    pub fn insert_loop(&mut self, edge: [u32; 2], t: f64, mirror: &Mirror) -> Done<Vec<[u32; 2]>> {
        if !self.has_edge(edge[0], edge[1]) {
            return Err(Refusal::Unfit);
        }
        let t = t.clamp(CUT.0, CUT.1);
        let directed = self.directed();
        let mut cuts: HashMap<[u32; 2], f64> = HashMap::new();
        let mut through: HashMap<usize, [[u32; 2]; 2]> = HashMap::new();
        for seed in mirror.edges(&[edge]) {
            let mut cut = |[a, b]: [u32; 2]| {
                let fresh = !cuts.contains_key(&key(a, b));
                cuts.entry(key(a, b)).or_insert(if a < b { t } else { 1.0 - t });
                fresh
            };
            if !cut(seed) {
                continue;
            }
            for way in [seed, [seed[1], seed[0]]] {
                // `way` runs against the face it is about to enter when the second pass turns it round.
                let mut at = way;
                while let Some(&face) = directed.get(&(at[0], at[1])) {
                    let f = &self.faces[face];
                    if f.len() != 4 || through.contains_key(&face) {
                        break;
                    }
                    let i = f.iter().position(|&v| v == at[0]).unwrap_or(0);
                    let next = [f[(i + 3) % 4], f[(i + 2) % 4]];
                    through.insert(face, [key(at[0], at[1]), key(next[0], next[1])]);
                    let turned = way != seed;
                    if !cut(if turned { [next[1], next[0]] } else { next }) {
                        break;
                    }
                    at = next;
                }
            }
        }
        self.cut(cuts, through)
    }

    /// Puts a point in the middle of each edge, or a cross of four faces into each face.
    pub fn insert_points(&mut self, edges: &[[u32; 2]], faces: &[usize], mirror: &Mirror) -> Done<Vec<u32>> {
        let faces = mirror.faces(self, faces);
        let mut cuts: HashMap<[u32; 2], f64> =
            mirror.edges(edges).iter().filter(|e| self.has_edge(e[0], e[1])).map(|&[a, b]| (key(a, b), 0.5)).collect();
        for &f in &faces {
            let face = self.faces.get(f).ok_or(Refusal::Unfit)?;
            cuts.extend(sides(face).map(|(a, b)| (key(a, b), 0.5)));
        }
        if cuts.is_empty() {
            return Err(Refusal::Unfit);
        }
        let (mut next, new) = self.with_cuts(&cuts)?;
        let mut wanted = next.1;
        // The first round puts a point in the middle of each face right after the old points.
        let middles = if faces.is_empty() { Vec::new() } else { Smooth::new(self, 1)?.shape(&self.points).spots };
        for &f in &faces {
            let middle = next.0.points.len() as u32;
            next.0.points.push(self.face_center(f));
            let ring = std::mem::take(&mut next.0.faces[f]);
            let n = ring.len();
            let first = ring.iter().position(|v| (*v as usize) < self.points.len()).unwrap_or(0);
            let mut quads =
                (0..n / 2).map(|i| (0..3).map(|j| ring[(first + 2 * i + n - 1 + j) % n]).chain([middle]).collect());
            next.0.faces[f] = quads.next().unwrap_or_default();
            next.0.faces.extend(quads);
            wanted.push((middle, middles[self.points.len() + f]));
        }
        next.0.pass_through(&wanted)?;
        self.accept(next.0)?;
        Ok(new)
    }

    /// The cage with points on the cut edges, where the surface has to pass, and the new points.
    #[allow(clippy::type_complexity)]
    fn with_cuts(&self, cuts: &HashMap<[u32; 2], f64>) -> Done<((Cage, Vec<(u32, P3)>), Vec<u32>)> {
        // A place halfway or a quarter along is met by one or two rounds already.
        let met = |r: &usize| cuts.values().all(|t| (t * (1 << r) as f64).fract() == 0.0);
        let smooth = Smooth::new(self, (1..4).find(met).unwrap_or(4))?;
        let shape = smooth.shape(&self.points);
        let mut wanted: Vec<(u32, P3)> = (0..self.points.len()).map(|i| (i as u32, shape.spots[i])).collect();
        let mut next = self.clone();
        let mut ids = HashMap::new();
        let mut new = Vec::new();
        for (edge, curve) in self.edges().into_iter().zip(smooth.curves(&shape)) {
            let Some(&t) = cuts.get(&edge) else { continue };
            let id = next.points.len() as u32;
            next.points.push(mix(self.points[edge[0] as usize], self.points[edge[1] as usize], t));
            let x = t * (curve.len() - 1) as f64;
            let i = (x as usize).min(curve.len() - 2);
            wanted.push((id, mix(curve[i], curve[i + 1], x - i as f64)));
            ids.insert(edge, id);
            new.push(id);
        }
        next.split_creases(&ids);
        for face in &mut next.faces {
            let mut ring = Vec::with_capacity(face.len() + 2);
            for (a, b) in sides(face) {
                ring.push(a);
                ring.extend(ids.get(&key(a, b)));
            }
            *face = ring;
        }
        Ok(((next, wanted), new))
    }

    fn cut(&mut self, cuts: HashMap<[u32; 2], f64>, through: HashMap<usize, [[u32; 2]; 2]>) -> Done<Vec<[u32; 2]>> {
        let ((mut next, wanted), _) = self.with_cuts(&cuts)?;
        let mut lines = Vec::new();
        let mut order: Vec<_> = through.into_iter().collect();
        order.sort_unstable_by_key(|(f, _)| *f);
        for (f, [one, two]) in order {
            let ring = next.faces[f].clone();
            let n = ring.len();
            let between = |e: [u32; 2]| (0..n).find(|&i| key(ring[(i + n - 1) % n], ring[(i + 1) % n]) == e);
            let (Some(i), Some(j)) = (between(one), between(two)) else {
                continue;
            };
            let arc = |from: usize, to: usize| -> Vec<u32> {
                (0..=(to + n - from) % n).map(|s| ring[(from + s) % n]).collect()
            };
            next.faces[f] = arc(i, j);
            next.faces.push(arc(j, i));
            lines.push(key(ring[i], ring[j]));
        }
        next.pass_through(&wanted)?;
        self.accept(next)?;
        Ok(lines)
    }

    /// Splits the face two points share by an edge between them.
    pub fn join_points(&mut self, a: u32, b: u32, mirror: &Mirror) -> Done<Vec<[u32; 2]>> {
        let mut next = self.clone();
        let mut lines = Vec::new();
        for [a, b] in mirror.edges(&[[a, b]]) {
            let apart = |f: &Vec<u32>| {
                let i = f.iter().position(|&v| v == a)?;
                let j = f.iter().position(|&v| v == b)?;
                let gap = (j + f.len() - i) % f.len();
                (gap > 1 && gap + 1 < f.len()).then_some((i, gap))
            };
            let Some((f, (i, gap))) = next.faces.iter().enumerate().find_map(|(f, ring)| Some((f, apart(ring)?)))
            else {
                continue;
            };
            let ring = next.faces[f].clone();
            let n = ring.len();
            next.faces[f] = (0..=gap).map(|s| ring[(i + s) % n]).collect();
            next.faces.push((gap..=n).map(|s| ring[(i + s) % n]).collect());
            lines.push(key(a, b));
        }
        if lines.is_empty() {
            return Err(Refusal::Unfit);
        }
        self.accept(next)?;
        Ok(lines)
    }

    /// Lifts faces off the body and closes the gap with new ones all round. The faces keep their numbers.
    pub fn extrude(&mut self, faces: &[usize], distance: f64, mirror: &Mirror) -> Done<Vec<usize>> {
        let faces = self.known(faces, mirror)?;
        let picked: HashSet<usize> = faces.iter().copied().collect();
        let directed = self.directed();
        let mut lean: HashMap<u32, P3> = HashMap::new();
        for &f in &faces {
            let n = self.face_normal(f);
            for &v in &self.faces[f] {
                let at = lean.entry(v).or_default();
                *at = add(*at, n);
            }
        }
        let mut next = self.clone();
        let mut copy: HashMap<u32, u32> = HashMap::new();
        let mut order: Vec<_> = lean.into_iter().collect();
        order.sort_unstable_by_key(|(v, _)| *v);
        for (v, n) in order {
            copy.insert(v, next.points.len() as u32);
            next.points.push(add(self.points[v as usize], scale(unit(n), distance)));
        }
        for &f in &faces {
            for (a, b) in sides(&self.faces[f]) {
                if !directed.get(&(b, a)).is_some_and(|o| picked.contains(o)) {
                    next.faces.push(vec![a, b, copy[&b], copy[&a]]);
                }
            }
            for v in &mut next.faces[f] {
                *v = copy[v];
            }
        }
        let lifted: Vec<[u32; 2]> = self
            .creases
            .iter()
            .filter(|[a, b]| [(*a, *b), (*b, *a)].iter().all(|s| directed.get(s).is_some_and(|f| picked.contains(f))))
            .map(|[a, b]| [copy[a], copy[b]])
            .collect();
        next.creases.extend(lifted);
        self.accept(next)?;
        Ok(faces)
    }

    /// Draws a smaller copy of each face inside it. `share` of 0 leaves it as it is, 1 shrinks it to a point.
    pub fn inset(&mut self, faces: &[usize], share: f64, mirror: &Mirror) -> Done<Vec<usize>> {
        let faces = self.known(faces, mirror)?;
        let mut next = self.clone();
        for &f in &faces {
            let middle = self.face_center(f);
            let ring = &self.faces[f];
            let first = next.points.len() as u32;
            let n = ring.len() as u32;
            next.points.extend(ring.iter().map(|&v| mix(self.points[v as usize], middle, share.clamp(0.05, 0.95))));
            next.faces[f] = (first..first + n).collect();
            for (i, (a, b)) in sides(ring).enumerate() {
                let i = i as u32;
                next.faces.push(vec![a, b, first + (i + 1) % n, first + i]);
            }
        }
        self.accept(next)?;
        Ok(faces)
    }

    fn known(&self, faces: &[usize], mirror: &Mirror) -> Done<Vec<usize>> {
        if faces.is_empty() || faces.iter().any(|&f| f >= self.faces.len()) {
            return Err(Refusal::Unfit);
        }
        Ok(mirror.faces(self, faces))
    }

    /// Takes parts away. Faces leave the body open there, the faces beside an inner edge or round a point become one.
    /// On an open rim there is nothing to join, so the face at it goes.
    pub fn delete(&mut self, points: &[u32], edges: &[[u32; 2]], faces: &[usize], mirror: &Mirror) -> Done<()> {
        if faces.iter().any(|&f| f >= self.faces.len()) {
            return Err(Refusal::Unfit);
        }
        let mut gone: HashSet<usize> = mirror.faces(self, faces).into_iter().collect();
        let points: HashSet<u32> = mirror.points(points).into_iter().collect();
        let directed = self.directed();
        let beside = |[a, b]: [u32; 2]| [directed.get(&(a, b)), directed.get(&(b, a))];
        let mut inner = Vec::new();
        let mut spare = points.clone();
        for e in mirror.edges(edges) {
            match beside(e) {
                [Some(_), Some(_)] => {
                    inner.push(e);
                    spare.extend(e);
                }
                sides => gone.extend(sides.into_iter().flatten()),
            }
        }
        let mut rim = points.clone();
        for e in self.edges().into_iter().filter(|e| e.iter().any(|v| points.contains(v))) {
            if beside(e).iter().all(Option::is_some) {
                inner.push(e);
                rim.retain(|v| !e.contains(v));
            }
        }
        gone.extend((0..self.faces.len()).filter(|f| self.faces[*f].iter().any(|v| rim.contains(v))));
        inner.retain(|e| beside(*e).into_iter().flatten().all(|f| !gone.contains(f)));
        if gone.is_empty() && inner.is_empty() {
            return Err(Refusal::Unfit);
        }
        let mut next = self.clone();
        let mut i = 0;
        next.faces.retain(|_| {
            i += 1;
            !gone.contains(&(i - 1))
        });
        if !inner.is_empty() {
            next = next.dissolved(&inner, &spare)?;
        }
        self.accept(next).map(drop)
    }

    /// `spare` are the points that go when only two of their edges are left, a mere kink in one line.
    fn dissolved(&self, edges: &[[u32; 2]], spare: &HashSet<u32>) -> Done<Cage> {
        let directed = self.directed();
        let mut group: Vec<usize> = (0..self.faces.len()).collect();
        fn root(group: &mut [usize], mut i: usize) -> usize {
            while group[i] != i {
                group[i] = group[group[i]];
                i = group[i];
            }
            i
        }
        for &[a, b] in edges {
            if let (Some(&f), Some(&g)) = (directed.get(&(a, b)), directed.get(&(b, a))) {
                let (f, g) = (root(&mut group, f), root(&mut group, g));
                group[f.max(g)] = f.min(g);
            }
        }
        let mut members: HashMap<usize, Vec<usize>> = HashMap::new();
        for f in 0..self.faces.len() {
            let r = root(&mut group, f);
            members.entry(r).or_default().push(f);
        }
        let mut next = self.clone();
        next.faces.clear();
        for f in 0..self.faces.len() {
            let Some(all) = members.get(&f) else { continue };
            if all.len() == 1 {
                next.faces.push(self.faces[f].clone());
                continue;
            }
            let inside: HashSet<(u32, u32)> = all.iter().flat_map(|&f| sides(&self.faces[f])).collect();
            let onward: HashMap<u32, u32> =
                inside.iter().filter(|(a, b)| !inside.contains(&(*b, *a))).copied().collect();
            let start = *onward.keys().min().ok_or(Refusal::NothingLeft)?;
            let mut ring = vec![start];
            let mut at = onward[&start];
            while at != start && ring.len() <= onward.len() {
                ring.push(at);
                at = *onward.get(&at).ok_or(Refusal::Unfit)?;
            }
            let rim = inside.iter().filter(|(a, b)| !inside.contains(&(*b, *a))).count();
            if ring.len() != rim {
                return Err(Refusal::Unfit);
            }
            next.faces.push(ring);
        }
        let mut ways: HashMap<u32, usize> = HashMap::new();
        for e in next.edges() {
            for v in e {
                *ways.entry(v).or_default() += 1;
            }
        }
        for &v in spare {
            let holds = |f: &&Vec<u32>| f.contains(&v);
            if ways.get(&v) == Some(&2) && next.faces.iter().filter(holds).all(|f| f.len() > 3) {
                for f in &mut next.faces {
                    f.retain(|&x| x != v);
                }
            }
        }
        Ok(next)
    }

    /// Closes the opening an open edge belongs to. Says which faces are new.
    pub fn fill_hole(&mut self, edge: [u32; 2], mirror: &Mirror) -> Done<Vec<usize>> {
        let directed = self.directed();
        let onward: HashMap<u32, u32> =
            directed.keys().filter(|(a, b)| !directed.contains_key(&(*b, *a))).map(|&(a, b)| (b, a)).collect();
        let mut rings: Vec<Vec<u32>> = Vec::new();
        for [a, b] in mirror.edges(&[edge]) {
            let start = if onward.get(&a) == Some(&b) {
                a
            } else if onward.get(&b) == Some(&a) {
                b
            } else {
                return Err(Refusal::Unfit);
            };
            if rings.iter().any(|r| r.contains(&start)) {
                continue;
            }
            let mut ring = vec![start];
            let mut at = onward[&start];
            while at != start {
                ring.push(at);
                at = *onward.get(&at).ok_or(Refusal::Unfit)?;
            }
            rings.push(ring);
        }
        let mut next = self.clone();
        for ring in &rings {
            next.close_ring(ring);
        }
        if !mirror.fits(&next) {
            // Across a plane the four sided faces may sit lopsided, one large face never does.
            next.clone_from(self);
            next.faces.extend(rings);
        }
        let new = self.faces.len()..next.faces.len();
        self.accept(next)?;
        Ok(new.collect())
    }

    /// Faces over a ring, seen counterclockwise from outside: four sided ones round a middle point where that works out.
    pub(crate) fn close_ring(&mut self, ring: &[u32]) {
        let n = ring.len();
        if n < 6 || n % 2 == 1 {
            self.faces.push(ring.to_vec());
            return;
        }
        let middle = self.points.len() as u32;
        self.points.push(centroid(ring.iter().map(|&v| self.points[v as usize])));
        for i in (0..n).step_by(2) {
            self.faces.push(vec![ring[i], ring[i + 1], ring[(i + 2) % n], middle]);
        }
    }

    /// Opens a tunnel, or builds an arm, between two faces with the same number of sides.
    pub fn bridge(&mut self, one: usize, two: usize, mirror: &Mirror) -> Done<()> {
        if one.max(two) >= self.faces.len() {
            return Err(Refusal::Unfit);
        }
        let mut next = self.clone();
        let mut gone = HashSet::new();
        for [one, two] in mirror.face_pairs(self, [one, two]) {
            if !gone.insert(one) || !gone.insert(two) {
                return Err(Refusal::Unfit);
            }
            let (a, b) = (&self.faces[one], &self.faces[two]);
            if a.iter().any(|v| b.contains(v)) {
                return Err(Refusal::Unfit);
            }
            let n = a.len();
            if n != b.len() {
                return Err(Refusal::UnlikeFaces);
            }
            let facing = |s: usize, i: usize| b[(s + n - i) % n];
            let reach = |s: usize| {
                (0..n).map(|i| distance(self.points[a[i] as usize], self.points[facing(s, i) as usize])).sum::<f64>()
            };
            let s = (0..n).min_by(|x, y| reach(*x).total_cmp(&reach(*y))).unwrap_or(0);
            next.faces.extend((0..n).map(|i| {
                let j = (i + 1) % n;
                vec![a[i], a[j], facing(s, j), facing(s, i)]
            }));
        }
        let mut i = 0;
        next.faces.retain(|_| {
            i += 1;
            !gone.contains(&(i - 1))
        });
        self.accept(next).map(drop)
    }

    /// Makes one point of several, faces that lose too many points for it go.
    pub fn weld(&mut self, points: &[u32], mirror: &Mirror) -> Done<()> {
        let next = self.merged(mirror.groups(points), mirror)?;
        self.accept(next).map(drop)
    }

    /// Closes the seam between two open edges.
    pub fn weld_edges(&mut self, one: [u32; 2], two: [u32; 2], mirror: &Mirror) -> Done<()> {
        let directed = self.directed();
        let open = |[a, b]: [u32; 2]| match (directed.contains_key(&(a, b)), directed.contains_key(&(b, a))) {
            (true, false) => Some([a, b]),
            (false, true) => Some([b, a]),
            _ => None,
        };
        let ([a, b], [c, d]) = (open(one).ok_or(Refusal::Unfit)?, open(two).ok_or(Refusal::Unfit)?);
        let groups = [mirror.groups(&[a, d]), mirror.groups(&[b, c])].concat();
        let next = self.merged(groups, mirror)?;
        self.accept(next).map(drop)
    }

    /// Each group becomes one point in its middle, groups that share a point count as one.
    fn merged(&self, groups: Vec<Vec<u32>>, mirror: &Mirror) -> Done<Cage> {
        let mut whole: Vec<HashSet<u32>> = Vec::new();
        for g in groups {
            let mut g: HashSet<u32> = g.into_iter().collect();
            whole.retain(|w| {
                let apart = w.is_disjoint(&g);
                if !apart {
                    g.extend(w);
                }
                apart
            });
            whole.push(g);
        }
        let mut next = self.clone();
        let mut to: HashMap<u32, u32> = HashMap::new();
        for g in whole.iter().filter(|g| g.len() > 1) {
            let mut all: Vec<u32> = g.iter().copied().collect();
            all.sort_unstable();
            let middle = centroid(all.iter().map(|&v| self.points[v as usize]));
            next.points[all[0] as usize] = mirror.centered(g, middle);
            to.extend(all.iter().map(|v| (*v, all[0])));
        }
        if to.is_empty() {
            return Err(Refusal::Unfit);
        }
        next.rename(|v| to.get(&v).copied().unwrap_or(v));
        Ok(next)
    }

    fn rename(&mut self, to: impl Fn(u32) -> u32) {
        for f in &mut self.faces {
            for v in f.iter_mut() {
                *v = to(*v);
            }
            f.dedup();
            while f.len() > 1 && f[0] == f[f.len() - 1] {
                f.pop();
            }
        }
        self.faces.retain(|f| f.len() > 2);
        for e in &mut self.creases {
            *e = e.map(&to);
        }
        self.creases.retain(|e| e[0] != e[1]);
    }

    /// Cuts the surface open along edges.
    pub fn unweld(&mut self, edges: &[[u32; 2]], mirror: &Mirror) -> Done<()> {
        let net = Net::new(self)?;
        let cut: HashSet<[u32; 2]> = mirror.edges(edges).iter().map(|e| key(e[0], e[1])).collect();
        let wall = |k: u32| cut.contains(&net.edges[net.side[k as usize] as usize]);
        let mut next = self.clone();
        let mut home: Vec<Option<u32>> = vec![None; net.vert.len()];
        let mut taken = vec![false; net.points];
        for k in 0..net.vert.len() as u32 {
            if home[k as usize].is_some() {
                continue;
            }
            let v = net.vert[k as usize];
            let id = if std::mem::replace(&mut taken[v as usize], true) {
                next.points.push(self.points[v as usize]);
                next.points.len() as u32 - 1
            } else {
                v
            };
            let mut open = vec![k];
            while let Some(c) = open.pop() {
                if home[c as usize].replace(id).is_some() {
                    continue;
                }
                let before = net.prev(c);
                let ways = [
                    (!wall(before)).then(|| net.across(before)).flatten(),
                    (!wall(c)).then(|| net.across(c).map(|o| net.next(o))).flatten(),
                ];
                open.extend(ways.into_iter().flatten().filter(|&n| home[n as usize].is_none()));
            }
        }
        if next.points.len() == self.points.len() {
            return Err(Refusal::Unfit);
        }
        for (k, id) in home.into_iter().enumerate() {
            let f = net.face[k] as usize;
            next.faces[f][k - net.starts[f] as usize] = id.unwrap_or(net.vert[k]);
        }
        self.accept(next).map(drop)
    }

    pub fn set_creases(&mut self, edges: &[[u32; 2]], on: bool, mirror: &Mirror) -> Done<()> {
        let picked: Vec<[u32; 2]> =
            mirror.edges(edges).iter().filter(|e| self.has_edge(e[0], e[1])).map(|e| key(e[0], e[1])).collect();
        if picked.is_empty() {
            return Err(Refusal::Unfit);
        }
        self.creases.retain(|e| !picked.contains(&key(e[0], e[1])));
        if on {
            self.creases.extend(picked);
        }
        Ok(())
    }

    /// Four faces for each one, on exactly the same surface.
    pub fn refine(&mut self) -> Done<()> {
        let net = Net::new(self)?;
        let finer = net.refine();
        let next = Cage {
            points: net.refine_points(&self.points),
            faces: finer.vert.chunks(4).map(<[u32]>::to_vec).collect(),
            creases: finer
                .edges
                .iter()
                .zip(&finer.sharp)
                .zip(&finer.wings)
                .filter(|((_, sharp), w)| **sharp && !w.contains(&crate::net::NONE))
                .map(|((e, _), _)| key(e[0], e[1]))
                .collect(),
        };
        self.accept(next).map(drop)
    }

    /// Gives an open surface a back at this distance and walls all round.
    pub fn thicken(&mut self, thickness: f64) -> Done<()> {
        if self.is_closed() || thickness == 0.0 || !thickness.is_finite() {
            return Err(Refusal::Unfit);
        }
        self.check()?;
        let n = self.points.len() as u32;
        let mut lean = vec![[0.0; 3]; n as usize];
        for (f, ring) in self.faces.iter().enumerate() {
            let normal = self.face_normal(f);
            for &v in ring {
                lean[v as usize] = add(lean[v as usize], normal);
            }
        }
        let directed = self.directed();
        let mut next = self.clone();
        next.points.extend(self.points.iter().zip(&lean).map(|(p, l)| sub(*p, scale(unit(*l), thickness))));
        next.faces.extend(self.faces.iter().map(|f| f.iter().rev().map(|v| v + n).collect::<Vec<u32>>()));
        for f in &self.faces {
            for (a, b) in sides(f).filter(|(a, b)| !directed.contains_key(&(*b, *a))) {
                next.faces.push(vec![b, a, a + n, b + n]);
            }
        }
        next.creases.extend(self.creases.iter().map(|[a, b]| [a + n, b + n]));
        if thickness < 0.0 {
            next.flip();
        }
        self.accept(next).map(drop)
    }
}
