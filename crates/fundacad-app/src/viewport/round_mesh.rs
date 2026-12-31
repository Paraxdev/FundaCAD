//! The mesh of a round or chamfer on straight edges between flat faces, made here while a drag waits for the engine.
//! The body is taken once with its edges sharp, a round already there turned back, and every size is cut from that.

#[cfg(test)]
#[path = "round_mesh_tests.rs"]
mod tests;

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use fundacad_client::{Body, Edges, NO_UV};
use glam::{DVec2, DVec3, Vec3};

use super::scene::{SceneBody, Vertex};
use super::wire::Segment;
use crate::edgedrag::Treatment;

/// The turn of one flat of the arc in radians, the engine's own full quality (mesh/profile.rs VIEWPORT_ANG_TOL).
const TURN: f64 = 0.1;
/// Below this setback the edge is drawn sharp.
const SHARP: f64 = 1e-6;
const NONE: u32 = u32::MAX;
/// How many tolerances off an edge a picked line still is that edge.
const NEAR: f64 = 50.0;
/// A flat face with more outline points than this is filled once, each size then fills only around its corners.
const MANY: usize = 64;

type Key = [u32; 3];

fn key(p: Vec3) -> Key {
    // Adding 0.0 turns -0.0 into 0.0.
    p.to_array().map(|c| (c + 0.0).to_bits())
}

#[derive(Clone, Copy, Debug)]
struct Plane {
    n: DVec3,
    d: f64,
}

/// One corner of a face's outline and the face across the line that leaves it.
#[derive(Clone, Copy, Debug)]
struct Node {
    p: DVec3,
    next: u32,
}

#[derive(Clone, Debug)]
struct Face {
    plane: Plane,
    loops: Vec<Vec<Node>>,
}

/// A sharp edge to round, running from `from` to `to` in the outline of `a`.
#[derive(Clone, Copy, Debug)]
struct Edge {
    a: u32,
    b: u32,
    from: DVec3,
    to: DVec3,
    u: DVec3,
    /// The ways into both faces, square to the edge.
    into: [DVec3; 2],
    convex: bool,
}

/// A corner where a rounded edge ends, its three faces and which of the edges meet there.
#[derive(Clone, Debug)]
struct Corner {
    p: DVec3,
    faces: [u32; 3],
    edges: Vec<usize>,
}

pub(super) struct Base {
    source: Arc<Body>,
    owner: String,
    faces: HashMap<u32, Face>,
    edges: Vec<Edge>,
    corners: Vec<Corner>,
    /// Of the faces with `MANY` points, the outlines each size still has to fill, as ring and place in it.
    gaps: HashMap<u32, Vec<Vec<(usize, usize)>>>,
    tol: f64,
    /// What no size changes: the triangles of the other faces and the lines away from the corners.
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    segments: Vec<Segment>,
    lines: Vec<Vec<Vec3>>,
    smooth: Vec<u32>,
    closed: bool,
}

/// The outlines of a mesh's faces with the faces across them.
struct Outlines<'a> {
    body: &'a SceneBody,
    tris: HashMap<u32, Vec<usize>>,
    across: HashMap<(Key, Key), u32>,
    loops: HashMap<u32, Vec<Vec<Node>>>,
    tol: f64,
}

impl<'a> Outlines<'a> {
    fn new(body: &'a SceneBody, tol: f64) -> Self {
        let mut tris: HashMap<u32, Vec<usize>> = HashMap::new();
        for (t, tri) in body.indices.chunks_exact(3).enumerate() {
            tris.entry(body.vertices[tri[0] as usize].face).or_default().push(t);
        }
        let mut across = HashMap::new();
        for (&face, list) in &tris {
            for (a, b) in Self::border(body, list) {
                across.insert(
                    (key(body.vertices[a as usize].position()), key(body.vertices[b as usize].position())),
                    face,
                );
            }
        }
        Self { body, tris, across, loops: HashMap::new(), tol }
    }

    fn border(body: &SceneBody, tris: &[usize]) -> Vec<(u32, u32)> {
        let sides = |t: usize| {
            let i = &body.indices[t * 3..t * 3 + 3];
            [(i[0], i[1]), (i[1], i[2]), (i[2], i[0])]
        };
        let mut all: Vec<(u32, u32)> = tris.iter().flat_map(|&t| sides(t)).collect();
        all.sort_unstable();
        // In triangle order, so the same mesh always gives the same outline.
        tris.iter().flat_map(|&t| sides(t)).filter(|(a, b)| all.binary_search(&(*b, *a)).is_err()).collect()
    }

    fn plane(&self, face: u32) -> Option<Plane> {
        let first = *self.tris.get(&face)?.first()?;
        let corners = |t: usize| {
            [0, 1, 2].map(|k| self.body.vertices[self.body.indices[t * 3 + k] as usize].position().as_dvec3())
        };
        let list = &self.tris[&face];
        // The largest triangle carries the plane with the least rounding.
        let square = |t: usize| {
            let [a, b, c] = corners(t);
            (b - a).cross(c - a)
        };
        let best = list.iter().copied().fold((first, square(first)), |best, t| {
            let s = square(t);
            if s.length_squared() > best.1.length_squared() {
                (t, s)
            } else {
                best
            }
        });
        let n = best.1.try_normalize()?;
        let d = n.dot(corners(best.0)[0]);
        list.iter().all(|&t| corners(t).iter().all(|p| (n.dot(*p) - d).abs() <= self.tol)).then_some(Plane { n, d })
    }

    /// The outlines of `face`, points in the middle of a straight run left out.
    fn loops(&mut self, face: u32) -> Option<&Vec<Vec<Node>>> {
        if !self.loops.contains_key(&face) {
            let found = self.walk(face)?;
            self.loops.insert(face, found);
        }
        self.loops.get(&face)
    }

