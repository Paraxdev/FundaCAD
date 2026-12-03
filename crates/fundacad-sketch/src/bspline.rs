//! Control point B-spline math, FundaCAD 1's bspline.ts: the same curve as the engine's kernel::edge_bspline, both
//! pinned to tests/vectors/bspline.json.

use crate::geom::{v, V};
use crate::model::Entity;

pub const DEFAULT_DEGREE: usize = 3;

/// `degree` and `knots` as stored; `degree()` and `knots()` give the values the curve is built with.
#[derive(Debug, Clone, PartialEq)]
pub struct Bspline {
    pub poles: Vec<V>,
    pub degree: Option<f64>,
    pub closed: bool,
    pub knots: Option<Vec<f64>>,
}

impl Bspline {
    pub fn of(e: &Entity) -> Option<Self> {
        match e {
            Entity::Bspline { poles, degree, closed, knots, .. } => {
                Some(Self { poles: poles.clone(), degree: *degree, closed: *closed, knots: knots.clone() })
            }
            _ => None,
        }
    }

    fn requested_degree(&self) -> usize {
        match self.degree {
            Some(d) if d.is_finite() => d.round().max(1.0) as usize,
            _ => DEFAULT_DEGREE,
        }
    }

    /// The requested degree lowered to fit the pole count, as kernel::bspline_knots does.
    pub fn degree(&self) -> usize {
        self.requested_degree().min(self.poles.len().saturating_sub(1)).max(1)
    }

    pub fn valid(&self) -> bool {
        self.poles.len() >= if self.closed { 3 } else { 2 }
    }

    /// Distinct knots, open n - p + 1 and closed n + 1; stored ones of another count or not strictly increasing
    /// fall back to uniform 0, 1, 2, ...
    pub fn knots(&self) -> Vec<f64> {
        let n = self.poles.len();
        let p = self.degree();
        let m = if self.closed { n + 1 } else { (n + 1).saturating_sub(p) };
        if let Some(k) = &self.knots {
            if k.len() == m && k.iter().all(|x| x.is_finite()) && k.windows(2).all(|w| w[1] > w[0]) {
                return k.clone();
            }
        }
        (0..m).map(|i| i as f64).collect()
    }

    pub fn range(&self) -> (f64, f64) {
        let u = self.knots();
        (u.first().copied().unwrap_or(0.0), u.last().copied().unwrap_or(0.0))
    }

    /// The full knot sequence and the poles it indexes, wrapped for a closed curve.
    fn flat(&self) -> (Vec<f64>, Vec<V>, usize) {
        let p = self.degree();
        let u = self.knots();
        let n = self.poles.len();
        if !self.closed {
            let (a, b) = (u[0], u[u.len() - 1]);
            let t = std::iter::repeat_n(a, p).chain(u.iter().copied()).chain(std::iter::repeat_n(b, p)).collect();
            return (t, self.poles.clone(), p);
        }
        let period = u[n] - u[0];
        let t =
            (n - p..n).map(|j| u[j] - period).chain(u.iter().copied()).chain((1..=p).map(|j| u[j] + period)).collect();
        let poles = self.poles.iter().chain(&self.poles[..p]).copied().collect();
        (t, poles, p)
    }

    /// de Boor evaluation, `x` clamped to the range. Only for a valid curve.
    pub fn point(&self, x: f64) -> V {
        self.eval().point(x)
    }

    fn eval(&self) -> Eval {
        let (t, poles, p) = self.flat();
        Eval { t, poles, p }
    }

    /// Sampled, then refined by golden section between the samples either side of the best one.
    pub fn nearest_param(&self, q: V) -> f64 {
        nearest(&self.eval(), self.range(), self.knots().len(), q)
    }

    pub fn min_poles(&self) -> usize {
        (if self.closed { 3 } else { 2 }).max(self.degree() + 1)
    }

    /// The parameter each pole pulls hardest at, the mean of the `p` knots after it in the flat sequence.
    pub fn greville(&self) -> Vec<f64> {
        if !self.valid() {
            return Vec::new();
        }
        let (t, _, p) = self.flat();
        (0..self.poles.len()).map(|k| t[k + 1..=k + p].iter().sum::<f64>() / p as f64).collect()
    }

