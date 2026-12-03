//! Hover and click picking in the view, the selection it keeps and the edges it draws over the model.

use glam::{Vec2, Vec3};
use gpui::*;

use super::blend_tool::EdgeHit;
use super::edges;
use super::renderer::Selected;
use super::resolve::resolve;
use super::scene::Scene;
use super::Viewport;
use crate::i18n::tr;
use crate::selection::{self, Filter, Mods, Pick, PickKind, Selection};

/// How near two edges on screen tie for the edge choice menu.
pub(super) const EDGE_REACH: f32 = 6.0;
/// How far a press travels before it drags, FC1's AREA_DRAG_MIN_PX.
const DRAG_START: f32 = 4.0;

/// Which edges a pick may take: the view's band over a face, or an edge tool's whole grab radius.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EdgeReach {
    View,
    Tool,
}

#[derive(Default)]
pub struct Picking {
    pub selection: Selection,
    pub filter: Filter,
    /// The edge under the cursor, by scene body and edge index.
    pub hover_edge: Option<(usize, usize)>,
    /// Where the left button went down, while it has not moved far enough to drag.
    pub pressed: Option<(Point<Pixels>, Mods)>,
    /// A box select being dragged.
    pub area: Option<super::area::Drag>,
    /// Tied edges a click asked about, while their menu is open.
    pub choice: Option<super::choice::EdgeChoice>,
    /// The edge a menu or pick list row names, drawn over everything.
    pub lit_edge: Option<(usize, usize)>,
    /// Whether the face highlight is a row's, so clearing a row leaves another owner's highlight alone.
    lit_face: bool,
    /// The tool card's pick list row a click pinned lit.
    pub held_target: Option<usize>,
    /// The plane a running Mirror lights under the cursor, and whether Shift or Ctrl was held at the last move.
    pub hover_plane: Option<String>,
    pub mirror_keep: bool,
    /// Each scene body's edges.
    lines: Vec<Vec<Vec<Vec3>>>,
    reach: Vec<Option<(Vec3, Vec3)>>,
    pub ghosts: super::blend_tool::Ghosts,
    pub revision: u64,
}

impl Picking {
    pub fn rescan(&mut self, scene: &Scene) {
        self.lines = scene.bodies.iter().map(|b| edges::polylines(&b.source)).collect();
        self.reach = self.lines.iter().map(|l| edges::span_of(l)).collect();
        self.hover_edge = None;
        self.choice = None;
        self.lit_edge = None;
        self.held_target = None;
        let before = self.selection.picks.clone();
        self.selection.retain_bodies(|id| scene.body_index(id).is_some());
        let lines = &self.lines;
        self.selection.picks.retain_mut(|p| match p.selector() {
            Some(s) => resolve(scene, lines, &s).map(|found| *p = found).is_some(),
            None => true,
        });
        if self.selection.picks != before {
            self.revision += 1;
        }
    }

    pub fn lines(&self) -> &[Vec<Vec<Vec3>>] {
        &self.lines
    }

    /// The faces and bodies of `picks` by scene index, for the renderer's tint.
    pub fn tinted<'a>(picks: impl Iterator<Item = &'a Pick>, scene: &Scene) -> Vec<Selected> {
        let mut out: Vec<Selected> = Vec::new();
        let mut slots: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
        for p in picks {
            let Some(i) = p.body().and_then(|b| scene.body_index(b)) else { continue };
            let slot = *slots.entry(i).or_insert_with(|| {
                out.push((i, Some(Vec::new())));
                out.len() - 1
            });
            match (p, &mut out[slot].1) {
                (Pick::Body { .. }, faces) => *faces = None,
                (Pick::Face { face, .. }, Some(faces)) => faces.push(*face),
                _ => {}
            }
        }
        out.retain(|(_, f)| f.as_ref().is_none_or(|f| !f.is_empty()));
        out
    }
}

pub fn mods(m: &Modifiers) -> Mods {
    Mods { ctrl: m.control || m.platform, shift: m.shift }
}

impl Viewport {
    pub(super) fn tint(&self) -> Vec<Selected> {
        let armed = self.arm_picks();
        Picking::tinted(self.shown_picks().iter().chain(&armed), &self.scene)
    }

    pub fn selection(&self) -> &Selection {
        &self.picking.selection
    }

