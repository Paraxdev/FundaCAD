//! Whether a fresh line was meant parallel or perpendicular to a line near it, asked once `infer_line` found neither
//! horizontal nor vertical.

use glam::DVec2;

use super::infer_line::INFER_TOL_DEG;

/// Lines this many pick tolerances from the pointer and from the new line's start are not asked.
const NEAR: f64 = 20.0;
/// Ends are stored to a thousandth of a mm, so a line drawn along another is this far off it at most.
const ON_MM: f64 = 2e-3;
/// Lines this close in angle count as equally meant, the nearest one is named.
const SAME_DEG: f64 = 0.1;

#[derive(Clone, Debug, PartialEq)]
pub struct Along {
    /// The constraint's .funda type.
    pub kind: &'static str,
    /// The line it follows, a rectangle side as `rect~k`.
    pub line: String,
    pub span: (DVec2, DVec2),
    dir: DVec2,
}

impl Along {
    pub fn holds(&self, a: DVec2, b: DVec2) -> bool {
        (b - a).perp_dot(self.dir).abs() <= ON_MM
    }
}

fn gap(p: DVec2, (a, b): (DVec2, DVec2)) -> f64 {
    let d = b - a;
    p.distance(a + d * ((p - a).dot(d) / d.length_squared()).clamp(0.0, 1.0))
}

/// The relation a line from `a` toward `to` comes within 3 degrees and `tol` mm of, and its end moved onto it.
pub fn infer_along(
    a: DVec2,
    to: DVec2,
    tol: f64,
    lines: impl IntoIterator<Item = (String, DVec2, DVec2)>,
) -> Option<(Along, DVec2)> {
    let v = to - a;
    if v.length() <= tol {
        return None;
    }
    let mut found: Vec<(f64, f64, Along)> = Vec::new();
    for (line, p, q) in lines {
        let span = (p, q);
        if p.distance(q) <= ON_MM {
            continue;
        }
        let away = gap(a, span).min(gap(to, span));
        if away > NEAR * tol {
            continue;
        }
        let u = (q - p).normalize();
        for (kind, dir) in [("parallel", u), ("perpendicular", u.perp())] {
            let off = v.perp_dot(dir).abs();
            let deg = (off / v.length()).min(1.0).asin().to_degrees();
            if deg <= INFER_TOL_DEG && off <= tol {
                found.push((deg, away, Along { kind, line: line.clone(), span, dir }));
            }
        }
    }
    let least = found.iter().map(|f| f.0).min_by(f64::total_cmp)?;
    let (_, _, along) = found.into_iter().filter(|f| f.0 <= least + SAME_DEG).min_by(|a, b| a.1.total_cmp(&b.1))?;
    let end = a + along.dir * v.dot(along.dir);
    Some((along, end))
}