    /// Stored knots lose the interior knot nearest the pole's Greville abscissa, so the rest keeps its spacing;
    /// when the count no longer fits (the degree fell with the pole count) they go, uniform again.
    pub fn remove_pole(&self, k: usize) -> Option<Self> {
        let n = self.poles.len();
        if k >= n || n - 1 < self.min_poles() {
            return None;
        }
        let mut poles = self.poles.clone();
        poles.remove(k);
        if self.knots.is_none() {
            return Some(Self { poles, ..self.clone() });
        }
        let u = self.knots();
        let g = self.greville()[k];
        let drop = (1..u.len().saturating_sub(1)).min_by(|&a, &b| (u[a] - g).abs().total_cmp(&(u[b] - g).abs()));
        let knots: Vec<f64> = u.iter().enumerate().filter(|&(j, _)| Some(j) != drop).map(|(_, &x)| x).collect();
        let next = Self { poles, knots: Some(knots.clone()), ..self.clone() };
        if next.knots() == knots {
            return Some(next);
        }
        Some(Self { knots: None, ..next })
    }

    /// Boehm knot insertion: one more pole, the same curve, with the old pole each new one copies (None where it was
    /// blended). None outside the range or within 1e-9 of the span of an existing knot.
    pub fn insert_knot(&self, x: f64) -> Option<(Self, Vec<Option<usize>>)> {
        if !self.valid() {
            return None;
        }
        let u = self.knots();
        let p = self.degree();
        let (a, b) = (u[0], u[u.len() - 1]);
        let tol = 1e-9 * (b - a).abs().max(1.0);
        if !(x > a + tol && x < b - tol) || u.iter().any(|&k| (k - x).abs() <= tol) {
            return None;
        }
        let k = u.windows(2).position(|w| w[0] <= x && x < w[1])?;
        let lerp = |s: V, e: V, f: f64| v((1.0 - f) * s.x + f * e.x, (1.0 - f) * s.y + f * e.y);
        let mut knots = u.clone();
        knots.insert(k + 1, x);
        // A degree the pole count lowered stays lowered, or the extra pole would raise it and the curve would move.
        let degree = if p != self.requested_degree() { Some(p as f64) } else { self.degree };
        let n = self.poles.len();
        let (poles, from): (Vec<V>, Vec<Option<usize>>) = if !self.closed {
            let (t, pl, _) = self.flat();
            (0..=n)
                .map(|i| {
                    if i <= k {
                        (pl[i], Some(i))
                    } else if i > k + p {
                        (pl[i - 1], Some(i - 1))
                    } else {
                        (lerp(pl[i - 1], pl[i], (x - t[i]) / (t[i + p] - t[i])), None)
                    }
                })
                .unzip()
        } else {
            let period = u[n] - u[0];
            let tau = |j: isize| {
                let w = j.div_euclid(n as isize);
                u[(j - w * n as isize) as usize] + w as f64 * period
            };
            let pole = |i: usize| self.poles[i % n];
            let (mut q, mut from): (Vec<V>, Vec<Option<usize>>) =
                (0..=n).map(|i| if i <= k { (pole(i), Some(i)) } else { (pole(i - 1), Some(i - 1)) }).unzip();
            for i in k + 1..=k + p {
                let (lo, hi) = (tau(i as isize - p as isize), tau(i as isize));
                q[i % (n + 1)] = lerp(pole(i + n - 1), pole(i), (x - lo) / (hi - lo));
                from[i % (n + 1)] = None;
            }
            (q, from)
        };
        Some((Self { poles, degree, closed: self.closed, knots: Some(knots) }, from))
    }

    /// At least `segs_per_span` samples per knot span and per polygon leg; a closed curve repeats its first point.
    /// An invalid curve is its poles.
    pub fn polyline(&self, segs_per_span: usize) -> Vec<V> {
        if !self.valid() {
            return self.poles.clone();
        }
        let u = self.knots();
        let spans = (u.len() - 1).max(1);
        let legs = if self.closed { self.poles.len() } else { self.poles.len() - 1 };
        // A high degree on few spans is faceted unless the polygon legs count too.
        let per = segs_per_span.max((segs_per_span * legs).div_ceil(spans));
        let mut out = Vec::with_capacity(spans * per + 1);
        for w in u.windows(2) {
            let (a, b) = (w[0], w[1]);
            out.extend((0..per).map(|s| self.point(a + (b - a) * s as f64 / per as f64)));
        }
        out.push(if self.closed { out[0] } else { self.point(u[u.len() - 1]) });
        out
    }
}

struct Eval {
    t: Vec<f64>,
    poles: Vec<V>,
    p: usize,
}

