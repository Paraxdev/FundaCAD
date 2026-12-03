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

    /// The requested degree lowered to fit the pole count, as kernel::bspline_knots does.
    pub fn degree(&self) -> usize {
        let want = match self.degree {
            Some(d) if d.is_finite() => d.round().max(1.0) as usize,
            _ => DEFAULT_DEGREE,
        };
        want.min(self.poles.len().saturating_sub(1)).max(1)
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
        let (t, poles, p) = self.flat();
        let m = span(&t, p, poles.len(), x);
        let mut d: Vec<V> = poles[m - p..=m].to_vec();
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
