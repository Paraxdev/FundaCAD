//! Joins the overlapping contours variable fonts draw a letter with. Segments are cut where they meet, a piece stays
//! when the nonzero rule fills one side of it only, and the pieces are walked back into loops of exact curves.

use super::{Contour, Glyph, Seg, P};

const CHORDS: u32 = 16;

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

fn cross(a: P, b: P) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn dist(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn mix(a: P, b: P, t: f64) -> P {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// A segment with its start, and the box of its control points, which holds the curve.
#[derive(Clone, Copy)]
struct Piece {
    s: P,
    seg: Seg,
    lo: P,
    hi: P,
}

impl Piece {
    fn new(s: P, seg: Seg) -> Piece {
        let (mut lo, mut hi) = (s, s);
        let mut add = |p: P| {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        };
        match seg {
            Seg::Line(e) => add(e),
            Seg::Quad(c, e) => [c, e].into_iter().for_each(&mut add),
            Seg::Cubic(a, b, e) => [a, b, e].into_iter().for_each(&mut add),
        }
        Piece { s, seg, lo, hi }
    }

    fn at(&self, t: f64) -> P {
        self.seg.at(self.s, t)
    }

    fn slope(&self, t: f64) -> P {
        let h = 1e-4;
        let (a, b) = ((t - h).max(0.0), (t + h).min(1.0));
        let d = sub(self.at(b), self.at(a));
        [d[0] / (b - a), d[1] / (b - a)]
    }

    fn near(&self, o: &Piece, tol: f64) -> bool {
        (0..2).all(|k| self.lo[k] <= o.hi[k] + tol && o.lo[k] <= self.hi[k] + tol)
    }

    /// The control points up to `t`, and from there on.
    fn split(&self, t: f64) -> (Piece, Piece) {
        let s = self.s;
        match self.seg {
            Seg::Line(e) => {
                let m = mix(s, e, t);
                (Piece::new(s, Seg::Line(m)), Piece::new(m, Seg::Line(e)))
            }
            Seg::Quad(c, e) => {
                let (a, b) = (mix(s, c, t), mix(c, e, t));
                let m = mix(a, b, t);
                (Piece::new(s, Seg::Quad(a, m)), Piece::new(m, Seg::Quad(b, e)))
            }
            Seg::Cubic(c1, c2, e) => {
                let (a, b, c) = (mix(s, c1, t), mix(c1, c2, t), mix(c2, e, t));
                let (d, f) = (mix(a, b, t), mix(b, c, t));
                let m = mix(d, f, t);
                (Piece::new(s, Seg::Cubic(a, d, m)), Piece::new(m, Seg::Cubic(f, c, e)))
            }
        }
    }

    fn between(&self, t0: f64, t1: f64) -> Piece {
        let tail = if t0 > 0.0 { self.split(t0).1 } else { *self };
        if t1 < 1.0 {
            tail.split((t1 - t0) / (1.0 - t0)).0
        } else {
            tail
        }
    }

    fn with_ends(&self, s: P, e: P) -> Piece {
        let seg = match self.seg {
            Seg::Line(_) => Seg::Line(e),
            Seg::Quad(c, _) => Seg::Quad(c, e),
            Seg::Cubic(a, b, _) => Seg::Cubic(a, b, e),
        };
        Piece::new(s, seg)
    }

    fn reversed(&self) -> Piece {
        let e = self.seg.end();
        let seg = match self.seg {
            Seg::Line(_) => Seg::Line(self.s),
            Seg::Quad(c, _) => Seg::Quad(c, self.s),
            Seg::Cubic(a, b, _) => Seg::Cubic(b, a, self.s),
        };
        Piece::new(e, seg)
    }

    fn chords(&self) -> u32 {
        if matches!(self.seg, Seg::Line(_)) {
            1
        } else {
            CHORDS
        }
    }

    /// The parameter of the point nearest to `p`, when that is within `tol`.
    fn foot(&self, p: P, tol: f64) -> Option<f64> {
        if (0..2).any(|k| p[k] < self.lo[k] - tol || p[k] > self.hi[k] + tol) {
            return None;
        }
        let n = self.chords();
        let mut best = (f64::INFINITY, 0.0);
        for i in 0..n {
            let (t0, t1) = (f64::from(i) / f64::from(n), f64::from(i + 1) / f64::from(n));
            let (a, b) = (self.at(t0), self.at(t1));
            let ab = sub(b, a);
            let u = (dot(sub(p, a), ab) / dot(ab, ab).max(f64::MIN_POSITIVE)).clamp(0.0, 1.0);
            let d = dist(p, mix(a, b, u));
            if d < best.0 {
                best = (d, t0 + (t1 - t0) * u);
            }
        }
        let mut t = best.1;
        for _ in 0..8 {
            let d = self.slope(t);
            t = (t + dot(sub(p, self.at(t)), d) / dot(d, d).max(f64::MIN_POSITIVE)).clamp(0.0, 1.0);
        }
        (dist(p, self.at(t)) <= tol).then_some(t)
    }

    /// Where two segments cross, a parameter on each. Chords find the crossing, Newton puts it on the curves.
    fn crossings(&self, o: &Piece, tol: f64) -> Vec<(f64, f64)> {
        let (n, m) = (self.chords(), o.chords());
        let run = |p: &Piece, n: u32| (0..=n).map(|i| p.at(f64::from(i) / f64::from(n))).collect::<Vec<P>>();
        let (ps, qs) = (run(self, n), run(o, m));
        let mut out = Vec::new();
        for (i, a) in ps.windows(2).enumerate() {
            for (j, b) in qs.windows(2).enumerate() {
                let (r, s, w) = (sub(a[1], a[0]), sub(b[1], b[0]), sub(b[0], a[0]));
                let det = cross(r, s);
                if det.abs() < 1e-12 * dot(r, r).sqrt() * dot(s, s).sqrt() || det == 0.0 {
                    continue;
                }
                let (t, u) = (cross(w, s) / det, cross(w, r) / det);
                let span = -0.05..=1.05;
                if !span.contains(&t) || !span.contains(&u) {
                    continue;
                }
                #[allow(clippy::cast_precision_loss)]
                let (mut t, mut u) = ((i as f64 + t) / f64::from(n), (j as f64 + u) / f64::from(m));
                for _ in 0..12 {
                    let (dt, du) = (self.slope(t.clamp(0.0, 1.0)), o.slope(u.clamp(0.0, 1.0)));
                    let gap = sub(o.at(u), self.at(t));
                    let det = cross(dt, du);
                    if det == 0.0 {
                        break;
                    }
                    t += cross(gap, du) / det;
                    u += cross(gap, dt) / det;
                }
                let (t, u) = (t.clamp(0.0, 1.0), u.clamp(0.0, 1.0));
                if dist(self.at(t), o.at(u)) <= tol {
                    out.push((t, u));
                }
            }
        }
        out
    }

    /// Signed crossings of the ray from `p` to the right.
    fn winding(&self, p: P) -> i32 {
        if p[1] < self.lo[1] || p[1] > self.hi[1] || p[0] > self.hi[0] {
            return 0;
        }
        let mut ts = self.seg.turns(self.s);
        ts.extend([0.0, 1.0]);
        ts.sort_by(f64::total_cmp);
        let mut n = 0;
        for w in ts.windows(2) {
            let (a, b) = (self.at(w[0]), self.at(w[1]));
            let up = a[1] <= p[1];
            if up == (b[1] <= p[1]) {
                continue;
            }
            let (mut lo, mut hi) = (w[0], w[1]);
            for _ in 0..50 {
                let m = f64::midpoint(lo, hi);
                if (self.at(m)[1] <= p[1]) == up {
                    lo = m;
                } else {
                    hi = m;
                }
            }
            if self.at(lo)[0] > p[0] {
                n += if up { 1 } else { -1 };
            }
        }
        n
    }
}

/// A kept piece between two nodes, the ink on its left, with the part of the source segment it is.
struct Edge {
    piece: Piece,
    from: usize,
    to: usize,
    source: (usize, f64, f64),
}

fn node(nodes: &mut Vec<P>, p: P, tol: f64) -> usize {
    if let Some(i) = nodes.iter().position(|q| dist(*q, p) <= tol) {
        return i;
    }
    nodes.push(p);
    nodes.len() - 1
}

/// The glyph with its overlaps joined, itself when it has none or when the pieces do not close.
pub fn joined(g: Glyph) -> Glyph {
    let Some([x0, y0, x1, y1]) = super::bbox_of(std::slice::from_ref(&g)) else {
        return g;
    };
    let size = (x1 - x0).hypot(y1 - y0);
    for rel in [1e-6, 1e-5, 1e-7, 1e-8] {
        match try_join(&g, size * rel) {
            Joined::Same => return g,
            Joined::New(contours) => return Glyph { contours },
            Joined::Broken => {}
        }
    }
    g
}

enum Joined {
    Same,
    New(Vec<Contour>),
    Broken,
}

fn try_join(g: &Glyph, tol: f64) -> Joined {
    let all: Vec<Piece> = g.contours.iter().flat_map(|c| c.pieces().map(|(s, seg)| Piece::new(s, *seg))).collect();
    let mut cuts: Vec<Vec<f64>> = vec![vec![0.0, 1.0]; all.len()];
    for i in 0..all.len() {
        for j in 0..all.len() {
            if i == j || !all[i].near(&all[j], tol) {
                continue;
            }
            cuts[i].extend([all[j].s, all[j].seg.end()].into_iter().filter_map(|p| all[i].foot(p, tol)));
            if i < j {
                for (t, u) in all[i].crossings(&all[j], tol) {
                    cuts[i].push(t);
                    cuts[j].push(u);
                }
            }
        }
    }

    let mut nodes: Vec<P> = Vec::new();
    // Contour corners first, so a cut beside one lands on it.
    for p in &all {
        node(&mut nodes, p.s, tol * 4.0);
    }
    let mut edges: Vec<Edge> = Vec::new();
    let mut dropped = false;
    for (i, (p, ts)) in all.iter().zip(&mut cuts).enumerate() {
        ts.sort_by(f64::total_cmp);
        let mut stops: Vec<(f64, usize)> = Vec::new();
        for &t in ts.iter() {
            let n = node(&mut nodes, p.at(t), tol * 4.0);
            if stops.last().map_or(true, |s| s.1 != n) {
                stops.push((t, n));
            }
        }
        for w in stops.windows(2) {
            let ((t0, from), (t1, to)) = (w[0], w[1]);
            let piece = p.between(t0, t1).with_ends(nodes[from], nodes[to]);
            let mid = piece.at(0.5);
            let twin = edges.iter().any(|e| {
                let ends = (e.from, e.to);
                (ends == (from, to) || ends == (to, from)) && dist(e.piece.at(0.5), mid) <= tol * 8.0
            });
            let d = piece.slope(0.5);
            let off = tol * 8.0 / dot(d, d).sqrt().max(f64::MIN_POSITIVE);
            let filled = |side: f64| {
                let q = [mid[0] - d[1] * off * side, mid[1] + d[0] * off * side];
                all.iter().map(|a| a.winding(q)).sum::<i32>() != 0
            };
            match (filled(1.0), filled(-1.0)) {
                (l, r) if l == r || twin => dropped = true,
                (true, _) => edges.push(Edge { piece, from, to, source: (i, t0, t1) }),
                _ => edges.push(Edge { piece: piece.reversed(), from: to, to: from, source: (i, t1, t0) }),
            }
        }
    }
    if !dropped {
        return Joined::Same;
    }
    walk(&edges, tol).map_or(Joined::Broken, Joined::New)
}

/// The loops the edges make. Where several leave a node, the one that bounds the same ink is taken.
fn walk(edges: &[Edge], tol: f64) -> Option<Vec<Contour>> {
    let mut used = vec![false; edges.len()];
    let mut out = Vec::new();
    for first in 0..edges.len() {
        if used[first] {
            continue;
        }
        used[first] = true;
        let mut path = vec![first];
        while edges[path[path.len() - 1]].to != edges[first].from {
            let last = &edges[path[path.len() - 1]];
            let end = last.piece.seg.end();
            let back = sub(last.piece.at(0.98), end);
            let turn = |e: &Edge| {
                let d = sub(e.piece.at(0.02), end);
                let a = cross(d, back).atan2(dot(d, back));
                if a <= 0.0 {
                    a + std::f64::consts::TAU
                } else {
                    a
                }
            };
            let next = (0..edges.len())
                .filter(|&k| !used[k] && edges[k].from == last.to)
                .min_by(|&a, &b| turn(&edges[a]).total_cmp(&turn(&edges[b])))?;
            used[next] = true;
            path.push(next);
        }
        out.push(contour(edges, &path, tol)?);
    }
    (!out.is_empty()).then_some(out)
}

/// One loop, with the cuts taken out again that nothing meets any more.
fn contour(edges: &[Edge], path: &[usize], tol: f64) -> Option<Contour> {
    let mut run: Vec<(Piece, (usize, f64, f64))> = Vec::new();
    let mergeable = |a: &(Piece, (usize, f64, f64)), b: &(Piece, (usize, f64, f64))| {
        let (p, q) = (&a.0, &b.0);
        if let (Seg::Line(m), Seg::Line(e)) = (p.seg, q.seg) {
            let (u, v) = (sub(m, p.s), sub(e, p.s));
            return dot(u, sub(e, m)) > 0.0 && cross(u, v).abs() <= tol * 4.0 * dot(v, v).sqrt();
        }
        a.1 .0 == b.1 .0 && (a.1 .2 - b.1 .1).abs() < 1e-12
    };
    let merge = |a: &(Piece, (usize, f64, f64)), b: &(Piece, (usize, f64, f64))| {
        let (p, q) = (&a.0, &b.0);
        let source = (a.1 .0, a.1 .1, b.1 .2);
        if matches!(p.seg, Seg::Line(_)) {
            return (Piece::new(p.s, Seg::Line(q.seg.end())), source);
        }
        // The two halves share the tangent at the cut, so the outer controls lie past it by the cut's share.
        let share = (a.1 .2 - a.1 .1) / (b.1 .2 - a.1 .1);
        let out = |s: P, c: P| mix(s, c, 1.0 / share);
        let back = |e: P, c: P| mix(e, c, 1.0 / (1.0 - share));
        let seg = match (p.seg, q.seg) {
            (Seg::Quad(c, _), Seg::Quad(_, e)) => Seg::Quad(out(p.s, c), e),
            (Seg::Cubic(c1, ..), Seg::Cubic(_, c2, e)) => Seg::Cubic(out(p.s, c1), back(e, c2), e),
            _ => q.seg,
        };
        (Piece::new(p.s, seg), source)
    };
    for &k in path {
        let next = (edges[k].piece, edges[k].source);
        match run.last_mut() {
            Some(last) if mergeable(last, &next) => *last = merge(last, &next),
            _ => run.push(next),
        }
    }
    if run.len() > 2 && mergeable(&run[run.len() - 1], &run[0]) {
        let last = run.pop()?;
        run[0] = merge(&last, &run[0]);
    }
    let start = run.first()?.0.s;
    Some(Contour { start, segs: run.into_iter().map(|(p, _)| p.seg).collect() })
}
