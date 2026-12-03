//! FC1's faceEdgeSelectors: a Fillet or Chamfer started on a selected face takes every edge around it.

use glam::Vec3;
use gpui::Context;
use serde_json::Value;

use super::blend_chain::join_tol;
use super::blend_tool::Change;
use super::edges;
use super::Viewport;
use crate::selection::Pick;
use crate::tools;

/// The edges of `lines` lying on the face `tris`: both ends and the middle point within `tol` of a triangle, so an
/// edge that only touches the face at a corner is left out.
pub(super) fn face_border(tris: &[[Vec3; 3]], lines: &[Vec<Vec3>], tol: f32) -> Vec<usize> {
    let on = |p: Vec3| tris.iter().any(|t| triangle_distance(p, t) <= tol);
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let (Some(&a), Some(&b), Some(mid)) = (line.first(), line.last(), edges::midpoint(line)) else { continue };
        if on(a) && on(b) && on(mid) {
            out.push(i);
        }
    }
    out
}

/// Whether the run should seed its edges from the selected faces: a new blend with no edges yet and a face picked.
pub(super) fn seeds_faces(new: bool, edges: &[Value], picks: &[Pick]) -> bool {
    new && edges.is_empty() && picks.iter().any(|p| matches!(p, Pick::Face { .. }))
}

fn triangle_distance(p: Vec3, [a, b, c]: &[Vec3; 3]) -> f32 {
    let n = (*b - *a).cross(*c - *a);
    if n.length_squared() > 0.0 {
        let n = n.normalize();
        let q = p - n * n.dot(p - *a);
        let inside = [(*a, *b), (*b, *c), (*c, *a)].iter().all(|(u, v)| (*v - *u).cross(q - *u).dot(n) >= 0.0);
        if inside {
            return n.dot(p - *a).abs();
        }
    }
    [(*a, *b), (*b, *c), (*c, *a)].iter().map(|(u, v)| segment_distance(p, *u, *v)).fold(f32::INFINITY, f32::min)
}

fn segment_distance(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let ab = b - a;
    let t = if ab.length_squared() > 0.0 { ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
    p.distance(a + ab * t)
}

impl Viewport {
    pub(super) fn blend_seed_faces(&mut self, cx: &mut Context<Self>) {
        let Some(entries) = self.blend_entries() else { return };
        let Some(tool) = self.tool.as_ref() else { return };
        let new = tools::feature(&tool.before, &tool.feature).is_none();
        if !seeds_faces(new, &entries, &self.picking.selection.picks) {
            return;
        }
        let tol = join_tol(self.scene.aabb());
        let mut added: Vec<Value> = Vec::new();
        for pick in &self.picking.selection.picks {
            let Pick::Face { body, face, .. } = pick else { continue };
            let Some(bi) = self.scene.body_index(body) else { continue };
            let Some(lines) = self.picking.lines().get(bi) else { continue };
            let b = &self.scene.bodies[bi];
            let at = |i: &u32| b.vertices[*i as usize].position();
            let tris: Vec<[Vec3; 3]> = b
                .indices
                .chunks_exact(3)
                .filter(|t| b.vertices[t[0] as usize].face == *face)
                .map(|t| [at(&t[0]), at(&t[1]), at(&t[2])])
                .collect();
            for ei in face_border(&tris, lines, tol) {
                let Some(v) = self.edge_pick(bi, ei).and_then(|p| p.selector()) else { continue };
                if !added.contains(&v) {
                    added.push(v);
                }
            }
        }
        if added.is_empty() {
            return;
        }
        self.run_edit(|r, d| Change::Add(added).apply(r, d), cx);
    }
}

#[cfg(test)]
#[path = "blend_faces_tests.rs"]
mod tests;
