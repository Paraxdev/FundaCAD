use crate::cage::{key, sides, Cage, Problem};
use crate::net::{Fan, Net};
use crate::surface::chain;
use crate::vec3::*;
use std::collections::HashSet;
use std::f64::consts::PI;

/// One face of the smooth surface as a bicubic spline over `spans` by `spans` even pieces, clamped at its ends.
#[derive(Clone, Debug)]
pub struct Patch {
    pub spans: usize,
    /// `spans + 3` each way, the first direction runs fastest.
    pub poles: Vec<P3>,
    /// The cage face it belongs to.
    pub face: usize,
}

#[derive(Clone, Debug)]
pub struct Patches {
    pub faces: Vec<Patch>,
    /// The furthest any checked place of a patch lies off the smooth surface.
    pub deviation: f64,
}

const COARSE: usize = 3;
const FINE: usize = 5;
/// More grid places than this in faces that hang together are not worth a closer fit.
const PLACES: usize = 1 << 19;
/// Faces worked on together, so the finest nets of a large cage never all exist at once.
const BATCH: usize = 64;

/// A face whose points all have four edges is one bicubic piece already and comes out exact. Any other is run through
/// a grid of places on the surface, finer until it lies within `tolerance`. None once `stop` says so.
pub fn patches(cage: &Cage, tolerance: f64, stop: &dyn Fn() -> bool) -> Result<Option<Patches>, Problem> {
    let nets = chain(cage, 0)?;
    let base = nets.len() - 1;
    let mut points = vec![cage.points.clone()];
    for i in 0..base {
        points.push(nets[i].refine_points(&points[i]));
    }
    let coarse = &nets[base];
    let owner: Vec<usize> =
        if base == 0 { (0..coarse.faces()).collect() } else { nets[0].face.iter().map(|&f| f as usize).collect() };
    let plain: Vec<bool> = (0..coarse.faces() as u32)
        .map(|f| (0..4).all(|c| matches!(slopes(coarse, &points[base], 4 * f + c), Slopes::Exact(..))))
        .collect();
    let rest: Vec<usize> = (0..coarse.faces()).filter(|&f| !plain[f]).collect();
    let mut faces: Vec<Option<Patch>> = vec![None; coarse.faces()];
    let spots = coarse.settle(&points[base]);
    for f in (0..coarse.faces()).filter(|&f| plain[f]) {
        faces[f] = Some(patch(coarse, &points[base], &spots, f, 0, owner[f]));
    }
    let mut deviation: f64 = 0.0;
    if !rest.is_empty() {
        let around = Around::new(coarse, &points[base]);
        for together in around.groups(&rest) {
            let finest = (COARSE..=FINE).rev().find(|l| together.len() << (2 * l) <= PLACES).unwrap_or(COARSE);
            for level in COARSE..=finest {
                let mut off: f64 = 0.0;
                for batch in together.chunks(BATCH) {
                    if stop() {
                        return Ok(None);
                    }
                    for (made, d) in around.fit(batch, level, &owner) {
                        faces[made.0] = Some(made.1);
                        off = off.max(d);
                    }
                }
                if off <= tolerance || level == finest {
                    deviation = deviation.max(off);
                    break;
                }
            }
        }
    }
    Ok(Some(Patches { faces: faces.into_iter().flatten().collect(), deviation }))
}

/// Cuts parts out of a net. The surface over a face is settled by the faces that touch it, so a part with those
/// around it has exactly the surface of the whole.
struct Around {
    cage: Cage,
    creases: HashSet<[u32; 2]>,
    at: Vec<Vec<usize>>,
}

impl Around {
    fn new(net: &Net, points: &[P3]) -> Around {
        let faces: Vec<Vec<u32>> = net.vert.chunks(4).map(<[u32]>::to_vec).collect();
        let mut at = vec![Vec::new(); points.len()];
        for (f, ring) in faces.iter().enumerate() {
            for &v in ring {
                at[v as usize].push(f);
            }
        }
        let creases = net.edges.iter().zip(&net.sharp).filter(|(_, s)| **s).map(|(e, _)| key(e[0], e[1])).collect();
        Around { cage: Cage { points: points.to_vec(), faces, creases: Vec::new() }, creases, at }
    }