    fn walk(&self, face: u32) -> Option<Vec<Vec<Node>>> {
        let border = Self::border(self.body, self.tris.get(&face)?);
        let mut from: HashMap<u32, u32> = HashMap::with_capacity(border.len());
        for (a, b) in &border {
            if from.insert(*a, *b).is_some() {
                return None;
            }
        }
        let mut out = Vec::new();
        for (start, _) in &border {
            let mut ring = Vec::new();
            let mut at = *start;
            while let Some(next) = from.remove(&at) {
                let (a, b) = (self.body.vertices[at as usize].position(), self.body.vertices[next as usize].position());
                ring.push(Node { p: a.as_dvec3(), next: self.across.get(&(key(b), key(a))).copied().unwrap_or(NONE) });
                at = next;
            }
            if !ring.is_empty() {
                if at != *start {
                    return None;
                }
                out.push(self.straightened(ring));
            }
        }
        Some(out)
    }

    fn straightened(&self, ring: Vec<Node>) -> Vec<Node> {
        let n = ring.len();
        let keep = |i: usize| {
            let (before, here, after) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
            let way = (after.p - before.p).normalize_or_zero();
            let off = here.p - before.p;
            before.next != here.next || (off - way * off.dot(way)).length() > self.tol * 0.1 || off.dot(way) <= 0.0
        };
        (0..n).filter(|&i| keep(i)).map(|i| ring[i]).collect()
    }
}

fn meet([a, b, c]: [Plane; 3]) -> Option<DVec3> {
    let det = a.n.dot(b.n.cross(c.n));
    (det.abs() > 0.02).then(|| (b.n.cross(c.n) * a.d + c.n.cross(a.n) * b.d + a.n.cross(b.n) * c.d) / det)
}

/// The two flat faces beside the round or chamfer `ring`, found by an equal setback from the line they meet in.
fn sides_of(ring: &[Node], planes: &HashMap<u32, Plane>, setback: Option<f64>, tol: f64) -> Option<(u32, u32)> {
    let sides: Vec<(u32, DVec3, DVec3)> = (0..ring.len())
        .filter(|&i| planes.contains_key(&ring[i].next))
        .map(|i| (ring[i].next, ring[i].p, ring[(i + 1) % ring.len()].p))
        .collect();
    let mut best: Option<(f64, (u32, u32))> = None;
    for (i, a) in sides.iter().enumerate() {
        for b in &sides[i + 1..] {
            let (pa, pb) = (planes[&a.0], planes[&b.0]);
            let Some(u) = pa.n.cross(pb.n).try_normalize().filter(|_| pa.n.cross(pb.n).length() > 0.02) else {
                continue;
            };
            let across = Plane { n: u, d: u.dot(a.1) };
            let Some(on) = meet([pa, pb, across]) else { continue };
            let off = |p: DVec3| (p - on).reject_from_normalized(u).length();
            let back = off(a.1);
            let level = [a.2, b.1, b.2].iter().all(|p| (off(*p) - back).abs() <= tol * 4.0);
            let long = a.1.distance(a.2).min(b.1.distance(b.2));
            let fits = setback.is_none_or(|s| (s - back).abs() <= tol * 4.0);
            if level && fits && back > tol && best.is_none_or(|b| long > b.0) {
                best = Some((long, (a.0, b.0)));
            }
        }
    }
    best.map(|b| b.1)
}

/// Whether the straight `line` lies between `from` and `to`. It can be shorter, as a round at a corner takes from the
/// other edges there.
fn along(line: &[Vec3], from: DVec3, to: DVec3, near: f64) -> bool {
    let (way, long) = ((to - from).normalize_or_zero(), from.distance(to));
    let off = |p: &Vec3| {
        let p = p.as_dvec3();
        p.distance(from + way * (p - from).dot(way).clamp(0.0, long))
    };
    line.len() > 1 && line.iter().all(|p| off(p) <= near)
}

/// The rounding the points of `body` have, from its size and place.
fn tolerance(body: &SceneBody) -> Option<f64> {
    let (lo, hi) = body.extent()?;
    Some(f64::from((hi - lo).length().max(lo.abs().max(hi.abs()).max_element())) * 2e-6)
}

impl SceneBody {
    /// The lines of the body that `picked` ones are or run along.
    pub(super) fn lines_along(&self, picked: &[Vec<Vec3>]) -> Vec<Vec<Vec3>> {
        let near = tolerance(self).unwrap_or_default() * NEAR;
        let ends = |l: &[Vec3]| Some((l.first()?.as_dvec3(), l.last()?.as_dvec3()));
        let hit = |l: &Vec<Vec3>| {
            let straight = super::edges::straight(l).and_then(|_| ends(l));
            picked.iter().any(|p| p == l || straight.is_some_and(|(a, b)| along(p, a, b, near)))
        };
        self.lines.iter().filter(|l| hit(l)).cloned().collect()
    }
}

impl Base {
    /// `body` with the edges along `lines` sharp, or those feature `owner` rounds or cuts already at size `was`. None
    /// for anything but straight edges between flat faces that end at corners of three.
    pub fn new(body: &SceneBody, owner: &str, was: (Treatment, f64), lines: &[Vec<Vec3>]) -> Option<Self> {
        let tol = tolerance(body)?;
        let mut out = Outlines::new(body, tol);
        let setback = (was.0 == Treatment::Chamfer).then_some(was.1);
        let rounds = Self::rounds(&mut out, owner, setback);
        let mut moved: Vec<DVec3> = Vec::new();
        let (faces, ends) = if rounds.is_empty() {
            Self::sharp(&mut out, lines)?
        } else {
            Self::unrounded(&mut out, &rounds, setback, &mut moved)?
        };
        let mut base = Self {
            source: body.source.clone(),
            owner: owner.to_string(),
            faces,
            edges: Vec::new(),
            corners: Vec::new(),
            gaps: HashMap::new(),
            tol,
            vertices: Vec::new(),
            indices: Vec::new(),
            segments: Vec::new(),
            lines: Vec::new(),
            smooth: Vec::new(),
            closed: body.closed,
        };
        for (a, b, from, to) in ends {
            base.add_edge(a, b, from, to)?;
        }
        base.add_corners()?;
        if rounds.is_empty() {
            moved.extend(base.corners.iter().map(|c| c.p));
        }
        let gone: HashSet<u32> = base.faces.keys().chain(&rounds).copied().collect();
        base.keep(body, &gone, &moved);
        base.fill_far();
        Some(base)
    }

