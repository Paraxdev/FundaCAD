//! FundaCAD 1's region.ts arrangement: curves that cross split into the cells the engine's subdivide makes, and a
//! sketch on a face is cut again where the model under it ends, so an area shown is an area that builds.

#[cfg(test)]
#[path = "arrange_tests.rs"]
mod tests;

use std::collections::{HashMap, HashSet};

use glam::DVec2;

use super::regions::contains;

const EPS: f64 = 1e-4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seg(pub DVec2, pub DVec2);

#[derive(Clone, Copy, Debug)]
struct Box2 {
    lo: DVec2,
    hi: DVec2,
}

impl Box2 {
    fn of(segs: &[Seg]) -> Self {
        segs.iter().fold(Box2 { lo: DVec2::MAX, hi: DVec2::MIN }, |b, s| Box2 {
            lo: b.lo.min(s.0).min(s.1),
            hi: b.hi.max(s.0).max(s.1),
        })
    }
    fn meets(&self, o: &Box2) -> bool {
        self.near(o, EPS)
    }
    fn near(&self, o: &Box2, gap: f64) -> bool {
        self.lo.x <= o.hi.x + gap && o.lo.x <= self.hi.x + gap && self.lo.y <= o.hi.y + gap && o.lo.y <= self.hi.y + gap
    }
}

/// One curve's segments, so a curve never splits against itself.
#[derive(Clone)]
pub struct Group {
    segs: Vec<Seg>,
    bx: Box2,
    /// How far a point may sit off a segment and still touch it.
    tol: f64,
}

impl Group {
    /// A polyline of straight edges, closed ones repeating their first point last.
    pub fn of(pts: &[DVec2]) -> Self {
        let segs: Vec<Seg> = pts.windows(2).map(|w| Seg(w[0], w[1])).collect();
        Group { bx: Box2::of(&segs), segs, tol: EPS }
    }

    /// A sampled circle, arc or spline. A line ending on the true curve sits up to the sag off its chords, about
    /// 1.2 % of a chord for the 64 gon a circle is drawn with, and must still split it as the engine's exact curve does.
    pub fn curved(pts: &[DVec2]) -> Self {
        let mut g = Self::of(pts);
        g.tol = g.segs.iter().map(|s| 0.02 * s.0.distance(s.1)).fold(EPS, f64::max);
        g
    }
}

/// Strictly inside both spans and not parallel.
fn cross(a: Seg, b: Seg) -> Option<DVec2> {
    let (r, s) = (a.1 - a.0, b.1 - b.0);
    let denom = r.perp_dot(s);
    if denom.abs() < 1e-12 {
        return None;
    }
    let q = b.0 - a.0;
    let (t, u) = (q.perp_dot(s) / denom, q.perp_dot(r) / denom);
    let e = 1e-6;
    (t > e && t < 1.0 - e && u > e && u < 1.0 - e).then(|| a.0 + r * t)
}

/// A point touching the interior of `s`, a T join the engine splits at too.
fn on_interior(p: DVec2, s: Seg, tol: f64) -> bool {
    let r = s.1 - s.0;
    let len2 = r.length_squared();
    if len2 < 1e-18 {
        return false;
    }
    let t = (p - s.0).dot(r) / len2;
    t > 1e-6 && t < 1.0 - 1e-6 && (s.0 + r * t).distance_squared(p) <= tol * tol
}

/// Whether more than two edges meet at one point, as pattern copies about a shared centre or side by side do, where
/// the chain walk stops and only the arrangement finds the cells.
fn junction(groups: &[Group]) -> bool {
    let key = |p: DVec2| ((p.x / EPS).round() as i64, (p.y / EPS).round() as i64);
    let mut ends: HashMap<(i64, i64), u32> = HashMap::new();
    groups.iter().flat_map(|g| &g.segs).filter(|s| key(s.0) != key(s.1)).flat_map(|s| [s.0, s.1]).any(|p| {
        let n = ends.entry(key(p)).or_default();
        *n += 1;
        *n > 2
    })
}

/// More pairs of segments than this take seconds to compare, a mistyped pattern of copies over each other minutes.
const MOST_PAIRS: usize = 100_000_000;

/// Whether so many curves lie over each other that their crossings are not worth the wait.
pub fn dense(groups: &[Group]) -> bool {
    let mut pairs = 0;
    groups.iter().enumerate().any(|(i, gi)| {
        let over = groups[i + 1..].iter().filter(|gj| gi.bx.meets(&gj.bx));
        pairs += gi.segs.len() * over.map(|gj| gj.segs.len()).sum::<usize>();
        pairs > MOST_PAIRS
    })
}