    /// Faces that touch have to be equally fine, or their shared edges would not match.
    fn groups(&self, of: &[usize]) -> Vec<Vec<usize>> {
        let mut open: HashSet<usize> = of.iter().copied().collect();
        let mut out = Vec::new();
        for &first in of {
            if !open.remove(&first) {
                continue;
            }
            let mut group = vec![first];
            let mut i = 0;
            while i < group.len() {
                for &v in &self.cage.faces[group[i]] {
                    group.extend(self.at[v as usize].iter().filter(|f| open.remove(f)));
                }
                i += 1;
            }
            out.push(group);
        }
        out
    }

    fn part(&self, of: &[usize]) -> Cage {
        let mut seen: HashSet<usize> = of.iter().copied().collect();
        let mut faces = of.to_vec();
        for &f in of {
            for &v in &self.cage.faces[f] {
                faces.extend(self.at[v as usize].iter().filter(|f| seen.insert(**f)));
            }
        }
        let mut ids: Vec<u32> = faces.iter().flat_map(|f| self.cage.faces[*f].iter().copied()).collect();
        ids.sort_unstable();
        ids.dedup();
        let own = |v: u32| ids.binary_search(&v).unwrap_or(0) as u32;
        let rings: Vec<Vec<u32>> =
            faces.iter().map(|f| self.cage.faces[*f].iter().map(|v| own(*v)).collect()).collect();
        let sharp = |&(a, b): &(u32, u32)| self.creases.contains(&key(ids[a as usize], ids[b as usize]));
        let creases = rings.iter().flat_map(|r| sides(r)).filter(sharp).map(|(a, b)| key(a, b)).collect();
        Cage { points: ids.iter().map(|v| self.cage.points[*v as usize]).collect(), faces: rings, creases }
    }

    /// The patch of each face and how far it is off.
    fn fit(&self, of: &[usize], level: usize, owner: &[usize]) -> Vec<((usize, Patch), f64)> {
        let part = self.part(of);
        let mut nets = vec![Net::unchecked(&part)];
        let mut points = part.points;
        for _ in 0..level {
            let last = &nets[nets.len() - 1];
            points = last.refine_points(&points);
            let next = last.refine();
            nets.push(next);
        }
        let net = &nets[level];
        let finer = net.refine();
        let spots = finer.settle(&net.refine_points(&points));
        let made = of.iter().enumerate().map(|(i, &f)| {
            let made = patch(net, &points, &spots, i, level, owner[f]);
            let off = made.off(&finer, &spots, i, level + 1);
            ((f, made), off)
        });
        made.collect()
    }
}

type Step = [i32; 2];

/// Where the leaves of a face subdivided `level` times lie in its grid: a corner and the ways its two sides run.
fn leaves(level: usize) -> Vec<(Step, Step, Step)> {
    let mut out = vec![([0, 0], [1, 0], [0, 1])];
    for _ in 0..level {
        out = out
            .into_iter()
            .flat_map(|(o, u, v)| {
                let at = |a: i32, b: i32| [2 * o[0] + a * u[0] + b * v[0], 2 * o[1] + a * u[1] + b * v[1]];
                let minus = |s: Step| [-s[0], -s[1]];
                [(at(0, 0), u, v), (at(2, 0), v, minus(u)), (at(2, 2), minus(u), minus(v)), (at(0, 2), minus(v), u)]
            })
            .collect();
    }
    out
}

fn corners((o, u, v): (Step, Step, Step)) -> [(Step, Step, Step); 4] {
    let at = |a: i32, b: i32| [o[0] + a * u[0] + b * v[0], o[1] + a * u[1] + b * v[1]];
    let minus = |s: Step| [-s[0], -s[1]];
    [(at(0, 0), u, v), (at(1, 0), v, minus(u)), (at(1, 1), minus(u), minus(v)), (at(0, 1), minus(v), u)]
}

/// How the surface leaves a point along the two sides of one corner, per step of the net it is read from.
enum Slopes {
    /// The two slopes and their twist.
    Exact(P3, P3, P3),
    /// Where the surface has no even grid around the point, only directions and how it lies are known.
    Lean { along: [Way; 2], normal: P3 },
}