    /// The faces `owner` made. It owns the ones it only trimmed as well: a round is told from those by its bend, a
    /// chamfer by its `setback`.
    fn rounds(out: &mut Outlines, owner: &str, setback: Option<f64>) -> Vec<u32> {
        let mut owned: Vec<u32> = out.tris.keys().copied().filter(|&f| out.body.owner(f) == Some(owner)).collect();
        owned.sort_unstable();
        if setback.is_none() {
            return owned.into_iter().filter(|&f| out.plane(f).is_none()).collect();
        }
        let mut planes: HashMap<u32, Plane> = HashMap::new();
        let mut rings: Vec<(u32, Vec<Node>)> = Vec::new();
        for f in owned {
            let Some([ring]) = out.loops(f).map(Vec::as_slice) else { continue };
            let ring = ring.clone();
            for g in ring.iter().map(|n| n.next) {
                if let Some(p) = out.plane(g) {
                    planes.insert(g, p);
                }
            }
            rings.push((f, ring));
        }
        let (mut made, mut beside): (Vec<u32>, HashSet<u32>) = Default::default();
        for (f, ring) in &rings {
            if let Some((a, b)) = sides_of(ring, &planes, setback, out.tol) {
                made.push(*f);
                beside.extend([a, b]);
            }
        }
        // Where three chamfers meet, a flat triangle that lies beside none of them along its length.
        let corner = |(f, ring): &&(u32, Vec<Node>)| {
            !made.contains(f) && !beside.contains(f) && ring.iter().all(|n| made.contains(&n.next))
        };
        let corners: Vec<u32> = rings.iter().filter(corner).map(|r| r.0).collect();
        made.extend(corners);
        made.sort_unstable();
        made
    }

    #[allow(clippy::type_complexity)]
    fn sharp(out: &mut Outlines, lines: &[Vec<Vec3>]) -> Option<(HashMap<u32, Face>, Vec<(u32, u32, DVec3, DVec3)>)> {
        let near = out.tol * 10.0;
        let mut found = Vec::new();
        for line in lines {
            super::edges::straight(line)?;
            let (p, q) = (line.first()?.as_dvec3(), line.last()?.as_dvec3());
            let at = |x: Vec3, y: DVec3| x.as_dvec3().distance(y) <= near;
            let mut beside: Vec<u32> = out
                .across
                .iter()
                .filter(|((a, _), _)| {
                    at(Vec3::from(a.map(f32::from_bits)), p) || at(Vec3::from(a.map(f32::from_bits)), q)
                })
                .map(|(_, f)| *f)
                .collect();
            beside.sort_unstable();
            beside.dedup();
            let mut hit = None;
            for f in beside {
                for ring in out.loops(f)? {
                    for (i, n) in ring.iter().enumerate() {
                        let end = ring[(i + 1) % ring.len()].p;
                        let ours = |a: DVec3, b: DVec3| n.p.distance(a) <= near && end.distance(b) <= near;
                        if ours(p, q) || ours(q, p) {
                            hit = Some((f, n.next, n.p, end));
                        }
                    }
                }
            }
            found.push(hit.filter(|h| h.1 != NONE)?);
        }
        if found.is_empty() {
            return None;
        }
        let mut faces = HashMap::new();
        for (a, b, from, to) in &found {
            for f in [*a, *b] {
                take(out, &mut faces, f)?;
            }
            for f in [*a, *b] {
                let ring_ends = faces[&f].loops.iter().flat_map(|r| {
                    (0..r.len())
                        .filter(|&i| r[i].p.distance(*from) <= near || r[i].p.distance(*to) <= near)
                        .map(|i| [r[(i + r.len() - 1) % r.len()].next, r[i].next])
                });
                for next in ring_ends.flatten().collect::<Vec<_>>() {
                    take(out, &mut faces, next)?;
                }
            }
        }
        Some((faces, found))
    }

    /// The faces around the rounds `rounds` as they were before, `moved` the places the rounds touch them.
    #[allow(clippy::type_complexity)]
    fn unrounded(
        out: &mut Outlines,
        rounds: &[u32],
        setback: Option<f64>,
        moved: &mut Vec<DVec3>,
    ) -> Option<(HashMap<u32, Face>, Vec<(u32, u32, DVec3, DVec3)>)> {
        let mut planes: HashMap<u32, Plane> = HashMap::new();
        for &r in rounds {
            let next: Vec<u32> = out.loops(r)?.iter().flatten().map(|n| n.next).collect();
            for f in next {
                if !rounds.contains(&f) && !planes.contains_key(&f) {
                    planes.insert(f, out.plane(f)?);
                }
            }
        }
        let mut sides: HashMap<u32, (u32, u32)> = HashMap::new();
        for &r in rounds {
            let tol = out.tol;
            let rings = out.loops(r)?;
            moved.extend(rings.iter().flatten().map(|n| n.p));
            match (rings.len() == 1).then(|| sides_of(&rings[0], &planes, setback, tol)).flatten() {
                Some(pair) => drop(sides.insert(r, pair)),
                None if rings.iter().flatten().all(|n| rounds.contains(&n.next)) => {}
                None => return None,
            }
        }
        let mut faces: HashMap<u32, Face> = HashMap::new();
        let mut around: Vec<u32> = planes.keys().copied().collect();
        around.sort_unstable();
        // The corners need the planes of the faces next to these as well.
        for &f in &around {
            let mut next: Vec<u32> = out.loops(f)?.iter().flatten().map(|n| n.next).collect();
            next.sort_unstable();
            next.dedup();
            for g in next {
                if g != NONE && !rounds.contains(&g) && !planes.contains_key(&g) {
                    if let Some(p) = out.plane(g) {
                        planes.insert(g, p);
                    }
                }
            }
        }
        let mut ends = Vec::new();
        for &f in &around {
            let mut loops = Vec::new();
            for ring in out.loops(f)?.clone() {
                // Each line as the face now across it and the round it was, a round this face only ends left out.
                let mut runs: Vec<(Node, Option<u32>)> = Vec::new();
                let mut cut = Vec::new();
                for n in &ring {
                    if !rounds.contains(&n.next) {
                        runs.push((*n, None));
                        cut.push(false);
                        continue;
                    }
                    match sides.get(&n.next) {
                        Some(&(a, b)) if a == f || b == f => {
                            runs.push((Node { p: n.p, next: if a == f { b } else { a } }, Some(n.next)));
                            cut.push(false);
                        }
                        _ => match cut.last_mut() {
                            Some(c) => *c = true,
                            None => cut.push(true),
                        },
                    }
                }
                // A cut before the first kept line belongs to the last one.
                let lead = cut.len() > runs.len();
                if lead {
                    cut.remove(0);
                    *cut.last_mut()? = true;
                }
                let n = runs.len();
                let mut made = Vec::with_capacity(n);
                for i in 0..n {
                    let (before, here) = (runs[(i + n - 1) % n], runs[i]);
                    let changed = before.1.is_some() || here.1.is_some() || cut[(i + n - 1) % n];
                    let p = match changed {
                        true => meet([*planes.get(&f)?, *planes.get(&before.0.next)?, *planes.get(&here.0.next)?])?,
                        false => here.0.p,
                    };
                    made.push(Node { p, next: here.0.next });
                }
                for i in 0..n {
                    if let Some((a, b)) = runs[i].1.and_then(|r| sides.get(&r)).copied().filter(|s| s.0 == f) {
                        ends.push((a, b, made[i].p, made[(i + 1) % n].p));
                    }
                }
                loops.push(made);
            }
            faces.insert(f, Face { plane: planes[&f], loops });
        }
        (!ends.is_empty() && ends.len() == sides.len()).then_some((faces, ends))
    }

