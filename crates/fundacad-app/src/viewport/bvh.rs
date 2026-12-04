use glam::Vec3;

use super::scene::Vertex;

const LEAF: usize = 8;

/// A bounding volume tree over a body's triangles, FC1's three-mesh-bvh with indirect: true and leaf size 8.
pub struct Bvh {
    nodes: Vec<Node>,
    tris: Vec<u32>,
}

/// A leaf holds `tris[start..start + count]`; an inner node (count 0) has its children at `start` and `start + 1`.
struct Node {
    lo: Vec3,
    hi: Vec3,
    start: u32,
    count: u32,
}

/// The nearest triangle hit and its barycentrics.
pub struct TriHit {
    pub tri: u32,
    pub t: f32,
    pub u: f32,
    pub v: f32,
}

impl Bvh {
    /// Built from the engine's shared vertices, which sit where the scene's split ones do, so a background thread
    /// needs only the body.
    pub fn build_body(body: &super::scene::Body) -> Self {
        let p = &body.positions;
        let at = |v: u32| Vec3::new(p[v as usize * 3], p[v as usize * 3 + 1], p[v as usize * 3 + 2]);
        Self::build_with(body.indices.len() / 3, |t| {
            let i = t as usize * 3;
            [body.indices[i], body.indices[i + 1], body.indices[i + 2]].map(at)
        })
    }

    fn build_with(count: usize, corners: impl Fn(u32) -> [Vec3; 3]) -> Self {
        let mut boxes = Vec::with_capacity(count);
        let mut centres = Vec::with_capacity(count);
        for t in 0..count as u32 {
            let [a, b, c] = corners(t);
            boxes.push((a.min(b).min(c), a.max(b).max(c)));
            centres.push((a + b + c) / 3.0);
        }
        let mut tree = Bvh { nodes: Vec::with_capacity(count / LEAF * 2 + 1), tris: (0..count as u32).collect() };
        if count == 0 {
            return tree;
        }
        tree.nodes.push(Node { lo: Vec3::ZERO, hi: Vec3::ZERO, start: 0, count: 0 });
        let mut work = vec![(0usize, 0usize, count)];
        while let Some((node, start, end)) = work.pop() {
            let slice = &mut tree.tris[start..end];
            let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
            let (mut clo, mut chi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
            for &t in slice.iter() {
                let (l, h) = boxes[t as usize];
                (lo, hi) = (lo.min(l), hi.max(h));
                let c = centres[t as usize];
                (clo, chi) = (clo.min(c), chi.max(c));
            }
            // Padding keeps a hit computed in f32 inside its box, so pruning by entry distance never drops it.
            let pad = (hi - lo).max_element().max(lo.abs().max(hi.abs()).max_element()) * 1e-5 + 1e-12;
            tree.nodes[node].lo = lo - Vec3::splat(pad);
            tree.nodes[node].hi = hi + Vec3::splat(pad);
            let span = chi - clo;
            if end - start <= LEAF || span.max_element() <= 0.0 {
                tree.nodes[node].start = start as u32;
                tree.nodes[node].count = (end - start) as u32;
                continue;
            }
            let axis = if span.x >= span.y && span.x >= span.z {
                0
            } else if span.y >= span.z {
                1
            } else {
                2
            };
            let mid = (end - start) / 2;
            slice.select_nth_unstable_by(mid, |a, b| centres[*a as usize][axis].total_cmp(&centres[*b as usize][axis]));
            let child = tree.nodes.len();
            for _ in 0..2 {
                tree.nodes.push(Node { lo: Vec3::ZERO, hi: Vec3::ZERO, start: 0, count: 0 });
            }
            tree.nodes[node].start = child as u32;
            work.push((child, start, start + mid));
            work.push((child + 1, start + mid, end));
        }
        tree
    }

    /// The hit the brute force loop would take: the nearest triangle `keep` allows and nearer than `limit`, the lowest
    /// triangle index on a tie.
    pub fn nearest(
        &self,
        vertices: &[Vertex],
        indices: &[u32],
        origin: Vec3,
        dir: Vec3,
        limit: f32,
        keep: &impl Fn(Vec3) -> bool,
    ) -> Option<TriHit> {
        let inv = dir.recip();
        let mut best: Option<TriHit> = None;
        let mut stack = Vec::with_capacity(64);
        if !self.nodes.is_empty() {
            stack.push(0u32);
        }
        while let Some(n) = stack.pop() {
            let node = &self.nodes[n as usize];
            let bound = best.as_ref().map_or(limit, |b| b.t);
            let Some(entry) = slab(origin, dir, inv, node.lo, node.hi) else { continue };
            if entry > bound {
                continue;
            }
            if node.count == 0 {
                let (a, b) = (node.start, node.start + 1);
                let ea = slab(origin, dir, inv, self.nodes[a as usize].lo, self.nodes[a as usize].hi);
                let eb = slab(origin, dir, inv, self.nodes[b as usize].lo, self.nodes[b as usize].hi);
                let near_a = match (ea, eb) {
                    (Some(x), Some(y)) => x <= y,
                    (x, _) => x.is_some(),
                };
                if near_a {
                    stack.extend([b, a]);
                } else {
                    stack.extend([a, b]);
                }
                continue;
            }
            for &t in &self.tris[node.start as usize..(node.start + node.count) as usize] {
                let i = t as usize * 3;
                let [a, b, c] = [indices[i], indices[i + 1], indices[i + 2]].map(|v| vertices[v as usize].position());
                let Some((d, u, v)) = super::pick::intersect(origin, dir, a, b, c) else { continue };
                let better = match &best {
                    Some(h) => d < h.t || (d == h.t && t < h.tri),
                    None => d < limit,
                };
                if better && keep(origin + dir * d) {
                    best = Some(TriHit { tri: t, t: d, u, v });
                }
            }
        }
        best
    }
}

/// `Bvh::nearest` without the tree, every triangle in order, for a body whose tree is still being built.
pub fn nearest_brute(
    vertices: &[Vertex],
    indices: &[u32],
    origin: Vec3,
    dir: Vec3,
    limit: f32,
    keep: &impl Fn(Vec3) -> bool,
) -> Option<TriHit> {
    let mut best: Option<TriHit> = None;
    for (t, tri) in indices.chunks_exact(3).enumerate() {
        let [a, b, c] = [tri[0], tri[1], tri[2]].map(|v| vertices[v as usize].position());
        let Some((d, u, v)) = super::pick::intersect(origin, dir, a, b, c) else { continue };
        if d < best.as_ref().map_or(limit, |h| h.t) && keep(origin + dir * d) {
            best = Some(TriHit { tri: t as u32, t: d, u, v });
        }
    }
    best
}

/// Where the ray enters the box, None when it misses. Inclusive, so a ray along a face of the box still counts.
pub(super) fn slab(origin: Vec3, dir: Vec3, inv: Vec3, lo: Vec3, hi: Vec3) -> Option<f32> {
    let (mut near, mut far) = (0.0_f32, f32::INFINITY);
    for k in 0..3 {
        if dir[k] == 0.0 {
            if origin[k] < lo[k] || origin[k] > hi[k] {
                return None;
            }
            continue;
        }
        let (a, b) = ((lo[k] - origin[k]) * inv[k], (hi[k] - origin[k]) * inv[k]);
        near = near.max(a.min(b));
        far = far.min(a.max(b));
    }
    (near <= far).then_some(near)
}
