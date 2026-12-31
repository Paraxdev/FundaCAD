//! How far each part stands from its place while the parts are shown apart.

use glam::Vec3;

#[cfg(test)]
#[path = "explode_tests.rs"]
mod tests;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Way {
    /// Away from the middle of the parts.
    #[default]
    Center,
    /// Along X, Y or Z in the order the parts already stand in.
    Axis(usize),
}

impl Way {
    pub const ALL: [Way; 4] = [Way::Center, Way::Axis(0), Way::Axis(1), Way::Axis(2)];
}

/// Centers this share of the parts' size apart count as the same place.
const LEVEL: f32 = 1e-3;

/// Where each part goes from its box, None for a part that stays. The outermost parts move by `distance`.
pub fn offsets(boxes: &[Option<(Vec3, Vec3)>], way: Way, distance: f32) -> Vec<Vec3> {
    let mut out = vec![Vec3::ZERO; boxes.len()];
    let parts: Vec<(usize, Vec3)> =
        boxes.iter().enumerate().filter_map(|(i, b)| b.map(|(lo, hi)| (i, (lo + hi) * 0.5))).collect();
    let Some((lo, hi)) = boxes.iter().flatten().copied().reduce(|(l, h), (a, b)| (l.min(a), h.max(b))) else {
        return out;
    };
    if parts.len() < 2 {
        return out;
    }
    let level = (hi - lo).length() * LEVEL;
    let middle = (lo + hi) * 0.5;
    let widest = parts.iter().map(|(_, c)| c.distance(middle)).fold(0.0, f32::max);
    let axis = match way {
        Way::Center if parts.iter().any(|(_, c)| c.distance(parts[0].1) > level) => {
            for (i, c) in parts {
                out[i] = (c - middle) / widest * distance;
            }
            return out;
        }
        // Parts around one middle, like a shaft in its sleeve, have no way out but one after the other.
        Way::Center => Vec3::Z,
        Way::Axis(k) => Vec3::AXES[k.min(2)],
    };
    let mut line: Vec<(usize, f32)> = parts.iter().map(|(i, c)| (*i, c.dot(axis))).collect();
    line.sort_by(|a, b| a.1.total_cmp(&b.1));
    let together = line[line.len() - 1].1 - line[0].1 <= level;
    let mut ranks = vec![0usize; line.len()];
    // Measured from the first part of the level, a long row of close parts would else be one level.
    let mut first = line[0].1;
    for k in 1..line.len() {
        let next = together || line[k].1 - first > level;
        if next {
            first = line[k].1;
        }
        ranks[k] = ranks[k - 1] + usize::from(next);
    }
    let last = ranks[ranks.len() - 1] as f32;
    for ((i, _), rank) in line.into_iter().zip(ranks) {
        out[i] = axis * (2.0 * rank as f32 / last - 1.0) * distance;
    }
    out
}