    fn add_edge(&mut self, a: u32, b: u32, from: DVec3, to: DVec3) -> Option<()> {
        let (pa, pb) = (self.faces.get(&a)?.plane, self.faces.get(&b)?.plane);
        let u = (to - from).try_normalize()?;
        // An outline runs counter clockwise seen from outside, so the face lies to its left.
        let into = [pa.n.cross(u), u.cross(pb.n)];
        let flat = pa.n.cross(pb.n).length() < 0.02;
        if flat || from.distance(to) < self.tol * 10.0 {
            return None;
        }
        self.edges.push(Edge { a, b, from, to, u, into, convex: into[0].dot(pb.n) < 0.0 });
        Some(())
    }

    fn add_corners(&mut self) -> Option<()> {
        let near = self.tol * 10.0;
        for (i, e) in self.edges.iter().enumerate() {
            for p in [e.from, e.to] {
                if let Some(c) = self.corners.iter_mut().find(|c| c.p.distance(p) <= near) {
                    c.edges.push(i);
                    continue;
                }
                let third = |f: u32, other: u32| {
                    let at = self.faces[&f].loops.iter().flat_map(|r| {
                        let hit = (0..r.len()).filter(|&k| r[k].p.distance(p) <= near);
                        hit.map(|k| [r[(k + r.len() - 1) % r.len()].next, r[k].next])
                    });
                    let mut at = at.collect::<Vec<_>>();
                    let [x, y] = at.pop().filter(|_| at.is_empty())?;
                    if x == other {
                        Some(y)
                    } else {
                        (y == other).then_some(x)
                    }
                };
                let end = third(e.a, e.b)?;
                if third(e.b, e.a)? != end || !self.faces.contains_key(&end) || end == e.a || end == e.b {
                    return None;
                }
                self.corners.push(Corner { p, faces: [e.a, e.b, end], edges: vec![i] });
            }
        }
        let same_side = |c: &Corner| c.edges.iter().all(|&i| self.edges[i].convex == self.edges[c.edges[0]].convex);
        self.corners.iter().all(|c| c.edges.len() <= 3 && same_side(c)).then_some(())
    }

    fn keep(&mut self, body: &SceneBody, gone: &HashSet<u32>, moved: &[DVec3]) {
        let mut at = vec![NONE; body.vertices.len()];
        for tri in body.indices.chunks_exact(3).filter(|t| !gone.contains(&body.vertices[t[0] as usize].face)) {
            for &v in tri {
                if at[v as usize] == NONE {
                    at[v as usize] = self.vertices.len() as u32;
                    self.vertices.push(body.vertices[v as usize]);
                }
                self.indices.push(at[v as usize]);
            }
        }
        let near = self.tol * 10.0;
        let touches = |p: &Vec3| moved.iter().any(|m| m.distance(p.as_dvec3()) <= near);
        let smooth: HashSet<u32> = body.source.edges.smooth.iter().copied().collect();
        for (i, line) in body.lines.iter().enumerate() {
            if line.first().is_some_and(touches) || line.last().is_some_and(touches) {
                continue;
            }
            put_line(&mut self.lines, &mut self.smooth, &mut self.segments, line.clone(), smooth.contains(&(i as u32)));
        }
    }

    fn fill_far(&mut self) {
        let mut ids: Vec<u32> = self.faces.keys().copied().collect();
        ids.sort_unstable();
        for id in ids {
            let Some((gaps, done)) = self.far_of(&self.faces[&id]) else { continue };
            let n = self.faces[&id].plane.n;
            for p in done {
                self.indices.push(self.vertices.len() as u32);
                self.vertices.push(Vertex {
                    position: p.as_vec3().into(),
                    normal: n.as_vec3().into(),
                    face: id,
                    lift: 0.0,
                    uv: [NO_UV; 2],
                });
            }
            self.gaps.insert(id, gaps);
        }
    }

