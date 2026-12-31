//! Select Other: every edge, face and body on the line under the cursor in one list, nearest first, those behind
//! others too.

use std::collections::HashSet;

use glam::{Vec2, Vec3};
use gpui::{Context, Pixels, Point};

use super::scene::SceneBody;
use super::select::EdgeReach;
use super::{bvh, edges, pick, Viewport};
use crate::i18n::t;
use crate::selection::{Filter, Mods, Pick, PickKind};

#[cfg(test)]
#[path = "select_other_tests.rs"]
mod tests;

/// How far past a hit the next one is looked for, as a share of the model.
const PAST: f32 = 1e-5;
/// How far an edge may lie off a face on the line and still count as being on it, as a share of the model.
const ON: f32 = 0.004;

/// The side from `a` to `b`, the same both ways round.
pub(super) fn side(a: Vec3, b: Vec3) -> [[u32; 3]; 2] {
    let [a, b] = [a, b].map(|p| (p + Vec3::ZERO).to_array().map(f32::to_bits));
    if a <= b {
        [a, b]
    } else {
        [b, a]
    }
}

/// The sides of the triangles of `faces` that border no other of them.
pub(super) fn sides(body: &SceneBody, faces: &[u32]) -> Vec<[Vec3; 2]> {
    let mut open: HashSet<[[u32; 3]; 2]> = HashSet::new();
    let own = body.indices.chunks_exact(3).filter(|t| faces.contains(&body.vertices[t[0] as usize].face));
    for tri in own {
        let p = [0, 1, 2].map(|i| body.vertices[tri[i] as usize].position());
        for i in 0..3 {
            let side = side(p[i], p[(i + 1) % 3]);
            if side[0] != side[1] && !open.remove(&side) {
                open.insert(side);
            }
        }
    }
    open.into_iter().map(|s| s.map(|k| Vec3::from_array(k.map(f32::from_bits)))).collect()
}

impl Viewport {
    /// What lies under `position` that a click could take now, by scene body, nearest first. On one spot an edge
    /// comes before the face it borders and that before the body.
    pub(super) fn all_under(&self, position: Point<Pixels>) -> Vec<(usize, Pick)> {
        if self.exploded().is_some() {
            return self.parts_under(position);
        }
        let (origin, dir) = self.ray_at(position);
        let inv = dir.recip();
        let depth = |p: Vec3| (p - origin).dot(dir);
        let mut found: Vec<(f32, u8, usize, Pick)> = Vec::new();
        for (bi, body) in self.scene.bodies.iter().enumerate() {
            if body.reach.is_none_or(|(lo, hi)| bvh::slab(origin, dir, inv, lo, hi).is_none()) {
                continue;
            }
            let id = &body.source.id;
            let mut past = f32::NEG_INFINITY;
            while let Some(h) =
                pick::pick_where(&self.scene, origin, dir, |i| i == bi, |p| depth(p) > past && !self.clipped(p))
            {
                let at = depth(h.point);
                if past == f32::NEG_INFINITY {
                    found.push((at, 2, bi, Pick::Body { body: id.clone() }));
                }
                let (point, normal) = (h.point.to_array(), h.normal.to_array());
                found.push((at, 1, bi, Pick::Face { body: id.clone(), face: h.face, point, normal }));
                past = at + self.radius * PAST;
            }
        }
        let hits: Vec<f32> = found.iter().map(|f| f.0).collect();
        let local = position - self.win.bounds.origin;
        let cursor = Vec2::new(local.x.as_f32(), local.y.as_f32());
        let project = self.screen();
        let tool = self.edge_reach() == EdgeReach::Tool;
        for (bi, body) in self.scene.bodies.iter().enumerate() {
            let near = |(lo, hi)| edges::near_box(edges::box_on_screen(lo, hi, &project), cursor, edges::GRAB_PX);
            if !body.lines_reach.is_some_and(near) {
                continue;
            }
            for n in edges::within(&body.lines, &project, cursor, edges::GRAB_PX) {
                let smooth = body.source.edges.smooth.contains(&(n.edge as u32));
                if self.clipped(n.point) || !tool && n.distance > edges::band_px(smooth) {
                    continue;
                }
                let at = depth(n.point);
                let on = self.px_size(n.point).unwrap_or(0.0) as f32 * edges::GRAB_PX + self.radius * ON;
                let face = hits.iter().copied().filter(|h| (h - at).abs() <= on);
                let at = face.min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs())).unwrap_or(at);
                found.extend(self.edge_pick(bi, n.edge).map(|p| (at, 0, bi, p)));
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut out: Vec<(usize, Pick)> = Vec::new();
        for (_, _, bi, pick) in found {
            let Some(pick) = self.other_takes(pick) else { continue };
            if !out.iter().any(|(_, p)| self.same_face(p, &pick)) {
                out.push((bi, pick));
            }
        }
        out
    }