/// Whether two curves cross, one ends on another, or more than two meet at a point, where joining at shared ends
/// alone misses a cell.
pub fn crossing(groups: &[Group]) -> bool {
    junction(groups)
        || groups.iter().enumerate().any(|(i, gi)| {
            groups[i + 1..].iter().filter(|gj| gi.bx.meets(&gj.bx)).any(|gj| {
                gi.segs.iter().any(|&a| {
                    gj.segs.iter().any(|&b| {
                        cross(a, b).is_some()
                            || on_interior(b.0, a, gi.tol)
                            || on_interior(b.1, a, gi.tol)
                            || on_interior(a.0, b, gj.tol)
                            || on_interior(a.1, b, gj.tol)
                    })
                })
            })
        })
}

/// Every segment split where another curve crosses it or ends on it.
pub fn planarize(groups: &[Group]) -> Vec<Seg> {
    let mut out = Vec::new();
    for (i, gi) in groups.iter().enumerate() {
        let near: Vec<&Group> =
            groups.iter().enumerate().filter(|(j, gj)| *j != i && gi.bx.meets(&gj.bx)).map(|(_, gj)| gj).collect();
        for &a in &gi.segs {
            let bx = Box2::of(&[a]);
            let r = a.1 - a.0;
            let len2 = r.length_squared();
            let mut cuts: Vec<(f64, DVec2)> = Vec::new();
            let mut add = |p: DVec2| cuts.push(((p - a.0).dot(r) / len2, p));
            for gj in &near {
                for &b in gj.segs.iter().filter(|b| bx.near(&Box2::of(std::slice::from_ref(*b)), gi.tol)) {
                    if let Some(p) = cross(a, b) {
                        add(p);
                    }
                    for p in [b.0, b.1] {
                        if on_interior(p, a, gi.tol) {
                            add(p);
                        }
                    }
                }
            }
            if cuts.is_empty() {
                out.push(a);
                continue;
            }
            cuts.sort_by(|x, y| x.0.total_cmp(&y.0));
            let mut from = a.0;
            for (_, p) in cuts.into_iter().chain([(1.0, a.1)]) {
                if (p - from).abs().max_element() > EPS {
                    out.push(Seg(from, p));
                    from = p;
                }
            }
        }
    }
    out
}

fn signed_area(l: &[DVec2]) -> f64 {
    (0..l.len()).map(|i| l[(i + l.len() - 1) % l.len()].perp_dot(l[i])).sum::<f64>() / 2.0
}

/// The bounded faces of the segments' arrangement, counter clockwise, by a half edge walk that holds at junctions.
pub fn trace(segs: &[Seg]) -> Vec<Vec<DVec2>> {
    let key = |p: DVec2| ((p.x / EPS).round() as i64, (p.y / EPS).round() as i64);
    let mut nodes: HashMap<(i64, i64), DVec2> = HashMap::new();
    // Twins sit side by side, so the twin of half edge i is i ^ 1.
    let mut he: Vec<((i64, i64), (i64, i64), f64)> = Vec::new();
    let mut seen = HashSet::new();
    for s in segs {
        let (a, b) = (key(s.0), key(s.1));
        if a == b || !seen.insert(if a < b { (a, b) } else { (b, a) }) {
            continue;
        }
        let (pa, pb) = (*nodes.entry(a).or_insert(s.0), *nodes.entry(b).or_insert(s.1));
        he.push((a, b, (pb - pa).to_angle()));
        he.push((b, a, (pa - pb).to_angle()));
    }
    if he.len() < 6 {
        return Vec::new();
    }
    let mut out_of: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, h) in he.iter().enumerate() {
        out_of.entry(h.0).or_default().push(i);
    }
    for v in out_of.values_mut() {
        v.sort_by(|&i, &j| he[i].2.total_cmp(&he[j].2));
    }
    let next = |i: usize| -> usize {
        let around = &out_of[&he[i].1];
        let pos = around.iter().position(|&k| k == i ^ 1).expect("a twin leaves the node");
        around[(pos + around.len() - 1) % around.len()]
    };
    let mut visited = vec![false; he.len()];
    let mut loops = Vec::new();
    for s in 0..he.len() {
        if visited[s] {
            continue;
        }
        let mut face = Vec::new();
        let mut cur = s;
        while !visited[cur] && face.len() <= he.len() {
            visited[cur] = true;
            face.push(cur);
            cur = next(cur);
        }
        if cur != s || face.len() < 3 {
            continue;
        }
        let pts: Vec<DVec2> = face.iter().map(|&h| nodes[&he[h].0]).collect();
        if signed_area(&pts) > EPS {
            loops.push(pts);
        }
    }
    loops
}