impl Eval {
    fn point(&self, x: f64) -> V {
        let (t, p) = (&self.t, self.p);
        let m = span(t, p, self.poles.len(), x);
        let mut d: Vec<V> = self.poles[m - p..=m].to_vec();
        for r in 1..=p {
            for j in (r..=p).rev() {
                let (lo, hi) = (t[j + m - p], t[j + 1 + m - r]);
                let a = if hi > lo { (x - lo) / (hi - lo) } else { 0.0 };
                let (s, e) = (d[j - 1], d[j]);
                d[j] = v((1.0 - a) * s.x + a * e.x, (1.0 - a) * s.y + a * e.y);
            }
        }
        d[p]
    }

    /// The p + 1 basis values that are not zero at `x`, for the wrapped poles m - p ..= m (The NURBS Book A2.2).
    fn basis(&self, x: f64) -> (usize, Vec<f64>) {
        let (t, p) = (&self.t, self.p);
        let n = self.poles.len();
        let x = x.clamp(t[p], t[n]);
        let m = span(t, p, n, x);
        let (mut out, mut left, mut right) = (vec![0.0; p + 1], vec![0.0; p + 1], vec![0.0; p + 1]);
        out[0] = 1.0;
        for j in 1..=p {
            left[j] = x - t[m + 1 - j];
            right[j] = t[m + j] - x;
            let mut saved = 0.0;
            for r in 0..j {
                let den = right[r + 1] + left[j - r];
                let tmp = if den != 0.0 { out[r] / den } else { 0.0 };
                out[r] = saved + right[r + 1] * tmp;
                saved = left[j - r] * tmp;
            }
            out[j] = saved;
        }
        (m, out)
    }
}

fn nearest(e: &Eval, (a, b): (f64, f64), knot_count: usize, q: V) -> f64 {
    let n = 64.max(knot_count.saturating_sub(1) * 24);
    let d2 = |x: f64| {
        let c = e.point(x);
        (c.x - q.x).powi(2) + (c.y - q.y).powi(2)
    };
    let (mut best, mut best_d) = (a, f64::INFINITY);
    for i in 0..=n {
        let x = a + (b - a) * i as f64 / n as f64;
        let d = d2(x);
        if d < best_d {
            (best, best_d) = (x, d);
        }
    }
    let step = (b - a) / n as f64;
    let (mut lo, mut hi) = ((best - step).max(a), (best + step).min(b));
    let g = (5f64.sqrt() - 1.0) / 2.0;
    for _ in 0..60 {
        let (x1, x2) = (hi - g * (hi - lo), lo + g * (hi - lo));
        if d2(x1) < d2(x2) {
            hi = x2;
        } else {
            lo = x1;
        }
    }
    (lo + hi) / 2.0
}

/// Gaussian elimination with partial pivoting, two right hand sides; None when singular.
fn solve_linear(mut a: Vec<Vec<f64>>, mut b: Vec<[f64; 2]>) -> Option<Vec<[f64; 2]>> {
    let n = a.len();
    for c in 0..n {
        let piv = (c..n).max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))?;
        if a[piv][c].abs() < 1e-14 {
            return None;
        }
        a.swap(c, piv);
        b.swap(c, piv);
        for r in c + 1..n {
            let f = a[r][c] / a[c][c];
            if f == 0.0 {
                continue;
            }
            for k in c..n {
                a[r][k] -= f * a[c][k];
            }
            for k in 0..2 {
                b[r][k] -= f * b[c][k];
            }
        }
    }
    let mut x = vec![[0.0; 2]; n];
    for r in (0..n).rev() {
        for k in 0..2 {
            let s: f64 = (r + 1..n).fold(b[r][k], |s, c| s - a[r][c] * x[c][k]);
            x[r][k] = s / a[r][r];
        }
    }
    Some(x)
}

