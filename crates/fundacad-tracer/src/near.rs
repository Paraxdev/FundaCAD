//! How far each spot of a body's surface is from the other bodies, as coords.wgsl's Near step reads it: a grid of
//! cells over the body's box, of which only those that hold surface close to another body are split finer.

use glam::{UVec3, Vec3};

use crate::bvh::{self, Bvh};

#[cfg(test)]
#[path = "near_tests.rs"]
mod tests;

/// coords.wgsl's Near step, k.x how far it looks in mm.
pub const OP_NEAR: f32 = 69.0;
/// The rows for a body with nothing near it, which a program with that step has behind its body's row at the least.
pub const NONE: [[f32; 4]; 2] = [[0.0, 0.0, 0.0, 1.0], [0.0; 4]];

/// Steps a cell has along each side, and the rows of its corners' distances, 5 by 5 by 5 of them.
const STEPS: u32 = 4;
const BRICK: usize = 32;
/// Steps the shortest look is split into, and the longest side of the body at most.
const FINE: f32 = 16.0;
const FINEST: f32 = 4096.0;

/// How far a program looks for other bodies, 0 for not at all.
pub fn reach(program: &[[f32; 4]]) -> f32 {
    let count = program.first().map_or(0, |h| h[0].max(0.0) as usize);
    let rows = program.get(1..1 + 2 * count).unwrap_or(&[]);
    rows.chunks_exact(2).filter(|r| r[0][0] == OP_NEAR).fold(0.0, |m, r| m.max(r[1][0]))
}

/// A body's surface, to ask how far away it is.
pub struct Surface {
    corners: Vec<[Vec3; 3]>,
    tree: Bvh,
    pub lo: Vec3,
    pub hi: Vec3,
}

impl Surface {
    /// None for a mesh without triangles.
    pub fn new(positions: &[[f32; 3]], indices: &[u32]) -> Option<Surface> {
        let indices = &indices[..indices.len() / 3 * 3];
        if indices.is_empty() || indices.iter().any(|i| *i as usize >= positions.len()) {
            return None;
        }
        let tree = bvh::build(positions, indices);
        let at = |t: u32, k: usize| Vec3::from(positions[indices[3 * t as usize + k] as usize]);
        let corners = tree.order.iter().map(|&t| [at(t, 0), at(t, 1), at(t, 2)]).collect();
        let row = |i: usize| Vec3::new(tree.nodes[i][0], tree.nodes[i][1], tree.nodes[i][2]);
        Some(Surface { lo: row(0), hi: row(1), corners, tree })
    }

    fn gap(&self, node: usize, p: Vec3) -> f32 {
        let [a, b] = [self.tree.nodes[2 * node], self.tree.nodes[2 * node + 1]];
        let (lo, hi) = (Vec3::new(a[0], a[1], a[2]), Vec3::new(b[0], b[1], b[2]));
        (lo - p).max(p - hi).max(Vec3::ZERO).length_squared()
    }

    /// The distance from `p` to the surface, `most` when it is farther.
    pub fn distance(&self, p: Vec3, most: f32) -> f32 {
        let mut best = most * most;
        let mut stack = vec![(self.gap(0, p), 0usize)];
        while let Some((gap, node)) = stack.pop() {
            if gap >= best {
                continue;
            }
            let first = self.tree.nodes[2 * node][3].to_bits() as usize;
            let count = self.tree.nodes[2 * node + 1][3].to_bits() as usize;
            if count > 0 {
                let near = self.corners[first..first + count].iter().map(|t| p.distance_squared(closest(p, t)));
                best = near.fold(best, f32::min);
                continue;
            }
            let (a, b) = ((self.gap(first, p), first), (self.gap(first + 1, p), first + 1));
            let (near, far) = if a.0 <= b.0 { (a, b) } else { (b, a) };
            stack.extend([far, near]);
        }
        best.sqrt()
    }
}

/// The point of the triangle closest to `p`, by which of its sides and corners `p` lies beyond.
fn closest(p: Vec3, [a, b, c]: &[Vec3; 3]) -> Vec3 {
    let (ab, ac, ap) = (*b - *a, *c - *a, p - *a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return *a;
    }
    let bp = p - *b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return *b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return *a + ab * (d1 / (d1 - d3).max(f32::MIN_POSITIVE));
    }
    let cp = p - *c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return *c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return *a + ac * (d2 / (d2 - d6).max(f32::MIN_POSITIVE));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 >= d3 && d5 >= d6 {
        return *b + (*c - *b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)).max(f32::MIN_POSITIVE));
    }
    let sum = va + vb + vc;
    if sum <= 0.0 {
        return *a;
    }
    *a + ab * (vb / sum) + ac * (vc / sum)
}