/// A point of the material between `outline` and its `holes`, on the widest scanline gap, never a guess.
pub fn material_point(outline: &[DVec2], holes: &[&Vec<DVec2>]) -> Option<DVec2> {
    let (lo, hi) = outline.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| (lo.min(p.y), hi.max(p.y)));
    let ok = |p: DVec2| contains(outline, p) && !holes.iter().any(|h| contains(h, p));
    let mut best: Option<(f64, DVec2)> = None;
    for k in 1..16 {
        let y = lo + (hi - lo) * k as f64 / 16.0;
        let mut xs: Vec<f64> = std::iter::once(outline)
            .chain(holes.iter().map(|h| h.as_slice()))
            .flat_map(|ring| {
                (0..ring.len()).filter_map(move |i| {
                    let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                    ((a.y > y) != (b.y > y)).then(|| (b.x - a.x) * (y - a.y) / (b.y - a.y) + a.x)
                })
            })
            .collect();
        xs.sort_by(f64::total_cmp);
        for w in xs.windows(2) {
            let p = DVec2::new((w[0] + w[1]) / 2.0, y);
            if best.is_none_or(|(g, _)| w[1] - w[0] > g) && ok(p) {
                best = Some((w[1] - w[0], p));
            }
        }
    }
    best.map(|(_, p)| p)
}

fn area(l: &[DVec2]) -> f64 {
    signed_area(l).abs()
}

/// The sketch's cells cut again along the model's `cuts`, keeping those whose material lies in the sketch's own
/// `loops`. None when no cut reaches the sketch, or the cut would lose a profile.
pub fn split_by_footprint(groups: &[Group], loops: &[Vec<DVec2>], cuts: &[Vec<DVec2>]) -> Option<Vec<Vec<DVec2>>> {
    if groups.is_empty() || loops.is_empty() {
        return None;
    }
    let reach = groups.iter().map(|g| g.bx).reduce(|a, b| Box2 { lo: a.lo.min(b.lo), hi: a.hi.max(b.hi) })?;
    let cut_groups: Vec<Group> = cuts
        .iter()
        .filter_map(|line| {
            let segs: Vec<Seg> = line
                .windows(2)
                .map(|w| Seg(w[0], w[1]))
                .filter(|s| Box2::of(std::slice::from_ref(s)).meets(&reach))
                .collect();
            (!segs.is_empty()).then(|| Group { bx: Box2::of(&segs), segs, tol: EPS })
        })
        .collect();
    let all: Vec<Group> = groups.iter().chain(&cut_groups).cloned().collect();
    if cut_groups.is_empty() || dense(&all) {
        return None;
    }
    let cells = trace(&planarize(&all));
    let kept: Vec<Vec<DVec2>> = materials(&cells)
        .into_iter()
        .zip(&cells)
        .filter(|(p, _)| p.is_some_and(|p| loops.iter().any(|l| contains(l, p))))
        .map(|(_, c)| c.clone())
        .collect();
    // Fewer cells than the sketch had alone lost material, which is worse than not splitting.
    (kept.len() >= loops.len()).then_some(kept)
}

/// A point of each cell's own material, outside the cells that lie in it.
fn materials(cells: &[Vec<DVec2>]) -> Vec<Option<DVec2>> {
    let areas: Vec<f64> = cells.iter().map(|c| area(c)).collect();
    // A cell's holes are the cells whose smallest container it is.
    let parent: Vec<Option<usize>> = cells
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let p = material_point(c, &[])?;
            (0..cells.len())
                .filter(|&j| j != i && areas[j] > areas[i] && contains(&cells[j], p))
                .min_by(|&a, &b| areas[a].total_cmp(&areas[b]))
        })
        .collect();
    let point = |(i, c): (usize, &Vec<DVec2>)| {
        let holes: Vec<&Vec<DVec2>> = (0..cells.len()).filter(|&j| parent[j] == Some(i)).map(|j| &cells[j]).collect();
        material_point(c, &holes)
    };
    cells.iter().enumerate().map(point).collect()
}

/// Whether `curves` cut a face between the lines of `outline` in two. A curve that only crosses a hole does not.
pub fn divides(curves: &[Group], outline: &[Group]) -> bool {
    let faces = trace(&planarize(outline));
    let inside = |p: &DVec2| faces.iter().filter(|f| contains(f, *p)).count() % 2 == 1;
    let parts = |cells: &[Vec<DVec2>]| materials(cells).iter().flatten().filter(|p| inside(p)).count();
    let all: Vec<Group> = outline.iter().chain(curves).cloned().collect();
    parts(&trace(&planarize(&all))) > parts(&faces)
}