    /// The outlines around the corners of `face` that a size moves, and the triangles of all the rest. A round only
    /// takes from the triangles at its own corners as long as those are convex, None where one is not.
    #[allow(clippy::type_complexity)]
    fn far_of(&self, face: &Face) -> Option<(Vec<Vec<(usize, usize)>>, Vec<DVec3>)> {
        let n = face.plane.n;
        if face.loops.iter().map(Vec::len).sum::<usize>() <= MANY {
            return None;
        }
        let rings: Vec<Vec<DVec3>> = face.loops.iter().map(|r| r.iter().map(|n| n.p).collect()).collect();
        let near = self.tol * 10.0;
        let moves = |p: DVec3| self.corners.iter().any(|c| c.p.distance(p) <= near);
        for r in &rings {
            for (i, p) in r.iter().enumerate().filter(|(_, p)| moves(**p)) {
                let (before, after) = (r[(i + r.len() - 1) % r.len()], r[(i + 1) % r.len()]);
                if (*p - before).cross(after - *p).dot(n) <= 0.0 {
                    return None;
                }
            }
        }
        let fill = Fill::of(&rings, n)?;
        let mut sides: Vec<(usize, usize)> = Vec::new();
        let mut done = Vec::new();
        for t in &fill.triangles {
            let at = t.map(|i| rings[fill.names[i].0][fill.names[i].1]);
            if at.iter().any(|p| moves(*p)) {
                sides.extend([(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]);
            } else {
                done.extend(at);
            }
        }
        let all: HashSet<(usize, usize)> = sides.iter().copied().collect();
        sides.retain(|(a, b)| !all.contains(&(*b, *a)));
        let mut from: HashMap<usize, Vec<usize>> = HashMap::new();
        sides.iter().for_each(|(a, b)| from.entry(*a).or_default().push(*b));
        let mut gaps = Vec::new();
        for (start, _) in &sides {
            let Some(first) = from.get_mut(start).and_then(Vec::pop) else { continue };
            let (mut ring, mut last, mut at) = (vec![*start], *start, first);
            while at != *start {
                ring.push(at);
                // Where the outline touches itself, the way that turns left the most keeps each part to itself.
                let back = fill.flat[last] - fill.flat[at];
                let ways = from.get_mut(&at).filter(|w| !w.is_empty())?;
                let turn = |to: usize| {
                    let a = -back.angle_to(fill.flat[to] - fill.flat[at]);
                    if a <= 0.0 {
                        a + std::f64::consts::TAU
                    } else {
                        a
                    }
                };
                let k = (0..ways.len()).min_by(|a, b| turn(ways[*a]).total_cmp(&turn(ways[*b])))?;
                (last, at) = (at, ways.swap_remove(k));
            }
            let area: f64 =
                (0..ring.len()).map(|i| fill.flat[ring[i]].perp_dot(fill.flat[ring[(i + 1) % ring.len()]])).sum();
            // A hole that only corner triangles surround.
            if area <= 0.0 {
                return None;
            }
            gaps.push(ring.into_iter().map(|i| fill.names[i]).collect());
        }
        Some((gaps, done))
    }

    pub fn edges(&self) -> usize {
        self.edges.len()
    }

    pub fn sharp_lines(&self) -> Vec<Vec<Vec3>> {
        self.edges.iter().map(|e| vec![e.from.as_vec3(), e.to.as_vec3()]).collect()
    }

    /// Whether `line` runs along one of the edges.
    pub fn has(&self, line: &[Vec3]) -> bool {
        self.edges.iter().any(|e| along(line, e.from, e.to, self.tol * NEAR))
    }

    /// Whether each edge has one of `lines` on it.
    pub fn only_on(&self, lines: &[Vec<Vec3>]) -> bool {
        self.edges.iter().all(|e| lines.iter().any(|l| along(l, e.from, e.to, self.tol * NEAR)))
    }

    pub fn body_id(&self) -> &str {
        &self.source.id
    }

    /// The body with its edges at `size`, None for a size that reaches past what the faces hold.
    pub fn at(&self, kind: Treatment, size: f64) -> Option<SceneBody> {
        let sharp = size <= SHARP;
        let cuts: Vec<Cut> = self.edges.iter().map(|e| Cut::new(e, kind, size.max(SHARP))).collect::<Option<_>>()?;
        let mut mesh = Mesh {
            vertices: self.vertices.clone(),
            indices: self.indices.clone(),
            segments: self.segments.clone(),
            lines: self.lines.clone(),
            smooth: self.smooth.clone(),
            fillet: kind == Treatment::Fillet,
        };
        // Per corner, what stands for it in each face's outline, from the side of the line that comes in.
        let mut ends: Vec<HashMap<u32, (DVec3, DVec3)>> = Vec::with_capacity(self.corners.len());
        let mut strips: Vec<[Vec<DVec3>; 2]> = vec![Default::default(); self.edges.len()];
        let mut curves: HashMap<usize, (u32, Vec<DVec3>)> = HashMap::new();
        let first_new =
            self.source.face_owners.len().max(self.source.face_ids.iter().max().map_or(0, |f| *f as usize + 1));
        let mut owners = self.source.face_owners.clone();
        owners.resize(first_new, None);
        if !sharp {
            for (ci, c) in self.corners.iter().enumerate() {
                let side = |i: usize| usize::from(self.edges[i].to.distance(c.p) < self.edges[i].from.distance(c.p));
                let mut at: HashMap<u32, (DVec3, DVec3)> = HashMap::new();
                match c.edges[..] {
                    [i] => {
                        let curve = cuts[i].on(self.faces[&c.faces[2]].plane)?;
                        let e = &self.edges[i];
                        at.insert(e.a, (curve[0], curve[0]));
                        at.insert(e.b, (*curve.last()?, *curve.last()?));
                        strips[i][side(i)] = curve.clone();
                        curves.insert(ci, (c.faces[2], curve));
                    }
                    [i, j] => {
                        let (e, f) = (&self.edges[i], &self.edges[j]);
                        let shared = if e.a == f.a || e.a == f.b { e.a } else { e.b };
                        let others = [e, f].map(|x| if x.a == shared { x.b } else { x.a });
                        let m = self.setback_corner(shared, c.p, &cuts[i], &cuts[j])?;
                        let along = self.faces[&others[0]].plane.n.cross(self.faces[&others[1]].plane.n);
                        let n = along.cross(m - c.p).try_normalize()?;
                        let plane = Plane { n, d: n.dot(c.p) };
                        let (one, two) = (cuts[i].on(plane)?, cuts[j].on(plane)?);
                        let from_shared = |x: &Edge, mut pts: Vec<DVec3>| {
                            if x.a != shared {
                                pts.reverse();
                            }
                            pts
                        };
                        let (p, q) = (from_shared(e, one.clone()), from_shared(f, two.clone()));
                        // Two rounds of other tilts part between the faces, only the engine knows that corner.
                        if p.len() != q.len() || p.iter().zip(&q).any(|(p, q)| p.distance(*q) > self.tol * 20.0) {
                            return None;
                        }
                        let last = *p.last()?;
                        at.insert(shared, (p[0], p[0]));
                        at.extend(others.map(|o| (o, (last, last))));
                        mesh.line(p.iter().map(|p| p.as_vec3()).collect(), false);
                        // The same points on both sides, or the two strips would part by a rounding.
                        strips[i][side(i)] = one;
                        strips[j][side(j)] = from_shared(f, p);
                    }
                    [i, j, k] => {
                        let face = owners.len() as u32;
                        owners.push(Some(self.owner.clone()));
                        let mut tips: HashMap<u32, DVec3> = HashMap::new();
                        for (x, y) in [(i, j), (j, k), (k, i)] {
                            let (e, f) = (&self.edges[x], &self.edges[y]);
                            let shared = if e.a == f.a || e.a == f.b { e.a } else { e.b };
                            tips.insert(shared, self.setback_corner(shared, c.p, &cuts[x], &cuts[y])?);
                        }
                        let center = (kind == Treatment::Fillet).then(|| {
                            let s = if self.edges[i].convex { -size } else { size };
                            meet(c.faces.map(|f| self.faces[&f].plane).map(|p| Plane { n: p.n, d: p.d + s }))
                        });
                        let mut around: Vec<(u32, u32, Vec<DVec3>)> = Vec::new();
                        for x in [i, j, k] {
                            let e = &self.edges[x];
                            let curve = match center {
                                Some(center) => {
                                    let mut curve = cuts[x].on(Plane { n: e.u, d: e.u.dot(center?) })?;
                                    curve[0] = *tips.get(&e.a)?;
                                    *curve.last_mut()? = *tips.get(&e.b)?;
                                    curve
                                }
                                None => vec![*tips.get(&e.a)?, *tips.get(&e.b)?],
                            };
                            mesh.line(curve.iter().map(|p| p.as_vec3()).collect(), mesh.fillet);
                            strips[x][side(x)] = curve.clone();
                            around.push((e.a, e.b, curve));
                        }
                        let mut rim: Vec<DVec3> = Vec::new();
                        let mut at_face = around[0].0;
                        while let Some(n) = around.iter().position(|c| c.0 == at_face || c.1 == at_face) {
                            let (a, b, mut curve) = around.swap_remove(n);
                            if a != at_face {
                                curve.reverse();
                            }
                            at_face = if a == at_face { b } else { a };
                            rim.extend_from_slice(&curve[..curve.len() - 1]);
                        }
                        let out = c.faces.iter().map(|f| self.faces[f].plane.n).sum::<DVec3>();
                        mesh.patch(&rim, center.flatten(), out, face);
                        at.extend(tips.iter().map(|(f, p)| (*f, (*p, *p))));
                    }
                    _ => return None,
                }
                ends.push(at);
            }
            for (i, cut) in cuts.iter().enumerate() {
                let face = owners.len() as u32;
                owners.push(Some(self.owner.clone()));
                mesh.strip(cut, &strips[i], face)?;
            }
            self.clear_of(&cuts, &strips)?;
        }
        let mut ids: Vec<&u32> = self.faces.keys().collect();
        ids.sort_unstable();
        for &id in ids {
            self.flat_face(&mut mesh, id, &ends, &curves)?;
        }
        Some(mesh.finish(&self.source, owners, self.closed))
    }

    /// Where the setback lines of two edges of `face` cross.
    fn setback_corner(&self, face: u32, p: DVec3, one: &Cut, two: &Cut) -> Option<DVec3> {
        let line = |c: &Cut| {
            let into = c.edge.into[usize::from(c.edge.a != face)];
            Plane { n: into, d: into.dot(p) + c.back }
        };
        meet([self.faces.get(&face)?.plane, line(one), line(two)])
    }

    /// None when a hole or another part of an outline lies where a round goes.
    fn clear_of(&self, cuts: &[Cut], strips: &[[Vec<DVec3>; 2]]) -> Option<()> {
        for (cut, strip) in cuts.iter().zip(strips) {
            let e = cut.edge;
            for (side, f) in [e.a, e.b].into_iter().enumerate() {
                let along = |end: usize| {
                    let p = if side == 0 { strip[end].first() } else { strip[end].last() };
                    p.map(|p| (*p - e.from).dot(e.u))
                };
                let (lo, hi) = (along(0)?.min(0.0), along(1)?.max((e.to - e.from).dot(e.u)));
                let inside = |p: DVec3| {
                    let (x, y) = ((p - e.from).dot(e.into[side]), (p - e.from).dot(e.u));
                    x > -self.tol && x < cut.back + self.tol && y > lo - self.tol && y < hi + self.tol
                };
                let ours = |p: DVec3| self.corners.iter().any(|c| c.p.distance(p) <= self.tol * 10.0);
                if self.faces[&f].loops.iter().flatten().any(|n| !ours(n.p) && inside(n.p)) {
                    return None;
                }
            }
        }
        Some(())
    }

    fn flat_face(
        &self,
        mesh: &mut Mesh,
        id: u32,
        ends: &[HashMap<u32, (DVec3, DVec3)>],
        curves: &HashMap<usize, (u32, Vec<DVec3>)>,
    ) -> Option<()> {
        let face = &self.faces[&id];
        let near = self.tol * 10.0;
        let mut rings: Vec<Vec<DVec3>> = Vec::new();
        let gaps = self.gaps.get(&id);
        let mut placed: Vec<Vec<Vec<DVec3>>> = Vec::new();
        for ring in &face.loops {
            let n = ring.len();
            if gaps.is_some() && !ring.iter().any(|q| self.corners.iter().any(|c| c.p.distance(q.p) <= near)) {
                placed.push(Vec::new());
                continue;
            }
            let mut spots: Vec<Vec<DVec3>> = Vec::with_capacity(n);
            let mut touched = vec![false; n];
            for i in 0..n {
                let corner = self.corners.iter().position(|c| c.p.distance(ring[i].p) <= near);
                touched[i] = corner.is_some();
                spots.push(match corner.filter(|_| !ends.is_empty()) {
                    None => vec![ring[i].p],
                    Some(c) => match (ends[c].get(&id), curves.get(&c)) {
                        (Some(p), _) => vec![p.0],
                        (None, Some((end, curve))) if *end == id => {
                            // The curve runs from the first face to the second, the outline comes in along one.
                            let comes = ring[(i + n - 1) % n].next;
                            let mut pts = curve.clone();
                            if comes != self.edges[self.corners[c].edges[0]].a {
                                pts.reverse();
                            }
                            mesh.line(pts.iter().map(|p| p.as_vec3()).collect(), false);
                            let inside = [ring[i].p, pts[0], *pts.last()?];
                            let clear = |q: &Node| !in_triangle(q.p, inside, face.plane.n, self.tol);
                            let far = |q: &&Node| q.p.distance(ring[i].p) > near;
                            if !face.loops.iter().flatten().filter(far).all(clear) {
                                return None;
                            }
                            pts
                        }
                        _ => return None,
                    },
                });
            }
            for i in 0..n {
                let j = (i + 1) % n;
                if !(touched[i] || touched[j]) {
                    continue;
                }
                let (a, b) = (*spots[i].last()?, spots[j][0]);
                if (b - a).dot(ring[j].p - ring[i].p) <= 0.0 {
                    return None;
                }
                let cut = |e: &Edge| {
                    (e.a == id && e.b == ring[i].next && e.from.distance(ring[i].p) <= near)
                        || (e.b == id && e.a == ring[i].next && e.to.distance(ring[i].p) <= near)
                };
                let round = !ends.is_empty() && self.edges.iter().any(cut);
                if round || id < ring[i].next {
                    mesh.line(vec![a.as_vec3(), b.as_vec3()], round && mesh.fillet);
                }
            }
            match gaps {
                Some(_) => placed.push(spots),
                None => rings.push(spots.concat()),
            }
        }
        let Some(gaps) = gaps else { return mesh.fill(&rings, face.plane.n, id) };
        for gap in gaps {
            let mut ring: Vec<DVec3> = Vec::with_capacity(gap.len() + 16);
            for &(r, i) in gap {
                match placed[r].get(i) {
                    Some(spots) => ring.extend(spots),
                    None => ring.push(face.loops[r][i].p),
                }
            }
            mesh.fill(&[ring], face.plane.n, id)?;
        }
        Some(())
    }
}

/// `corner` in the triangle, its rim included, seen along `n`.
fn in_triangle(p: DVec3, [a, b, c]: [DVec3; 3], n: DVec3, tol: f64) -> bool {
    let turn = (b - a).cross(c - a).dot(n).signum();
    [(a, b), (b, c), (c, a)].iter().all(|(a, b)| {
        let Some(way) = (*b - *a).try_normalize() else { return true };
        way.cross(p - *a).dot(n) * turn > -tol
    })
}

fn take(out: &mut Outlines, faces: &mut HashMap<u32, Face>, f: u32) -> Option<()> {
    if let Entry::Vacant(at) = faces.entry(f) {
        let (plane, loops) = (out.plane(f)?, out.loops(f)?.clone());
        at.insert(Face { plane, loops });
    }
    Some(())
}

/// The section of a rounded edge: its points from the first face to the second, at the edge's `from`.
struct Cut<'a> {
    edge: &'a Edge,
    /// How far from the edge the faces are cut.
    back: f64,
    points: Vec<DVec3>,
    normals: Vec<DVec3>,
}