#[derive(Clone, Copy)]
enum Way {
    Slope(P3),
    Toward(P3),
    Unknown,
}

fn slopes(net: &Net, p: &[P3], k: u32) -> Slopes {
    let v = net.vert[k as usize];
    let at = p[v as usize];
    let probe = net.fan(k, true);
    // One sharp edge that ends here does not split the surface.
    let dart = probe.open && ends_here(&probe);
    let split = net.fixed[v as usize] || (probe.open && !dart);
    let fan = if split { probe } else { net.fan(k, false) };
    let i = fan.at;
    let rim: Vec<P3> = fan.rim.iter().map(|&x| p[x as usize]).collect();
    let far: Vec<P3> = fan.far.iter().map(|&x| p[x as usize]).collect();
    let m = far.len();
    if !split {
        if m == 4 && !dart {
            let e = |j: usize| rim[(i + j) % 4];
            let d = |j: usize| far[(i + j) % 4];
            let slope = |j: usize| {
                let ahead = add(scale(e(j), 4.0), add(d(j), d(j + 3)));
                let behind = add(scale(e(j + 2), 4.0), add(d(j + 1), d(j + 2)));
                scale(sub(ahead, behind), 1.0 / 12.0)
            };
            let twist = scale(sub(add(d(0), d(2)), add(d(1), d(3))), 0.25);
            return Slopes::Exact(slope(0), slope(1), twist);
        }
        let n = m as f64;
        let c = (PI / n).cos();
        let root = (4.0 + c * c).sqrt();
        let toward = |turn: f64| {
            let mut sum = [0.0; 3];
            for j in 0..m {
                let a = 2.0 * PI * j as f64 / n - turn;
                sum = add(sum, scale(rim[j], (1.0 + c / root) * a.cos()));
                sum = add(sum, scale(far[j], (a + PI / n).cos() / root));
            }
            sum
        };
        let turn = |j: usize| 2.0 * PI * j as f64 / n;
        let (a, b) = (toward(turn(i)), toward(turn(i + 1)));
        let normal = unit(cross(toward(0.0), toward(PI / 2.0)));
        return Slopes::Lean { along: [Way::Toward(a), Way::Toward(b)], normal };
    }
    if net.fixed[v as usize] {
        if m == 1 {
            let (a, b) = (sub(rim[0], at), sub(rim[1], at));
            return Slopes::Exact(a, b, sub(sub(far[0], at), add(a, b)));
        }
        let normal = unit((0..m).map(|j| cross(sub(rim[j], at), sub(rim[j + 1], at))).fold([0.0; 3], add));
        let edge = |j: usize| {
            if j == 0 || j == m {
                Way::Slope(sub(rim[j], at))
            } else {
                Way::Unknown
            }
        };
        return Slopes::Lean { along: [edge(i), edge(i + 1)], normal };
    }
    let along = scale(sub(rim[0], rim[m]), 0.5);
    if m == 2 {
        let out = scale(add(add(sub(far[0], rim[0]), sub(far[1], rim[2])), scale(sub(rim[1], at), 4.0)), 1.0 / 6.0);
        let twist = scale(sub(sub(far[0], rim[0]), sub(far[1], rim[2])), 0.5);
        return if i == 0 {
            Slopes::Exact(along, out, twist)
        } else {
            Slopes::Exact(out, scale(along, -1.0), scale(twist, -1.0))
        };
    }
    // Biermann, Levin and Zorin's slope away from a sharp curve with any number of faces on this side.
    let out = if m == 1 {
        sub(add(rim[0], rim[1]), scale(at, 2.0))
    } else {
        let t = PI / m as f64;
        let r = (t.cos() + 1.0) / t.sin();
        let mut sum = scale(at, 4.0 * r * (t.cos() - 1.0));
        sum = add(sum, scale(add(rim[0], rim[m]), -r * (1.0 + 2.0 * t.cos())));
        for (j, d) in far.iter().enumerate() {
            let j = j as f64;
            sum = add(sum, scale(*d, (t * j).sin() + (t * (j + 1.0)).sin()));
        }
        for (j, e) in rim.iter().enumerate().take(m).skip(1) {
            sum = add(sum, scale(*e, 4.0 * (t * j as f64).sin()));
        }
        sum
    };
    let edge = |j: usize| match j {
        0 => Way::Slope(along),
        j if j == m => Way::Slope(scale(along, -1.0)),
        _ => Way::Unknown,
    };
    Slopes::Lean { along: [edge(i), edge(i + 1)], normal: unit(cross(along, out)) }
}