    pub fn set_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.picking.filter = filter;
        self.say(tr!("viewport.filterSaid", filter = filter.label().to_lowercase()), cx);
    }

    pub fn set_selection(&mut self, picks: Vec<Pick>, cx: &mut Context<Self>) {
        if self.picking.selection.picks != picks {
            if !picks.is_empty() {
                self.light = None;
            }
            self.picking.selection.picks = picks;
            self.picking.revision += 1;
            cx.notify();
        }
    }

    pub fn clear_selection(&mut self, cx: &mut Context<Self>) {
        self.set_selection(Vec::new(), cx);
    }

    pub(super) fn screen(&self) -> impl Fn(Vec3) -> Option<Vec2> + '_ {
        let b = self.bounds;
        let (w, h) = (b.size.width.as_f32().max(1.0), b.size.height.as_f32().max(1.0));
        let m = self.camera.projection(w / h) * self.camera.view();
        move |p: Vec3| {
            let c = m * p.extend(1.0);
            (c.w > 1e-6).then(|| Vec2::new((c.x / c.w + 1.0) * 0.5 * w, (1.0 - c.y / c.w) * 0.5 * h))
        }
    }

    /// The face and the edge under `position`, an edge hidden behind the surface on its sight line left out.
    pub(super) fn picks_at(
        &self,
        position: Point<Pixels>,
        reach: EdgeReach,
    ) -> (Option<Pick>, Option<(usize, usize, Pick)>) {
        let (face, edge) = self.picks_ranked(position, reach);
        (face, edge.map(|(bi, ei, pick, _)| (bi, ei, pick)))
    }

    /// The reach a click or hover asks for now: an edge tool's whole grab radius, else the view's.
    pub(super) fn edge_reach(&self) -> EdgeReach {
        let blend_tool = self.tool.as_ref().zip(self.doc()).and_then(|(t, d)| crate::tools::feature(d, &t.feature));
        let blend_tool =
            blend_tool.and_then(|f| f.get("type")?.as_str()).is_some_and(crate::tools::treatment::is_blend);
        match blend_tool || self.blend.is_some() || self.arm().is_some_and(|a| a.kind == PickKind::Edge) {
            true => EdgeReach::Tool,
            false => EdgeReach::View,
        }
    }

    /// `picks_at` with the edge's rank, FundaCAD 1's rankPx, its screen distance pushed back for a smooth edge.
    /// FC1 picking.ts pick and pickEdge: candidates in rank order, the first in its band (View over a face) whose
    /// own point is in sight.
    pub(super) fn picks_ranked(&self, position: Point<Pixels>, reach: EdgeReach) -> (Option<Pick>, Option<EdgeHit>) {
        let (origin, dir) = self.ray_at(position);
        let hit = self.pick_ray(origin, dir);
        let face = hit.map(|h| {
            let body = self.scene.bodies[h.body].source.id.clone();
            Pick::Face { body, face: h.face, point: h.point.to_array(), normal: h.normal.to_array() }
        });
        let local = position - self.bounds.origin;
        let cursor = Vec2::new(local.x.as_f32(), local.y.as_f32());
        let project = self.screen();
        let mut cands: Vec<(usize, edges::Near, f32)> = Vec::new();
        for (bi, lines) in self.picking.lines.iter().enumerate() {
            let reach = self.picking.reach.get(bi).copied().flatten();
            if reach.is_some_and(|(lo, hi)| !edges::box_near(lo, hi, &project, cursor, edges::GRAB_PX)) {
                continue;
            }
            let smooth = &self.scene.bodies[bi].source.edges.smooth;
            for n in edges::within(lines, &project, cursor, edges::GRAB_PX) {
                if !self.clipped(n.point) {
                    cands.push((bi, n, edges::rank(&n, smooth)));
                }
            }
        }
        cands.sort_by(|a, b| a.2.total_cmp(&b.2));
        let banded = reach == EdgeReach::View && hit.is_some();
        let mut face_band = None;
        let mut spent = 0;
        let best = cands.into_iter().find(|(bi, n, _)| {
            if banded {
                let band = *face_band.get_or_insert_with(|| edges::band_px(hit.and_then(|h| self.face_extent_px(&h))));
                let smooth = self.scene.bodies[*bi].source.edges.smooth.contains(&(n.edge as u32));
                let boost = match smooth {
                    true => 0.0,
                    false => edges::short_boost_px(self.edge_length_px(*bi, n.edge)),
                };
                if n.distance > edges::band_for(band, boost, smooth) {
                    return false;
                }
            }
            if spent >= edges::SIGHT_BUDGET {
                return false;
            }
            spent += self.scene.bodies.len().max(1);
            self.sees(n.point)
        });
        let edge = best.and_then(|(bi, n, rank)| Some((bi, n.edge, self.edge_pick(bi, n.edge)?, rank)));
        (face, edge)
    }

    /// Whether nothing on the sight line from the eye to `p` lies in front of it, FC1's pointVisible.
    pub(super) fn sees(&self, p: Vec3) -> bool {
        let Some(s) = self.screen()(p) else { return false };
        let (origin, dir) = self.ray_at(self.bounds.origin + point(px(s.x), px(s.y)));
        let surface = self.pick_ray(origin, dir).map(|h| (h.point - origin).dot(dir));
        !edges::occluded((p - origin).dot(dir), surface, self.radius * 2.0)
    }

    /// The short side of the face's box on screen, from up to 256 of its triangles, FC1's faceScreenExtentPx.
    fn face_extent_px(&self, hit: &super::pick::Hit) -> Option<f32> {
        let body = self.scene.bodies.get(hit.body)?;
        let tris: Vec<usize> = (0..body.indices.len() / 3)
            .filter(|t| body.vertices[body.indices[t * 3] as usize].face == hit.face)
            .collect();
        let project = self.screen();
        let corners = edges::sample_indices(tris.len(), 256)
            .into_iter()
            .map(|k| tris[k])
            .flat_map(|k| (0..3).map(move |c| k * 3 + c))
            .filter_map(|i| project(body.vertices[body.indices[i] as usize].position()));
        edges::screen_extent(corners).map(|(min, _)| min)
    }

    /// The long side of the edge's box on screen, small only for an edge seen nearly end on.
    fn edge_length_px(&self, bi: usize, ei: usize) -> Option<f32> {
        let line = self.picking.lines.get(bi)?.get(ei)?;
        let project = self.screen();
        edges::screen_extent(line.iter().filter_map(|p| project(*p))).map(|(_, max)| max)
    }

    pub(super) fn edge_pick(&self, bi: usize, ei: usize) -> Option<Pick> {
        let line = self.picking.lines.get(bi)?.get(ei)?;
        let body = self.scene.bodies.get(bi)?.source.id.clone();
        let dir = edges::straight(line).map(|d| d.to_array());
        Some(Pick::Edge { body, edge: ei as u32, mid: edges::midpoint(line)?.to_array(), dir })
    }

    /// Lights `pick` over the model as a hover does, for a menu or pick list row; None clears it.
    pub fn light(&mut self, pick: Option<Pick>, cx: &mut Context<Self>) {
        let edge = match &pick {
            Some(Pick::Edge { body, edge, .. }) => self.scene.body_index(body).map(|b| (b, *edge as usize)),
            _ => None,
        };
        let face = match pick {
            Some(Pick::Face { body, face, .. }) => Some((body, face)),
            Some(Pick::Body { body }) => Some((body, super::renderer::WHOLE)),
            _ => None,
        };
        if edge != self.picking.lit_edge {
            self.picking.lit_edge = edge;
            cx.notify();
        }
        if face.is_some() || std::mem::take(&mut self.picking.lit_face) {
            self.picking.lit_face = face.is_some();
            self.set_highlight(face, cx);
        }
    }

    pub(super) fn hover_edge_at(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let hit = match self.picking.filter {
            Filter::Bodies => None,
            _ => self.picks_ranked(position, self.edge_reach()).1,
        };
        let on_member = self.blend_hover(position, hit.as_ref(), cx);
        let took = hit.map(|(b, e, ..)| (b, e)).filter(|_| !on_member);
        let took = took.filter(|_| self.arm().is_none_or(|a| a.kind == PickKind::Edge));
        if took != self.picking.hover_edge {
            self.picking.hover_edge = took;
            cx.notify();
        }
    }

    /// A click that did not drag: a target pick while one is armed, else the selection.
    pub(super) fn click(&mut self, position: Point<Pixels>, mods: Mods, cx: &mut Context<Self>) {
        self.picking.choice = None;
        if self.stress_click(position, mods, cx) {
            return;
        }
        let (face, ranked) = self.picks_ranked(position, self.edge_reach());
        let hit = ranked.as_ref().map(|(bi, ei, p, _)| (*bi, *ei, p.clone()));
        if self.inspect_takes_click() {
            return self.inspect_click(face, hit, cx);
        }
        let edge = hit.as_ref().map(|(_, _, p)| p.clone());
        // As FC1 toolBusy, a click away from a Move the selection gizmo started commits it, then selects as usual.
        if super::session::click_settles(self.running()) {
            self.finish(true, cx);
        }
        if let Some(arm) = self.arm() {
            let body = face.as_ref().or(edge.as_ref()).and_then(|p| p.body()).map(|b| Pick::Body { body: b.into() });
            if (mods.shift || mods.ctrl) && self.mirror_keeps(arm) {
                if let Some(body) = body {
                    self.mirror_add(body, cx);
                }
                return;
            }
            let pick = match arm.kind {
                PickKind::Edge if arm.field == "axisRef" => edge.or(face),
                PickKind::Edge => edge,
                PickKind::Face if self.arm_takes_plane() => self.plane_pick(position).or(face),
                PickKind::Face | PickKind::Point => face,
                PickKind::Body => body,
                PickKind::Area => self.area_pick(position),
                PickKind::Plane => self.plane_pick(position).or(face),
                PickKind::Sketch => self.sketch_curve_pick(position),
            };
            match pick {
                Some(pick) => {
                    let to_depth = arm.kind == PickKind::Area && !(mods.ctrl || mods.shift);
                    let to_depth = to_depth && self.extrude_regions() == Some(arm);
                    self.pick_target(pick, mods.shift, cx);
                    // As pressPullTool.ts commitUpTo, the stop face commits at once.
                    if arm == crate::tools::build::UP_TO && self.arm().is_none() {
                        cx.emit(super::PopupCommit);
                    }
                    // As extrudeTool.ts, a plain click on a profile goes to depth, Ctrl-click gathers more.
                    if to_depth && self.holds_targets() {
                        self.set_arm(None, cx);
                    }
                }
                None if arm.kind == PickKind::Area => {
                    self.popup_click(false, cx);
                }
                None => {}
            }
            return;
        }
        if mods.ctrl && self.ctrl_push_face(face.as_ref(), cx) {
            return;
        }
        if (mods.ctrl || mods.shift) && self.regather_area(position, cx) {
            return;
        }
        if self.blend_click(position, ranked.as_ref(), mods.shift, cx) {
            return;
        }
        if self.carry_click(position, face.as_ref(), edge.is_some(), cx) {
            return;
        }
        if mods.ctrl || mods.shift {
            let f = self.running().zip(self.doc()).and_then(|(run, doc)| crate::tools::feature(doc, &run.feature));
            let moving = f.map(super::popup_spot::moving_picks).unwrap_or_default();
            if super::popup_spot::merge_picks(&mut self.picking.selection.picks, moving) {
                self.picking.revision += 1;
                cx.notify();
            }
        }
        if self.popup_click(face.is_some() || edge.is_some(), cx) {
            return;
        }
        let additive = mods.ctrl || mods.shift;
        let dwelt = self.dwelt_under(face.as_ref());
        // As FC1, a shown sketch's area is taken over the face it lies on, an edge still over both.
        let area = edge.is_none().then(|| self.free_area_at(position)).flatten();
        let pick = area
            .or_else(|| self.plane_pick(position))
            .or_else(|| selection::resolve(self.picking.filter, &self.picking.selection, face, edge, additive, dwelt));
        // Asked before the selection is touched, so dismissing the menu leaves it as it was.
        if matches!(pick, Some(Pick::Edge { .. })) && self.offer_edge_choice(position, mods, cx) {
            return;
        }
        let before = self.picking.selection.clone();
        self.picking.selection.click(pick, mods);
        if before != self.picking.selection {
            self.picking.revision += 1;
            cx.notify();
        }
    }

    /// Whether a press at `from` has moved far enough to `to` to be a drag.
    pub(super) fn dragged(from: Point<Pixels>, to: Point<Pixels>) -> bool {
        let d = to - from;
        Vec2::new(d.x.as_f32(), d.y.as_f32()).length() > DRAG_START
    }

    /// Draws the hovered edge and the selected ones over the model.
    pub(super) fn paint_edges(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        let (picked, hover) =
            (Hsla::from(gpui::rgb(super::highlight::SELECT)), Hsla::from(gpui::rgb(super::highlight::HOVER)));
        let project = self.screen();
        let mut draw = |bi: usize, ei: usize, color: Hsla, width: f32| {
            let Some(line) = self.picking.lines.get(bi).and_then(|l| l.get(ei)) else { return };
            let pts: Vec<Point<Pixels>> = line
                .iter()
                .filter_map(|p| project(*p))
                .map(|s| point(bounds.origin.x + px(s.x), bounds.origin.y + px(s.y)))
                .collect();
            if pts.len() < 2 {
                return;
            }
            let mut path = PathBuilder::stroke(px(width));
            path.move_to(pts[0]);
            for p in &pts[1..] {
                path.line_to(*p);
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        };
        for p in self.shown_picks() {
            let Pick::Edge { body, edge, .. } = p else { continue };
            if let Some(bi) = self.scene.body_index(body) {
                draw(bi, *edge as usize, picked, 3.0);
            }
        }
        for (bi, ei) in self.arm_edges() {
            draw(bi, ei, picked, 3.0);
        }
        if let Some((bi, ei)) = self.picking.hover_edge {
            draw(bi, ei, hover, 2.0);
        }
        if let Some((bi, ei)) = self.picking.lit_edge {
            draw(bi, ei, hover, 4.0);
        }
        self.paint_blend_ghosts(bounds, picked, hover, window);
    }
}

#[cfg(test)]
#[path = "pick_intent_tests.rs"]
mod tests;