impl<'a> Cut<'a> {
    fn new(edge: &'a Edge, kind: Treatment, size: f64) -> Option<Self> {
        let [a, b] = edge.into;
        let half = a.dot(b).clamp(-1.0, 1.0).acos() / 2.0;
        let middle = (a + b).try_normalize()?;
        let side = if edge.convex { 1.0 } else { -1.0 };
        if kind == Treatment::Chamfer {
            let points = vec![edge.from + a * size, edge.from + b * size];
            return Some(Self { edge, back: size, points, normals: vec![middle * -side; 2] });
        }
        let back = size / half.tan();
        let center = edge.from + middle * (size / half.sin());
        let [p, q] = [a, b].map(|w| (edge.from + w * back - center) / size);
        let sweep = p.dot(q).clamp(-1.0, 1.0).acos();
        let flats = (sweep / TURN).ceil().clamp(1.0, 64.0) as usize;
        let ways: Vec<DVec3> = (0..=flats)
            .map(|i| {
                let t = i as f64 / flats as f64;
                (p * ((1.0 - t) * sweep).sin() + q * (t * sweep).sin()) / sweep.sin()
            })
            .collect();
        let points = ways.iter().map(|w| center + *w * size).collect();
        Some(Self { edge, back, points, normals: ways.iter().map(|w| *w * side).collect() })
    }