/// Around a single sharp edge the way leads back to the same neighbor.
fn ends_here(fan: &Fan) -> bool {
    fan.rim.len() > 1 && fan.rim[0] == fan.rim[fan.rim.len() - 1]
}

/// `spots` may belong to a finer net, the points of `net` come first in it.
fn patch(net: &Net, p: &[P3], spots: &[P3], face: usize, level: usize, owner: usize) -> Patch {
    let n = 1usize << level;
    let at = |x: usize, y: usize| y * (n + 1) + x;
    let mut grid = vec![[0.0; 3]; (n + 1) * (n + 1)];
    let mut slope = [grid.clone(), grid.clone()];
    let mut twist = grid.clone();
    let mut later = Vec::new();
    for (l, leaf) in leaves(level).into_iter().enumerate() {
        for (c, (o, a, b)) in corners(leaf).into_iter().enumerate() {
            let k = (4 * (face * n * n + l) + c) as u32;
            let (x, y) = (o[0] as usize, o[1] as usize);
            let here = at(x, y);
            grid[here] = spots[net.vert[k as usize] as usize];
            if x > 0 && x < n && y > 0 && y < n {
                continue;
            }
            match slopes(net, p, k) {
                Slopes::Exact(da, db, dab) => {
                    for (way, d) in [(a, da), (b, db)] {
                        slope[usize::from(way[0] == 0)][here] = scale(d, f64::from(way[0] + way[1]));
                    }
                    twist[here] = scale(dab, f64::from((a[0] + a[1]) * (b[0] + b[1])));
                }
                Slopes::Lean { along, normal } => later.push((here, o, [a, b], along, normal)),
            }
        }
    }
    for (here, o, ways, along, normal) in later {
        let spot = |s: i32, t: i32| {
            let x = o[0] + s * ways[0][0] + t * ways[1][0];
            let y = o[1] + s * ways[0][1] + t * ways[1][1];
            grid[at(x as usize, y as usize)]
        };
        let run = [[spot(1, 0), spot(2, 0)], [spot(0, 1), spot(0, 2)]];
        for i in 0..2 {
            let [one, two] = run[i];
            let guess = scale(sub(sub(scale(one, 4.0), scale(grid[here], 3.0)), two), 0.5);
            let d = match along[i] {
                Way::Slope(slope) => slope,
                // How fast it leaves is read off the grid.
                Way::Toward(way) => {
                    let way = unit(way);
                    let least = 0.5 * distance(one, grid[here]);
                    scale(way, dot(guess, way).max(least))
                }
                Way::Unknown => sub(guess, scale(normal, dot(guess, normal))),
            };
            let way = ways[i];
            slope[usize::from(way[0] == 0)][here] = scale(d, f64::from(way[0] + way[1]));
        }
        let bend = add(sub(sub(spot(1, 1), spot(1, 0)), spot(0, 1)), grid[here]);
        twist[here] = scale(bend, f64::from((ways[0][0] + ways[0][1]) * (ways[1][0] + ways[1][1])));
    }
    let w = n + 3;
    let row = |y: usize| run_through(&grid[at(0, y)..=at(n, y)], slope[0][at(0, y)], slope[0][at(n, y)]);
    let rim = |y: usize| run_through(&slope[1][at(0, y)..=at(n, y)], twist[at(0, y)], twist[at(n, y)]);
    let rows: Vec<Vec<P3>> = (0..=n).map(row).collect();
    let (low, high) = (rim(0), rim(n));
    let mut poles = vec![[0.0; 3]; w * w];
    for x in 0..w {
        let column: Vec<P3> = rows.iter().map(|r| r[x]).collect();
        for (y, pole) in run_through(&column, low[x], high[x]).into_iter().enumerate() {
            poles[y * w + x] = pole;
        }
    }
    Patch { spans: n, poles, face: owner }
}

