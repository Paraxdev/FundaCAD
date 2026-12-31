//! FundaCAD 1's curvature combs (overlays.ts buildCurvatureCombs): at each inner point of an edge polyline a hair
//! toward the concave side, as long as the Menger curvature there, with the tips joined into a comb.

#[cfg(test)]
#[path = "combs_tests.rs"]
mod tests;

use glam::Vec3;

use fundacad_client::Edges;

/// overlays.ts colour of the comb lines.
pub const COMB_COLOR: u32 = 0xff4fd8;

struct Hair {
    base: Vec3,
    dir: Vec3,
    k: f32,
}

/// The comb's line segments for these edges, each drawn off its place by its offset, the sharpest hair 12% of
/// `diagonal`.
pub fn comb_lines<'a>(edges: impl IntoIterator<Item = (&'a Edges, Vec3)>, diagonal: f32) -> Vec<[Vec3; 2]> {
    let mut by_edge: Vec<Vec<Hair>> = Vec::new();
    let mut max_k = 0f32;
    for (e, off) in edges {
        let mut start = 0usize;
        for &count in &e.counts {
            let n = count as usize;
            let at = |i: usize| {
                let j = (start + i) * 3;
                Vec3::new(e.points[j], e.points[j + 1], e.points[j + 2]) + off
            };
            if (start + n) * 3 > e.points.len() {
                break;
            }
            let mut hairs = Vec::new();
            for i in 1..n.saturating_sub(1) {
                let (a, b, c) = (at(i - 1), at(i), at(i + 1));
                let (la, lc, lb) = (b.distance(a), c.distance(b), a.distance(c));
                if la < 1e-6 || lc < 1e-6 || lb < 1e-6 {
                    continue;
                }
                let area = 0.5 * (b - a).cross(c - a).length();
                let k = 4. * area / (la * lb * lc);
                if !k.is_finite() || k < 1e-5 {
                    continue;
                }
                hairs.push(Hair { base: b, dir: ((a + c) * 0.5 - b).normalize_or_zero(), k });
                max_k = max_k.max(k);
            }
            if !hairs.is_empty() {
                by_edge.push(hairs);
            }
            start += n;
        }
    }
    if by_edge.is_empty() || max_k <= 0. {
        return Vec::new();
    }
    let scale = 0.12 * if diagonal > 0. { diagonal } else { 1. } / max_k;
    let mut out = Vec::new();
    for hairs in by_edge {
        let mut prev: Option<Vec3> = None;
        for h in hairs {
            let tip = h.base + h.dir * h.k * scale;
            out.push([h.base, tip]);
            if let Some(p) = prev {
                out.push([p, tip]);
            }
            prev = Some(tip);
        }
    }
    out
}

impl super::Viewport {
    /// The curvature comb over the bodies shown, empty while the switch is off.
    pub fn combs(&self) -> Vec<[Vec3; 2]> {
        if !self.display().combs {
            return Vec::new();
        }
        let diagonal = self.scene.aabb().map_or(1., |(lo, hi)| (hi - lo).length());
        let apart = self.apart();
        let off = |i: usize| apart.get(i).copied().unwrap_or_default();
        comb_lines(self.scene.bodies.iter().enumerate().map(|(i, b)| (&b.source.edges, off(i))), diagonal)
    }
}
