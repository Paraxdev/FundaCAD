//! Cages from drawn outlines: the points an outline keeps, the walls it sweeps and the lids that close them.

use std::collections::{HashMap, HashSet};
use std::f64::consts::{FRAC_PI_4, TAU};

use crate::cage::{key, Cage};
use crate::vec3::*;

pub type P2 = [f64; 2];

/// A turn sharper than this is a corner. Drawn arcs come in steps of under six degrees.
const CORNER: f64 = 25.0 * TAU / 360.0;
/// More than drawn arcs turn by at one step, so a turn like this between unlike ones was drawn as a bend.
const BEND: f64 = 0.11;
/// A straight that is this much longer than the steps beside it meets a curve there.
const LONGER: f64 = 3.0;

/// A closed outline reduced to a few points, `sharp` where it has a corner.
#[derive(Clone, Debug, PartialEq)]
pub struct Loop {
    pub points: Vec<P2>,
    pub sharp: Vec<bool>,
}

fn less(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn wedge(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn gap(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn between(a: P2, b: P2, t: f64) -> P2 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// Twice the signed area of the triangle.
fn turn_of(a: P2, b: P2, c: P2) -> f64 {
    wedge(less(b, a), less(c, a))
}

pub fn area(ring: &[P2]) -> f64 {
    (0..ring.len()).map(|i| wedge(ring[i], ring[(i + 1) % ring.len()])).sum::<f64>() / 2.0
}

/// A drawn line between two places that have to stay: corners, ends and where a straight meets a curve.
struct Span {
    points: Vec<P2>,
    /// The signed turn at each point, zero at the ends.
    turns: Vec<f64>,
    sharp: bool,
    /// Begins or ends at a corner or an open end, so nothing beside it bends it.
    blunt: bool,
    /// Lies where no face will be.
    idle: bool,
}

impl Span {
    fn length(&self) -> f64 {
        self.points.windows(2).map(|w| gap(w[0], w[1])).sum()
    }

    fn turn(&self) -> f64 {
        self.turns.iter().map(|t| t.abs()).sum()
    }

    fn pieces(&self, step: f64) -> usize {
        let least = if self.blunt && self.turn() > BEND { 2 } else { 1 };
        ((self.turn() / step).ceil() as usize).max(least)
    }

    /// `n` points at even steps of length and turn, the first one included and the last one not.
    fn places(&self, n: usize) -> Vec<P2> {
        let (length, turn) = (self.length().max(1e-300), self.turn());
        let share = |i: usize| {
            let turned = (self.turns[i].abs() + self.turns[i + 1].abs()) / 2.0;
            gap(self.points[i], self.points[i + 1]) / length + if turn > 0.0 { turned / turn } else { 0.0 }
        };
        let shares: Vec<f64> = (0..self.points.len() - 1).map(share).collect();
        let all: f64 = shares.iter().sum();
        let (mut i, mut before) = (0, 0.0);
        (0..n)
            .map(|k| {
                let want = all * k as f64 / n as f64;
                while i + 1 < shares.len() && before + shares[i] <= want + 1e-12 * all {
                    before += shares[i];
                    i += 1;
                }
                self.on(i, ((want - before) / shares[i].max(1e-300)).clamp(0.0, 1.0))
            })
            .collect()
    }

    /// A place on one step, out on the arc that step stands for.
    fn on(&self, i: usize, t: f64) -> P2 {
        let (a, b) = (self.points[i], self.points[i + 1]);
        let p = between(a, b, t);
        let (s, e) = (self.turns[i], self.turns[i + 1]);
        let bend = if s * e > 0.0 { s.signum() * s.abs().min(e.abs()) } else { 0.0 };
        let out = 2.0 * t * (1.0 - t) * (bend / 4.0).tan();
        let d = less(b, a);
        [p[0] + d[1] * out, p[1] - d[0] * out]
    }
}

/// Without double points and without the ones in the middle of a straight.
fn tidy(line: &[P2], closed: bool) -> Vec<P2> {
    let size = line.iter().map(|p| gap(*p, line[0])).fold(0.0, f64::max);
    let mut out: Vec<P2> = Vec::new();
    for &p in line {
        if out.last().is_none_or(|q| gap(*q, p) > size * 1e-9) {
            out.push(p);
        }
    }
    while closed && out.len() > 1 && gap(out[0], out[out.len() - 1]) <= size * 1e-9 {
        out.pop();
    }
    let n = out.len();
    let keep = |i: usize| (!closed && (i == 0 || i + 1 == n)) || angle(&out, i).abs() > 1e-6;
    (0..n).filter(|&i| keep(i)).map(|i| out[i]).collect()
}

/// The turn at a point of a ring.
fn angle(ring: &[P2], i: usize) -> f64 {
    let n = ring.len();
    let (a, b) = (less(ring[i], ring[(i + n - 1) % n]), less(ring[(i + 1) % n], ring[i]));
    wedge(a, b).atan2(a[0] * b[0] + a[1] * b[1])
}

fn spans(line: &[P2], closed: bool, idle: &dyn Fn(P2, P2) -> bool) -> Vec<Span> {
    let ring = tidy(line, closed);
    let n = ring.len();
    if n < if closed { 3 } else { 2 } {
        return Vec::new();
    }
    let inner = |i: usize| closed || (i > 0 && i + 1 < n);
    let turns: Vec<f64> = (0..n).map(|i| if inner(i) { angle(&ring, i) } else { 0.0 }).collect();
    let step = |i: usize| gap(ring[i % n], ring[(i + 1) % n]);
    let lone = |i: usize| {
        let t = turns[i];
        let unlike = |j: usize| {
            let u = turns[j % n];
            !inner(j % n) || u.abs() > CORNER || u * t <= 0.0 || u.abs() < t.abs() / 2.0
        };
        t.abs() > BEND && unlike(i + n - 1) && unlike(i + 1)
    };
    let corner = |i: usize| inner(i) && (turns[i].abs() > CORNER || lone(i));
    let knot = |i: usize| {
        if !inner(i) || n < 5 {
            return false;
        }
        let (back, on) = ([step(i + n - 1), step(i + n - 2)], [step(i), step(i + 1)]);
        let longer = |one: f64, two: [f64; 2]| one > LONGER * two[0].max(two[1]);
        longer(back[0], on) || longer(on[0], back)
    };
    let mut stops: Vec<usize> = (0..n).filter(|&i| !inner(i) || corner(i) || knot(i)).collect();
    if stops.is_empty() {
        stops.push(0);
    }
    let count = if closed { stops.len() } else { stops.len() - 1 };
    (0..count)
        .map(|k| {
            let (from, to) = (stops[k], stops[(k + 1) % stops.len()]);
            let to = if to <= from { to + n } else { to };
            let points: Vec<P2> = (from..=to).map(|i| ring[i % n]).collect();
            let whole = count == 1 && closed && !corner(from);
            let last = points.len() - 1;
            let turn = |i: usize| if (i == 0 || i == last) && !whole { 0.0 } else { turns[(from + i) % n] };
            // A ring without a stop counts the turn where it was opened once, half at either end.
            let turns = (0..=last).map(|i| if i == 0 || i == last { turn(i) / 2.0 } else { turn(i) }).collect();
            let idle = points.windows(2).all(|w| idle(w[0], w[1]));
            let blunt = [from, to % n].iter().any(|&i| corner(i) || !inner(i));
            Span { points, turns, sharp: corner(from), blunt, idle }
        })
        .collect()
}

/// How many points each span gets, the start of it counted.
fn dealt(spans: &[Span], count: usize, closed: bool) -> Vec<usize> {
    if spans.is_empty() {
        return Vec::new();
    }
    let total = spans.iter().map(Span::length).sum::<f64>().max(1e-300);
    let mut out: Vec<usize> = spans.iter().map(|s| if s.idle { 1 } else { s.pieces(TAU * 0.28) }).collect();
    let cost = |s: &Span| if s.idle { 0.0 } else { s.length() / total * 8.0 + s.turn() / FRAC_PI_4 };
    let costs: Vec<f64> = spans.iter().map(cost).collect();
    let hungriest = |out: &[usize]| {
        let need = |i: &usize| costs[*i] / out[*i] as f64;
        (0..out.len()).max_by(|a, b| need(a).total_cmp(&need(b)).then(b.cmp(a))).unwrap_or(0)
    };
    let least = if !closed {
        1
    } else if spans.len() == 1 && !spans[0].sharp {
        4
    } else {
        3
    };
    while out.iter().sum::<usize>() < least {
        let i = hungriest(&out);
        out[i] += 1;
    }
    if foursquare(spans) && closed {
        for i in 0..2 {
            let most = out[i].max(out[i + 2]);
            (out[i], out[i + 2]) = (most, most);
        }
        let pairs = |out: &[usize], i: usize| (costs[i] + costs[i + 2]) / out[i] as f64;
        while out.iter().sum::<usize>() + 2 <= count {
            let i = usize::from(pairs(&out, 1) > pairs(&out, 0) * (1.0 + 1e-9));
            out[i] += 1;
            out[i + 2] += 1;
        }
        return out;
    }
    while out.iter().sum::<usize>() < count && costs.iter().any(|c| *c > 0.0) {
        let i = hungriest(&out);
        out[i] += 1;
    }
    out
}

/// Four corners and four sides, which a grid of faces fills.
fn foursquare(spans: &[Span]) -> bool {
    spans.len() == 4 && spans.iter().all(|s| s.sharp && !s.idle)
}

/// What an outline asks for: the fewest points that keep its corners, and how many suit its curves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Need {
    pub least: usize,
    pub usual: usize,
    /// Takes points two at a time.
    pub even: bool,
}

pub fn need(line: &[P2], closed: bool, idle: &dyn Fn(P2, P2) -> bool) -> Need {
    let spans = spans(line, closed, idle);
    let least = dealt(&spans, 0, closed).iter().sum();
    // A pipe bends softly at a corner, a point on the way keeps the straights between two of them straight.
    let straight = if !closed && spans.len() > 1 { 2 } else { 1 };
    let usual: usize = spans.iter().map(|s| if s.idle { 1 } else { s.pieces(FRAC_PI_4 * 1.02).max(straight) }).sum();
    Need { least, usual: usual.max(least), even: closed && foursquare(&spans) }
}

/// The outline with about `count` points. None for one that encloses nothing.
pub fn trace(line: &[P2], count: usize, idle: &dyn Fn(P2, P2) -> bool) -> Option<Loop> {
    let spans = spans(line, true, idle);
    let mut out = Loop { points: Vec::new(), sharp: Vec::new() };
    for (s, n) in spans.iter().zip(dealt(&spans, count, true)) {
        out.points.extend(s.places(n));
        out.sharp.extend((0..n).map(|i| i == 0 && s.sharp));
    }
    (out.points.len() >= 3 && area(&out.points).abs() > 0.0).then_some(out)
}

fn inside(p: P2, ring: &[P2]) -> bool {
    let n = ring.len();
    let past = |i: &usize| {
        let (a, b) = (ring[*i], ring[(i + 1) % n]);
        (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
    };
    (0..n).filter(past).count() % 2 == 1
}

/// Whether outlines cross or a hole is not in the first one, as with too few points for what they run round.
pub fn clashing(loops: &[Loop]) -> bool {
    let mut sides = Vec::new();
    for (k, l) in loops.iter().enumerate() {
        let n = l.points.len();
        sides.extend((0..n).map(|i| {
            let (a, b) = (l.points[i], l.points[(i + 1) % n]);
            (a[0].min(b[0]), a[0].max(b[0]), a, b, (k, i, (i + 1) % n))
        }));
    }
    sides.sort_by(|a, b| a.0.total_cmp(&b.0));
    let stray = |(k, hole): (usize, &Loop)| {
        let others = loops[1..].iter().enumerate().filter(|(j, _)| *j != k);
        !inside(hole.points[0], &loops[0].points) || others.into_iter().any(|(_, o)| inside(hole.points[0], &o.points))
    };
    if loops.iter().skip(1).enumerate().any(stray) {
        return true;
    }
    let split = |a: P2, b: P2, c: P2, d: P2| turn_of(a, b, c) * turn_of(a, b, d) < 0.0;
    sides.iter().enumerate().any(|(i, &(_, end, a, b, (k, s, e)))| {
        sides[i + 1..].iter().take_while(|o| o.0 <= end).any(|&(_, _, c, d, (l, t, f))| {
            let apart = k != l || (s != f && e != t);
            apart && split(a, b, c, d) && split(c, d, a, b)
        })
    })
}

/// A path with about `count` steps. A closed one repeats its first point.
pub fn walk(line: &[P2], count: usize, closed: bool) -> Vec<P2> {
    let spans = spans(line, closed, &|_, _| false);
    let mut out: Vec<P2> = spans.iter().zip(dealt(&spans, count, closed)).flat_map(|(s, n)| s.places(n)).collect();
    if let Some(end) = if closed { out.first().copied() } else { spans.last().map(|s| s.points[s.points.len() - 1]) } {
        out.push(end);
    }
    out
}

/// Raises outlines in the XY plane along Z. The first is the outside, the others are holes in it.
pub fn extrude(loops: &[Loop], height: f64, spans: usize) -> Option<Cage> {
    let spans = spans.max(1);
    built(loops, spans + 1, false, &|p, j| [p[0], p[1], height * j as f64 / spans as f64], &|_| false)
}

/// Turns outlines about Z, their first number is the distance from it. Under a whole turn both ends get a lid.
pub fn lathe(loops: &[Loop], angle: f64, segments: usize) -> Option<Cage> {
    let whole = angle.abs() >= TAU - 1e-9;
    let segments = segments.max(if whole { 3 } else { 1 });
    let place = |p: P2, j: usize| {
        let a = angle.clamp(-TAU, TAU) * j as f64 / segments as f64;
        [p[0] * a.cos(), p[0] * a.sin(), p[1]]
    };
    built(loops, segments + usize::from(!whole), whole, &place, &|p| p[0] == 0.0)
}

fn built(
    loops: &[Loop],
    rows: usize,
    around: bool,
    place: &dyn Fn(P2, usize) -> P3,
    still: &dyn Fn(P2) -> bool,
) -> Option<Cage> {
    let mut loops = loops.to_vec();
    for (k, l) in loops.iter_mut().enumerate() {
        if (area(&l.points) > 0.0) != (k == 0) {
            l.points.reverse();
            l.sharp.reverse();
        }
    }
    let mut flat: Vec<P2> = loops.iter().flat_map(|l| l.points.iter().copied()).collect();
    let mut cage = Cage::default();
    let mut ids: HashMap<(usize, usize), u32> = HashMap::new();
    let mut id = |cage: &mut Cage, flat: &[P2], row: usize, k: usize| {
        let row = if still(flat[k]) { 0 } else { row };
        *ids.entry((row, k)).or_insert_with(|| {
            cage.points.push(place(flat[k], row));
            cage.points.len() as u32 - 1
        })
    };
    let mut creases: HashSet<[u32; 2]> = HashSet::new();
    let mut start = 0;
    for l in &loops {
        let n = l.points.len();
        for j in 0..if around { rows } else { rows - 1 } {
            let next = (j + 1) % rows;
            for i in 0..n {
                let (a, b) = (start + i, start + (i + 1) % n);
                let ways = [(j, a), (j, b), (next, b), (next, a)];
                if still(flat[a]) && still(flat[b]) {
                    continue;
                }
                let mut face: Vec<u32> = ways.iter().map(|&(j, k)| id(&mut cage, &flat, j, k)).collect();
                if l.sharp[i] && face[0] != face[3] {
                    creases.insert(key(face[0], face[3]));
                }
                face.dedup();
                if face[0] == face[face.len() - 1] {
                    face.pop();
                }
                cage.faces.push(face);
            }
        }
        start += n;
    }
    if !around {
        let (more, faces) = lid(&loops)?;
        flat.extend(more);
        for row in [0, rows - 1] {
            for face in &faces {
                let mut ring: Vec<u32> = face.iter().map(|&k| id(&mut cage, &flat, row, k)).collect();
                if row == 0 {
                    ring.reverse();
                }
                cage.faces.push(ring);
            }
            let mut start = 0;
            for l in &loops {
                let n = l.points.len();
                for i in 0..n {
                    let (a, b) = (start + i, start + (i + 1) % n);
                    creases.insert(key(id(&mut cage, &flat, row, a), id(&mut cage, &flat, row, b)));
                }
                start += n;
            }
        }
    }
    cage.creases = creases.into_iter().collect();
    cage.creases.sort_unstable();
    if cage.volume() < 0.0 {
        cage.flip();
    }
    cage.settle();
    cage.check().is_ok().then_some(cage)
}

/// Faces over the area, by the points of all outlines one after the other and then by the points added inside.
fn lid(loops: &[Loop]) -> Option<(Vec<P2>, Vec<Vec<usize>>)> {
    match loops {
        [one] => grid(one).or_else(|| fan(one)),
        [out, hole] => band(out, hole),
        _ => None,
    }
    .or_else(|| Some((Vec::new(), cut(loops)?)))
}

/// Whether every corner of a face turns the same way, straight ones left out.
fn bulges(face: &[P2], straight: bool) -> bool {
    let n = face.len();
    let size = area(face);
    size > 0.0
        && (0..n).all(|i| {
            let t = turn_of(face[i], face[(i + 1) % n], face[(i + 2) % n]);
            t > size * if straight { -1e-9 } else { 1e-3 }
        })
}

fn grid(l: &Loop) -> Option<(Vec<P2>, Vec<Vec<usize>>)> {
    let n = l.points.len();
    let corners: Vec<usize> = (0..n).filter(|&i| l.sharp[i]).collect();
    let [a, b, c, d] = corners[..] else { return None };
    let (w, h) = (b - a, c - b);
    if d - c != w || n - d + a != h {
        return None;
    }
    let bottom = |i: usize| a + i;
    let right = |j: usize| b + j;
    let top = |i: usize| c + (w - i);
    let left = |j: usize| (d + (h - j)) % n;
    let p = |k: usize| l.points[k];
    let mut more = Vec::new();
    for j in 1..h {
        for i in 1..w {
            let (u, v) = (i as f64 / w as f64, j as f64 / h as f64);
            let across = between(p(left(j)), p(right(j)), u);
            let up = between(p(bottom(i)), p(top(i)), v);
            let flat = between(between(p(a), p(b), u), between(p(d), p(c), u), v);
            more.push([across[0] + up[0] - flat[0], across[1] + up[1] - flat[1]]);
        }
    }
    let at = |i: usize, j: usize| match (i, j) {
        (_, 0) => bottom(i),
        (i, j) if i == w => right(j),
        (i, j) if j == h => top(i),
        (0, j) => left(j),
        (i, j) => n + (j - 1) * (w - 1) + i - 1,
    };
    let place = |k: usize| if k < n { p(k) } else { more[k - n] };
    let mut faces = Vec::new();
    for j in 0..h {
        for i in 0..w {
            let face = vec![at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
            if !bulges(&face.iter().map(|&k| place(k)).collect::<Vec<_>>(), false) {
                return None;
            }
            faces.push(face);
        }
    }
    Some((more, faces))
}

fn fan(l: &Loop) -> Option<(Vec<P2>, Vec<Vec<usize>>)> {
    let n = l.points.len();
    if n < 6 || n % 2 == 1 {
        return bulges(&l.points, true).then(|| (Vec::new(), vec![(0..n).collect()]));
    }
    let middle = [0, 1].map(|k| l.points.iter().map(|p| p[k]).sum::<f64>() / n as f64);
    let size = area(&l.points);
    let seen = |i: usize| turn_of(middle, l.points[i], l.points[(i + 1) % n]) > size * 1e-3 / n as f64;
    if !(0..n).all(seen) {
        return None;
    }
    // A corner in the middle of a face's outer two sides keeps the face square.
    let odd = |k: usize| (k..n).step_by(2).filter(|&i| l.sharp[i]).count();
    let first = usize::from(odd(0) > odd(1));
    let faces = (0..n / 2).map(|i| [0, 1, 2].map(|k| (first + 2 * i + k) % n)).map(|[a, b, c]| vec![a, b, c, n]);
    Some((vec![middle], faces.collect()))
}

/// Square faces between an outline and the one hole in it, when both have as many points.
fn band(out: &Loop, hole: &Loop) -> Option<(Vec<P2>, Vec<Vec<usize>>)> {
    let n = out.points.len();
    if hole.points.len() != n {
        return None;
    }
    let facing = |s: usize, i: usize| (s + n - i % n) % n;
    let reach = |s: usize| (0..n).map(|i| gap(out.points[i], hole.points[facing(s, i)])).sum::<f64>();
    let s = (0..n).min_by(|a, b| reach(*a).total_cmp(&reach(*b)))?;
    let face = |i: usize| [i, (i + 1) % n, n + facing(s, i + 1), n + facing(s, i)];
    let place = |k: usize| if k < n { out.points[k] } else { hole.points[k - n] };
    (0..n).all(|i| bulges(&face(i).map(place), false)).then(|| (Vec::new(), (0..n).map(|i| face(i).to_vec()).collect()))
}

/// Triangles over any area, put together in pairs where that makes a good face.
fn cut(loops: &[Loop]) -> Option<Vec<Vec<usize>>> {
    let points: Vec<P2> = loops.iter().flat_map(|l| l.points.iter().copied()).collect();
    let mut rings = Vec::new();
    let mut start = 0;
    for l in loops {
        rings.push((start, l.points.len()));
        start += l.points.len();
    }
    let holes: Vec<usize> = rings[1..].iter().map(|r| r.0).collect();
    let flat: Vec<f64> = points.iter().flatten().copied().collect();
    let index = earcutr::earcut(&flat, &holes, 2).ok()?;
    let mut faces: Vec<Vec<usize>> = index
        .chunks_exact(3)
        .map(|t| t.to_vec())
        .map(|mut t| {
            if turn_of(points[t[0]], points[t[1]], points[t[2]]) < 0.0 {
                t.reverse();
            }
            t
        })
        .collect();
    evened(&mut faces, &points);
    paired(&mut faces, &points);
    // Points in the middle of a straight are left out by the cut, the side that runs past them takes them in.
    let ring_of = |k: usize| rings.iter().position(|&(s, n)| (s..s + n).contains(&k));
    let sides: HashSet<(usize, usize)> =
        faces.iter().flat_map(|f| (0..f.len()).map(|i| (f[i], f[(i + 1) % f.len()])).collect::<Vec<_>>()).collect();
    for f in &mut faces {
        let mut full = Vec::with_capacity(f.len());
        for i in 0..f.len() {
            let (a, b) = (f[i], f[(i + 1) % f.len()]);
            full.push(a);
            if sides.contains(&(b, a)) {
                continue;
            }
            let ring = ring_of(a)?;
            if ring_of(b) != Some(ring) {
                return None;
            }
            let (s, n) = rings[ring];
            let mut k = a;
            loop {
                k = s + (k - s + 1) % n;
                if k == b {
                    break;
                }
                full.push(k);
            }
        }
        *f = full;
    }
    Some(faces)
}

/// Turns sides shared by two triangles until no triangle is narrower than it has to be (Delaunay).
fn evened(faces: &mut [Vec<usize>], points: &[P2]) {
    let bend = |at: usize, a: usize, b: usize| {
        let (at, a, b) = (points[at], points[a], points[b]);
        let along = (a[0] - at[0]) * (b[0] - at[0]) + (a[1] - at[1]) * (b[1] - at[1]);
        let size = (gap(at, a) * gap(at, b)).max(1e-300);
        (turn_of(at, a, b) / size, along / size)
    };
    let turns = |a: usize, b: usize, c: usize| bend(b, c, a).0 > 1e-9;
    for _ in 0..points.len() {
        let mut by: HashMap<(usize, usize), usize> = HashMap::new();
        for (k, f) in faces.iter().enumerate() {
            by.extend((0..3).map(|i| ((f[i], f[(i + 1) % 3]), k)));
        }
        let mut touched = vec![false; faces.len()];
        for k in 0..faces.len() {
            for i in 0..3 {
                let [a, b, c] = [0, 1, 2].map(|j| faces[k][(i + j) % 3]);
                let Some(&other) = by.get(&(b, a)).filter(|o| !touched[k] && !touched[**o]) else { continue };
                let Some(&d) = faces[other].iter().find(|v| **v != a && **v != b) else { continue };
                let ((sc, cc), (sd, cd)) = (bend(c, a, b), bend(d, b, a));
                if sc * cd + cc * sd < -1e-9 && turns(a, d, c) && turns(d, b, c) {
                    faces[k] = vec![a, d, c];
                    faces[other] = vec![d, b, c];
                    touched[k] = true;
                    touched[other] = true;
                }
            }
        }
        if !touched.contains(&true) {
            break;
        }
    }
}

fn paired(faces: &mut Vec<Vec<usize>>, points: &[P2]) {
    let mut by: HashMap<(usize, usize), usize> = HashMap::new();
    for (k, f) in faces.iter().enumerate() {
        (0..3).for_each(|i| {
            by.insert((f[i], f[(i + 1) % 3]), k);
        });
    }
    let mut found: Vec<(f64, usize, usize, Vec<usize>)> = Vec::new();
    for (k, f) in faces.iter().enumerate() {
        for i in 0..3 {
            let (a, b, c) = (f[i], f[(i + 1) % 3], f[(i + 2) % 3]);
            let Some(&other) = by.get(&(b, a)).filter(|o| **o > k) else { continue };
            let Some(&d) = faces[other].iter().find(|v| **v != a && **v != b) else { continue };
            let four = [a, d, b, c];
            let at = four.map(|v| points[v]);
            // The narrowest corner says how good the face is.
            let worst = (0..4)
                .map(|i| {
                    let (p, q, r) = (at[i], at[(i + 1) % 4], at[(i + 2) % 4]);
                    turn_of(p, q, r) / (gap(p, q) * gap(q, r)).max(1e-300)
                })
                .fold(f64::MAX, f64::min);
            if worst > 0.25 {
                found.push((worst, k, other, four.to_vec()));
            }
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    let mut gone = HashSet::new();
    for (_, a, b, four) in found {
        if !gone.contains(&a) && !gone.contains(&b) {
            gone.extend([a, b]);
            faces[a] = four;
            faces[b].clear();
        }
    }
    faces.retain(|f| !f.is_empty());
}