/// The poles of the cubic spline through evenly spaced points with a given slope at each end.
fn run_through(at: &[P3], first: P3, last: P3) -> Vec<P3> {
    let n = at.len() - 1;
    let mut poles = vec![[0.0; 3]; n + 3];
    poles[0] = at[0];
    poles[1] = add(at[0], scale(first, 1.0 / 3.0));
    poles[n + 1] = sub(at[n], scale(last, 1.0 / 3.0));
    poles[n + 2] = at[n];
    if n < 2 {
        return poles;
    }
    // One row per inner knot: three poles have a say there, the outer two of all are known.
    let rows = n - 1;
    let mut diagonal = vec![0.0; rows];
    let mut above = vec![0.0; rows];
    let mut right = vec![[0.0; 3]; rows];
    for j in 1..n {
        let (_, b) = basis(n, j as f64);
        let r = j - 1;
        let (mut low, mid, high) = (b[0], b[1], b[2]);
        let mut value = at[j];
        if j == 1 {
            value = sub(value, scale(poles[1], low));
            low = 0.0;
        }
        if j == n - 1 {
            value = sub(value, scale(poles[n + 1], high));
        }
        let (mut d, mut v) = (mid, value);
        if r > 0 {
            let f = low / diagonal[r - 1];
            d -= f * above[r - 1];
            v = sub(v, scale(right[r - 1], f));
        }
        diagonal[r] = d;
        above[r] = high;
        right[r] = v;
    }
    for r in (0..rows).rev() {
        let mut v = right[r];
        if r + 1 < rows {
            v = sub(v, scale(poles[r + 3], above[r]));
        }
        poles[r + 2] = scale(v, 1.0 / diagonal[r]);
    }
    poles
}

fn knot(n: usize, i: usize) -> f64 {
    i.saturating_sub(3).min(n) as f64
}

/// The four poles that count at `x`, from the first of them on.
fn basis(n: usize, x: f64) -> (usize, [f64; 4]) {
    let span = (x.floor().max(0.0) as usize).min(n - 1) + 3;
    let mut b = [1.0, 0.0, 0.0, 0.0];
    for d in 1..4 {
        let mut kept = 0.0;
        for r in 0..d {
            let (lo, hi) = (knot(n, span + 1 + r - d), knot(n, span + 1 + r));
            let t = b[r] / (hi - lo);
            b[r] = kept + (hi - x) * t;
            kept = (x - lo) * t;
        }
        b[d] = kept;
    }
    (span - 3, b)
}

impl Patch {
    /// `u` and `v` run from 0 to 1.
    pub fn at(&self, u: f64, v: f64) -> P3 {
        let n = self.spans;
        let (i, a) = basis(n, u * n as f64);
        let (j, b) = basis(n, v * n as f64);
        let mut out = [0.0; 3];
        for (y, by) in b.iter().enumerate() {
            for (x, ax) in a.iter().enumerate() {
                out = add(out, scale(self.poles[(j + y) * (n + 3) + i + x], ax * by));
            }
        }
        out
    }

    pub fn normal(&self, u: f64, v: f64) -> P3 {
        let h = 1e-5;
        let (lu, hu) = ((u - h).max(0.0), (u + h).min(1.0));
        let (lv, hv) = ((v - h).max(0.0), (v + h).min(1.0));
        let du = scale(sub(self.at(hu, v), self.at(lu, v)), 1.0 / (hu - lu));
        let dv = scale(sub(self.at(u, hv), self.at(u, lv)), 1.0 / (hv - lv));
        unit(cross(du, dv))
    }

    /// Sliding along the surface is no fault, so only the part across it counts.
    fn off(&self, net: &Net, spots: &[P3], face: usize, level: usize) -> f64 {
        let n = 1usize << level;
        let mut worst: f64 = 0.0;
        for (l, leaf) in leaves(level).into_iter().enumerate() {
            // Its first corner is one the patch runs through anyway.
            for (c, (o, _, _)) in corners(leaf).into_iter().enumerate().skip(1) {
                let (u, v) = (f64::from(o[0]) / n as f64, f64::from(o[1]) / n as f64);
                let spot = spots[net.vert[4 * (face * n * n + l) + c] as usize];
                let gap = sub(spot, self.at(u, v));
                worst = worst.max(dot(gap, self.normal(u, v)).abs());
            }
        }
        worst
    }
}