/// The rows for the body `own` among `others`, looked at up to `reach` mm away, `most` rows at the most: the box's
/// corner and the length of a step, the cells along each side and the reach, then each cell's place, below 0 where
/// nothing is near, and the distances at the corners of those that have one. None when `stop` says so.
pub fn field(
    own: &Surface,
    others: &[&Surface],
    reach: f32,
    most: usize,
    stop: &dyn Fn() -> bool,
) -> Option<Vec<[f32; 4]>> {
    let size = own.hi - own.lo;
    let close = |s: &&&Surface| (own.lo - s.hi).max(s.lo - own.hi).max(Vec3::ZERO).length() <= reach;
    let others: Vec<&Surface> = others.iter().filter(close).copied().collect();
    if others.is_empty() || reach <= 0.0 || !size.is_finite() {
        return Some(NONE.to_vec());
    }
    let away = |p: Vec3, most: f32| others.iter().fold(most, |d, s| s.distance(p, d));
    // One cell with its corners fits.
    let most = most.max(64);
    let mut step = (reach / FINE).max(size.max_element() / FINEST).max(1e-5);
    loop {
        let cells = (size / (step * STEPS as f32)).ceil().max(Vec3::ONE);
        // The cells alone may take a quarter of the rows, so they stay few enough to look at each.
        if cells.x * cells.y * cells.z <= most as f32 {
            match split(own, &away, reach, most, step, cells.as_uvec3(), stop) {
                Split::Rows(rows) => return Some(rows),
                Split::Stopped => return None,
                Split::Full => {}
            }
        }
        step *= std::f32::consts::SQRT_2;
    }
}

enum Split {
    Rows(Vec<[f32; 4]>),
    Full,
    Stopped,
}

fn split(
    own: &Surface,
    away: &dyn Fn(Vec3, f32) -> f32,
    reach: f32,
    most: usize,
    step: f32,
    cells: UVec3,
    stop: &dyn Fn() -> bool,
) -> Split {
    let side = step * STEPS as f32;
    let count = (cells.x * cells.y * cells.z) as usize;
    let head = NONE.len() + count.div_ceil(4);
    // From a cell's middle to its corners, and the farthest a corner of one that counts can be.
    let around = 0.5 * side * 3f32.sqrt() * 1.001;
    let limit = reach + 2.0 * around;
    let mut rows = vec![[-1.0; 4]; head];
    rows[0] = own.lo.extend(step).to_array();
    rows[1] = cells.as_vec3().extend(reach).to_array();
    let mut held = vec![];
    for i in 0..count {
        if i % 256 == 0 && stop() {
            return Split::Stopped;
        }
        let at = UVec3::new(i as u32 % cells.x, i as u32 / cells.x % cells.y, i as u32 / (cells.x * cells.y));
        let lo = own.lo + at.as_vec3() * side;
        let middle = lo + 0.5 * side;
        if away(middle, reach + around) >= reach + around || own.distance(middle, around) >= around {
            continue;
        }
        rows[NONE.len() + i / 4][i % 4] = (head + held.len() * BRICK) as f32;
        held.push(lo);
        if head + held.len() * BRICK > most {
            return Split::Full;
        }
    }
    for lo in held {
        if stop() {
            return Split::Stopped;
        }
        let first = rows.len();
        rows.resize(first + BRICK, [0.0; 4]);
        let n = STEPS + 1;
        for i in 0..n * n * n {
            let at = UVec3::new(i % n, i / n % n, i / (n * n));
            rows[first + i as usize / 4][i as usize % 4] = away(lo + at.as_vec3() * step, limit);
        }
    }
    Split::Rows(rows)
}

/// What coords.wgsl's g_near_at reads at `p`: the distance, `reach` where nothing is near.
#[cfg(test)]
fn read(rows: &[[f32; 4]], p: Vec3) -> f32 {
    let (at, size) = (rows[0], rows[1]);
    let cells = UVec3::new(size[0] as u32, size[1] as u32, size[2] as u32);
    if cells.x == 0 {
        return f32::INFINITY;
    }
    let steps = cells * STEPS;
    let q = ((p - Vec3::new(at[0], at[1], at[2])) / at[3]).clamp(Vec3::ZERO, steps.as_vec3() - 1e-3);
    let c = (q / STEPS as f32).as_uvec3().min(cells - 1);
    let i = (c.x + cells.x * (c.y + cells.y * c.z)) as usize;
    let first = rows[2 + i / 4][i % 4];
    if first < 0.0 {
        return size[3];
    }
    let f = q - (c * STEPS).as_vec3();
    let o = f.as_uvec3().min(UVec3::splat(STEPS - 1));
    let t = f - o.as_vec3();
    let mut d = 0.0;
    for k in 0..8u32 {
        let by = UVec3::new(k & 1, (k >> 1) & 1, k >> 2);
        let e = o + by;
        let i = (e.x + 5 * (e.y + 5 * e.z)) as usize;
        let w = (0..3).map(|a| if by[a] == 1 { t[a] } else { 1.0 - t[a] }).product::<f32>();
        d += w * rows[first as usize + i / 4][i % 4];
    }
    d
}