    /// The section carried along the edge into `plane`.
    fn on(&self, plane: Plane) -> Option<Vec<DVec3>> {
        let slope = plane.n.dot(self.edge.u);
        (slope.abs() > 0.05)
            .then(|| self.points.iter().map(|p| *p + self.edge.u * ((plane.d - plane.n.dot(*p)) / slope)).collect())
    }
}

fn put_line(
    lines: &mut Vec<Vec<Vec3>>,
    smooth: &mut Vec<u32>,
    segments: &mut Vec<Segment>,
    line: Vec<Vec3>,
    soft: bool,
) {
    if soft {
        smooth.push(lines.len() as u32);
    }
    let faint = f32::from(u8::from(soft));
    segments.extend(line.windows(2).map(|w| Segment { a: w[0].into(), b: w[1].into(), faint }));
    lines.push(line);
}

/// The triangles between the rings of a flat face, counter clockwise seen from outside.
struct Fill {
    /// The ring and the place in it of each point.
    names: Vec<(usize, usize)>,
    flat: Vec<DVec2>,
    triangles: Vec<[usize; 3]>,
}

impl Fill {
    /// None when the triangles do not cover what the rings hold, as for an outline that crosses itself.
    fn of(rings: &[Vec<DVec3>], n: DVec3) -> Option<Self> {
        let x = n.any_orthonormal_vector();
        let y = n.cross(x);
        let o = *rings.first()?.first()?;
        let flat = |p: &DVec3| DVec2::new((*p - o).dot(x), (*p - o).dot(y));
        let mut order: Vec<(f64, usize, Vec<DVec2>)> = Vec::with_capacity(rings.len());
        for (r, ring) in rings.iter().enumerate() {
            let p: Vec<DVec2> = ring.iter().map(flat).collect();
            order.push(((0..p.len()).map(|i| p[i].perp_dot(p[(i + 1) % p.len()])).sum::<f64>().abs(), r, p));
        }
        order.sort_by(|a, b| b.0.total_cmp(&a.0));
        let want = order[0].0 - order[1..].iter().map(|o| o.0).sum::<f64>();
        let mut out = Self { names: Vec::new(), flat: Vec::new(), triangles: Vec::new() };
        let mut starts = Vec::new();
        for (_, r, points) in order {
            if !out.names.is_empty() {
                starts.push(out.names.len());
            }
            out.names.extend((0..points.len()).map(|i| (r, i)));
            out.flat.extend(points);
        }
        let data: Vec<f64> = out.flat.iter().flat_map(|p| p.to_array()).collect();
        let index = earcutr::earcut(&data, &starts, 2).ok()?;
        let mut got = 0.0;
        for t in index.chunks_exact(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| out.flat[i]);
            let area = (b - a).perp_dot(c - a);
            got += area.abs();
            out.triangles.push(if area >= 0.0 { [t[0], t[1], t[2]] } else { [t[0], t[2], t[1]] });
        }
        ((got - want).abs() <= want * 1e-4 && !out.triangles.is_empty()).then_some(out)
    }
}