    /// Parts shown apart are taken whole, as a click on them does.
    fn parts_under(&self, position: Point<Pixels>) -> Vec<(usize, Pick)> {
        if self.inspect_takes_click() {
            return Vec::new();
        }
        let (origin, dir) = self.ray_at(position);
        let mut found: Vec<(f32, usize)> = Vec::new();
        for bi in 0..self.scene.bodies.len() {
            let at = self.apart_of(bi);
            let hit = pick::pick_where(&self.scene, origin - at, dir, |i| i == bi, |p| !self.clipped(p + at));
            found.extend(hit.map(|h| ((h.point + at - origin).dot(dir), bi)));
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        let whole = |bi: usize| Pick::Body { body: self.scene.bodies[bi].source.id.clone() };
        found.into_iter().map(|(_, bi)| (bi, whole(bi))).collect()
    }

    /// `pick` as what waits for a pick takes it, else as the selection filter does.
    fn other_takes(&self, pick: Pick) -> Option<Pick> {
        let kind = pick.kind();
        let takes = if let Some(arm) = self.arm() {
            return self.arm_takes(arm, pick);
        } else if self.takes_more() {
            kind == if self.blend_entries().is_some() { PickKind::Edge } else { PickKind::Face }
        } else if self.picking_plane() {
            self.flat_face(&pick)
        } else if self.inspect_takes_click() {
            kind != PickKind::Body
        } else {
            match self.picking.filter {
                Filter::Bodies => kind == PickKind::Body,
                Filter::Faces => kind != PickKind::Body,
                Filter::Auto => true,
            }
        };
        takes.then_some(pick)
    }

    /// Whether a right click goes to the running tool as this list, its own menus being closed meanwhile.
    pub(super) fn other_feeds_tool(&self) -> bool {
        (self.waits_for_pick() || self.takes_more()) && self.other_allowed()
    }

    /// Whether a click on the model goes to the selection or to a tool that picks from it.
    pub fn other_allowed(&self) -> bool {
        self.sketch.is_none() && self.freeform.is_none() && self.cube_pick.is_none() && !self.placing()
    }

    /// Opens the list of what is under `position`.
    pub fn offer_other(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        if !self.offer_found(position, cx) {
            self.say(t("command.selectOther.none"), cx);
        }
    }

    pub(super) fn offer_found(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let found = self.all_under(position);
        if found.is_empty() {
            return false;
        }
        let labels = self.pick_labels(&found);
        let rows = labels.into_iter().zip(found).map(|(l, (_, p))| (l, p)).collect();
        self.offer(position, rows, Mods::default(), cx);
        true
    }

    /// The list for the pointer, or without one over the view for the middle of it.
    pub fn offer_other_here(&mut self, cx: &mut Context<Self>) {
        if self.refuse_step(cx) {
            return;
        }
        let b = self.win.bounds;
        let at = self.win.pointer.filter(|p| b.contains(p)).unwrap_or(b.center());
        self.offer_other(at, cx);
    }

    /// The outline of what `pick` names, drawn over the bodies in front of it.
    pub(super) fn outline_of(&self, pick: &Pick) -> Vec<Vec<Vec3>> {
        let Some(bi) = pick.body().and_then(|b| self.scene.body_index(b)) else { return Vec::new() };
        let body = &self.scene.bodies[bi];
        let at = self.apart_of(bi);
        let lines: Vec<Vec<Vec3>> = match pick {
            Pick::Face { face, .. } => {
                let run = self.scene.run(bi, *face).map_or_else(|| vec![*face], |r| r.to_vec());
                sides(body, &run).into_iter().map(|s| s.to_vec()).collect()
            }
            Pick::Body { .. } => {
                let smooth: HashSet<u32> = body.source.edges.smooth.iter().copied().collect();
                let sharp = body.lines.iter().enumerate().filter(|(i, _)| !smooth.contains(&(*i as u32)));
                sharp.map(|(_, l)| l.clone()).collect()
            }
            _ => Vec::new(),
        };
        lines.into_iter().map(|l| l.into_iter().map(|p| p + at).collect()).collect()
    }
}