/// Least squares poles on uniform knots for ordered samples (a closed curve's do not repeat the first point). An
/// open fit keeps both ends exactly, the rest is close, not exact.
pub fn fit(samples: &[V], n_poles: usize, closed: bool, degree: usize) -> Option<Bspline> {
    if samples.len() < 2 || n_poles < if closed { 3 } else { 2 } {
        return None;
    }
    let ring: Vec<V> = if closed { samples.iter().chain(&samples[..1]).copied().collect() } else { samples.to_vec() };
    let mut cum = vec![0.0];
    for w in ring.windows(2) {
        cum.push(cum[cum.len() - 1] + (w[1].x - w[0].x).hypot(w[1].y - w[0].y));
    }
    let len = cum[cum.len() - 1];
    if !(len > 0.0) {
        return None;
    }
    let mut shape = Bspline { poles: vec![v(0.0, 0.0); n_poles], degree: Some(degree as f64), closed, knots: None };
    let (a, b) = shape.range();
    let mut params: Vec<f64> = cum[..samples.len()].iter().map(|c| a + (b - a) * c / len).collect();
    let last = samples.len() - 1;
    let known: Vec<(usize, V)> = if closed { vec![] } else { vec![(0, samples[0]), (n_poles - 1, samples[last])] };
    let free: Vec<usize> = (0..n_poles).filter(|j| known.iter().all(|k| k.0 != *j)).collect();
    let mut slot = vec![usize::MAX; n_poles];
    for (r, &j) in free.iter().enumerate() {
        slot[j] = r;
    }
    let mut out = None;
    // Chord length is only a first guess, a few rounds of parameter correction follow.
    for _ in 0..5 {
        let e = shape.eval();
        let mut m = vec![vec![0.0; free.len()]; free.len()];
        let mut rhs = vec![[0.0; 2]; free.len()];
        for (s, &x) in params.iter().enumerate() {
            let (span_at, row) = e.basis(x);
            let poles: Vec<(usize, f64)> =
                row.iter().enumerate().map(|(i, &w)| ((span_at - shape.degree() + i) % n_poles, w)).collect();
            let (mut rx, mut ry) = (samples[s].x, samples[s].y);
            for &(j, w) in &poles {
                if let Some((_, q)) = known.iter().find(|k| k.0 == j) {
                    rx -= w * q.x;
                    ry -= w * q.y;
                }
            }
            for &(j, wj) in &poles {
                let r = slot[j];
                if r == usize::MAX {
                    continue;
                }
                for &(l, wl) in &poles {
                    if slot[l] != usize::MAX {
                        m[r][slot[l]] += wj * wl;
                    }
                }
                rhs[r][0] += wj * rx;
                rhs[r][1] += wj * ry;
            }
        }
        let Some(x) = solve_linear(m, rhs) else { return out };
        shape.poles = (0..n_poles)
            .map(|j| match known.iter().find(|k| k.0 == j) {
                Some(&(_, q)) => q,
                None => v(x[slot[j]][0], x[slot[j]][1]),
            })
            .collect();
        let e = shape.eval();
        let knot_count = shape.knots().len();
        for (s, x) in params.iter_mut().enumerate() {
            if closed || (s > 0 && s < last) {
                *x = nearest(&e, (a, b), knot_count, samples[s]);
            }
        }
        out = Some(shape.clone());
    }
    out
}

/// Cubic fits with more and more poles until the worst sample is within 0.2 % of the samples' bounding diagonal,
/// FundaCAD 1's splineToBspline; the last fit tried when none gets there.
pub fn fit_within(samples: &[V], closed: bool, fit_points: usize) -> Option<Bspline> {
    let (lo, hi) = samples
        .iter()
        .fold((v(f64::INFINITY, f64::INFINITY), v(f64::NEG_INFINITY, f64::NEG_INFINITY)), |(lo, hi), q| {
            (v(lo.x.min(q.x), lo.y.min(q.y)), v(hi.x.max(q.x), hi.y.max(q.y)))
        });
    let size = (hi.x - lo.x).hypot(hi.y - lo.y);
    let size = if size > 0.0 { size } else { 1.0 };
    let mut out = None;
    let mut n = 4.max(fit_points + 1);
    while n <= 60.min(4 * fit_points + 4) {
        if let Some(f) = fit(samples, n, closed, DEFAULT_DEGREE) {
            let e = f.eval();
            let (range, knot_count) = (f.range(), f.knots().len());
            let worst = samples.iter().fold(0.0f64, |w, &q| {
                let on = e.point(nearest(&e, range, knot_count, q));
                w.max((on.x - q.x).hypot(on.y - q.y))
            });
            out = Some(f);
            if worst <= size * 0.002 {
                break;
            }
        }
        n += 1.max((n as f64 / 4.0).round() as usize);
    }
    out
}

fn span(t: &[f64], p: usize, n_poles: usize, x: f64) -> usize {
    let (mut lo, mut hi) = (p, n_poles - 1);
    if x >= t[hi + 1] {
        return hi;
    }
    if x <= t[lo] {
        return lo;
    }
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if x < t[mid] {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    // Skips zero length spans so t[m] < t[m + 1].
    while lo < n_poles - 1 && t[lo + 1] <= x {
        lo += 1;
    }
    lo
}
