//! The Curve node's points, stored as `x:y` pairs in one text, both from 0 to 1. The line through them is a cubic
//! per pair with tangents that never pass a point, so it rises and falls only where the points do.

#[cfg(test)]
#[path = "shader_curve_tests.rs"]
mod tests;

pub const MIN_POINTS: usize = 2;
/// The most points, past it one curve would take a large part of a material's shader program.
pub const MAX_POINTS: usize = 8;
pub const DEFAULT: &str = "0:0;1:1";

/// (x, y), sorted by x.
pub type Points = Vec<(f32, f32)>;

/// The points of `text`, the straight line when it holds fewer than two.
pub fn points(text: Option<&str>) -> Points {
    let one = |part: &str| {
        let (x, y) = part.split_once(':')?;
        let number = |s: &str| s.trim().parse::<f32>().ok().filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 1.0));
        Some((number(x)?, number(y)?))
    };
    let mut out: Points = text.unwrap_or(DEFAULT).split(';').filter_map(one).take(MAX_POINTS).collect();
    if out.len() < MIN_POINTS {
        return vec![(0.0, 0.0), (1.0, 1.0)];
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

pub fn text(points: &[(f32, f32)]) -> String {
    let round = |v: f32| (f64::from(v) * 1000.0).round() / 1000.0;
    points.iter().map(|p| format!("{}:{}", round(p.0), round(p.1))).collect::<Vec<_>>().join(";")
}

/// Each pair's cubic as its start x, end x and the four control values.
pub fn segments(points: &[(f32, f32)]) -> Vec<(f32, f32, [f32; 4])> {
    let width = |i: usize| (points[i + 1].0 - points[i].0).max(1e-5);
    let slope = |i: usize| (points[i + 1].1 - points[i].1) / width(i);
    let last = points.len().saturating_sub(1);
    let tangent = |i: usize| {
        if i == 0 {
            slope(0)
        } else if i == last {
            slope(last - 1)
        } else {
            let (a, b) = (slope(i - 1), slope(i));
            if a * b <= 0.0 {
                0.0
            } else {
                2.0 / (1.0 / a + 1.0 / b)
            }
        }
    };
    (0..last)
        .map(|i| {
            let ((x0, y0), (x1, y1)) = (points[i], points[i + 1]);
            let third = width(i) / 3.0;
            (x0, x1, [y0, y0 + tangent(i) * third, y1 - tangent(i + 1) * third, y1])
        })
        .collect()
}

/// graph.wgsl's g_curve for one channel.
pub fn step(so_far: f32, x: f32, x0: f32, x1: f32, c1: f32, c2: f32, y1: f32) -> f32 {
    let s = (x.clamp(-1e9, 1e9) - x0) / (x1 - x0).max(1e-5);
    if s <= 0.0 {
        return so_far;
    }
    let u = s.min(1.0);
    let r = 1.0 - u;
    so_far * r * r * r + 3.0 * c1 * r * r * u + 3.0 * c2 * r * u * u + y1 * u * u * u
}

/// The curve's value at `x`, held past either end.
pub fn at(points: &[(f32, f32)], x: f32) -> f32 {
    let start = points.first().map_or(0.0, |p| p.1);
    segments(points).iter().fold(start, |v, (x0, x1, c)| step(v, x, *x0, *x1, c[1], c[2], c[3]))
}

fn insert(mut points: Points, point: (f32, f32)) -> (Points, usize) {
    let k = points.partition_point(|p| p.0 <= point.0);
    points.insert(k, point);
    (points, k)
}

/// A point added on the curve at `x`, and its index. None when full.
pub fn add(points: &[(f32, f32)], x: f32) -> Option<(Points, usize)> {
    let x = x.clamp(0.0, 1.0);
    (points.len() < MAX_POINTS).then(|| insert(points.to_vec(), (x, at(points, x).clamp(0.0, 1.0))))
}

/// Point `k` moved to `to`, past its neighbors too, and the index it then has.
pub fn shift(points: &[(f32, f32)], k: usize, to: (f32, f32)) -> Option<(Points, usize)> {
    points.get(k)?;
    let mut rest = points.to_vec();
    rest.remove(k);
    Some(insert(rest, (to.0.clamp(0.0, 1.0), to.1.clamp(0.0, 1.0))))
}

/// The curve without point `k`, None when it would be left with too few.
pub fn remove(points: &[(f32, f32)], k: usize) -> Option<Points> {
    (points.len() > MIN_POINTS && k < points.len()).then(|| {
        let mut out = points.to_vec();
        out.remove(k);
        out
    })
}

/// The point within `reach` of `to`, both measured in the plot's own widths. Of two the nearer one.
pub fn grab(points: &[(f32, f32)], to: (f32, f32), reach: f32) -> Option<usize> {
    let far = |k: &usize| (points[*k].0 - to.0).hypot(points[*k].1 - to.1);
    (0..points.len()).rev().filter(|k| far(k) <= reach).min_by(|a, b| far(a).total_cmp(&far(b)))
}