struct Mesh {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
    segments: Vec<Segment>,
    lines: Vec<Vec<Vec3>>,
    smooth: Vec<u32>,
    fillet: bool,
}

impl Mesh {
    fn line(&mut self, line: Vec<Vec3>, soft: bool) {
        put_line(&mut self.lines, &mut self.smooth, &mut self.segments, line, soft);
    }

    fn point(&mut self, p: DVec3, n: DVec3, face: u32) -> u32 {
        let (position, normal) = (p.as_vec3().into(), n.as_vec3().into());
        self.vertices.push(Vertex { position, normal, face, lift: 0.0, uv: [NO_UV; 2] });
        self.vertices.len() as u32 - 1
    }

    /// Wound so its front looks the way its corners' normals do.
    fn triangle(&mut self, [a, b, c]: [u32; 3]) {
        let at = |i: u32| &self.vertices[i as usize];
        let out = at(a).normal() + at(b).normal() + at(c).normal();
        let turn = (at(b).position() - at(a).position()).cross(at(c).position() - at(a).position()).dot(out);
        self.indices.extend(if turn >= 0.0 { [a, b, c] } else { [a, c, b] });
    }

    fn strip(&mut self, cut: &Cut, [from, to]: &[Vec<DVec3>; 2], face: u32) -> Option<()> {
        let n = cut.normals.len();
        if from.len() != n || to.len() != n || from.iter().zip(to).any(|(a, b)| (*b - *a).dot(cut.edge.u) <= 0.0) {
            return None;
        }
        let rows: Vec<[u32; 2]> =
            (0..n).map(|i| [from[i], to[i]].map(|p| self.point(p, cut.normals[i], face))).collect();
        for w in rows.windows(2) {
            self.triangle([w[0][0], w[0][1], w[1][1]]);
            self.triangle([w[0][0], w[1][1], w[1][0]]);
        }
        Some(())
    }

    /// Fills the closed `rim` where three rounds meet, on the ball around `center` or flat without one.
    fn patch(&mut self, rim: &[DVec3], center: Option<DVec3>, out: DVec3, face: u32) {
        let n = rim.len();
        let mean = rim.iter().sum::<DVec3>() / n as f64;
        let Some(center) = center else {
            let Some(up) = (rim[1] - rim[0]).cross(rim[2] - rim[0]).try_normalize() else { return };
            let up = up * up.dot(out).signum();
            let at: Vec<u32> = rim.iter().map(|p| self.point(*p, up, face)).collect();
            return self.triangle([at[0], at[1], at[2]]);
        };
        let size = rim[0].distance(center);
        let pole = (mean - center).normalize_or_zero();
        let side = if pole.dot(out) > 0.0 { 1.0 } else { -1.0 };
        let steps = (n / 6).max(2);
        let top = self.point(center + pole * size, pole * side, face);
        let mut inner = vec![top; n];
        for k in 1..=steps {
            let t = k as f64 / steps as f64;
            let ring: Vec<u32> = rim
                .iter()
                .map(|p| {
                    let way = pole.lerp((*p - center) / size, t).normalize_or_zero();
                    let at = if k == steps { *p } else { center + way * size };
                    self.point(at, way * side, face)
                })
                .collect();
            for i in 0..n {
                let j = (i + 1) % n;
                self.triangle([inner[i], ring[i], ring[j]]);
                if k > 1 {
                    self.triangle([inner[i], ring[j], inner[j]]);
                }
            }
            inner = ring;
        }
    }

    /// The flat face inside `rings`, the largest of them its outline and the others holes.
    fn fill(&mut self, rings: &[Vec<DVec3>], n: DVec3, face: u32) -> Option<()> {
        let fill = Fill::of(rings, n)?;
        let first = self.vertices.len() as u32;
        for (r, i) in &fill.names {
            self.point(rings[*r][*i], n, face);
        }
        self.indices.extend(fill.triangles.iter().flatten().map(|i| first + *i as u32));
        Some(())
    }

    fn finish(self, from: &Body, face_owners: Vec<Option<String>>, closed: bool) -> SceneBody {
        let body = Body {
            id: from.id.clone(),
            name: from.name.clone(),
            etag: String::new(),
            positions: self.vertices.iter().flat_map(|v| v.position).collect(),
            normals: Some(self.vertices.iter().flat_map(|v| v.normal).collect()),
            uvs: None,
            face_ids: self.indices.chunks_exact(3).map(|t| self.vertices[t[0] as usize].face).collect(),
            indices: self.indices.clone(),
            face_owners,
            edges: Edges {
                points: self.lines.iter().flatten().flat_map(|p| p.to_array()).collect(),
                counts: self.lines.iter().map(|l| l.len() as u32).collect(),
                smooth: self.smooth,
                curvature: Vec::new(),
            },
            fields: from.fields.clone(),
        };
        SceneBody::made(Arc::new(body), self.vertices, self.indices, self.segments, self.lines, closed)
    }
}
