//! Hover and click picking in the view, the selection it keeps and the edges it draws over the model.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use glam::{Mat4, Vec2, Vec3};
use gpui::*;

use super::blend_tool::EdgeHit;
use super::edges;
use super::renderer::Selected;
use super::resolve::{resolve_with, Boxes};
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
    /// The hovered edge when a drag across it would start a fillet, which shows the drag cursor.
    pub drag_edge: Option<(usize, usize)>,
    /// Where the held press went down and the bare edge it landed on, if one that drags into a fillet.
    pub(super) edge_press: Option<(Point<Pixels>, Option<super::edge_drag::Grab>)>,
    /// Where the left button went down, while it has not moved far enough to drag.
    pub pressed: Option<(Point<Pixels>, Mods)>,
    /// The held press is the second of a double click that may open the step under it.
    pub(super) double: bool,
    /// Where the last plain click that reached its release landed, until the next left press.
    pub(super) first_click: Option<Point<Pixels>>,
    /// A box select being dragged.
    pub area: Option<super::area::Drag>,
    /// What a menu offers to pick, while it is open.
    pub choice: Option<super::choice::PickChoice>,
    /// The edge a menu or pick list row names, drawn over everything.
    pub lit_edge: Option<(usize, usize)>,
    /// The vertex such a row names.
    pub(super) lit_spot: Option<Vec3>,
    /// The outline of the face or body such a row names, drawn as `lit_edge` is.
    pub(super) lit_through: Vec<Vec<Vec3>>,
    /// The plane the bracket keys light.
    pub lit_plane: Option<String>,
    /// Whether the face highlight is a row's, so clearing a row leaves another owner's highlight alone.
    lit_face: bool,
    /// The tool card's pick list row a click pinned lit.
    pub held_target: Option<usize>,
    /// The plane a running Mirror lights under the cursor, and whether Shift or Ctrl was held at the last move.
    pub hover_plane: Option<String>,
    pub mirror_keep: bool,
    /// Each scene body's edges.
    lines: Vec<edges::Lines>,
    reach: Vec<Option<(Vec3, Vec3)>>,
    groups: Vec<std::sync::Arc<Vec<edges::Group>>>,
    pub ghosts: super::blend_tool::Ghosts,
    pub revision: u64,
    /// How many of those changes a rebuild made, by hiding or taking what was picked.
    dropped: u64,
    screen: RefCell<ScreenCache>,
    /// The last ray `pick_ray` cast and its hit, since a hover asks the same ray for the face and again for the edges.
    pub(super) last_ray: Cell<Option<(RayKey, Option<super::pick::Hit>)>>,
    pub(super) crease: Cell<super::crease::Cache>,
}

pub(super) type RayKey = (Vec3, Vec3, u64, Option<crate::inspect::section::Section>);

/// What a still camera puts on screen, kept from one hover to the next.
#[derive(Default)]
struct ScreenCache {
    camera: Option<(Mat4, Vec2)>,
    /// Each body's edge box on screen, the outer None until a hover first asks.
    boxes: Vec<Option<Option<(Vec2, Vec2)>>>,
    groups: HashMap<usize, Vec<Option<Option<(Vec2, Vec2)>>>>,
    lines: HashMap<(usize, usize), Vec<edges::ScreenLine>>,
}

impl ScreenCache {
    fn hold(&mut self, camera: (Mat4, Vec2), bodies: usize) {
        if self.camera != Some(camera) || self.boxes.len() != bodies {
            *self = Self { camera: Some(camera), boxes: vec![None; bodies], ..Self::default() };
        }
    }
}

impl Picking {
    pub fn rescan(&mut self, scene: &Scene) {
        self.lines = scene.bodies.iter().map(|b| b.lines.clone()).collect();
        self.reach = scene.bodies.iter().map(|b| b.lines_reach).collect();
        self.groups = scene.bodies.iter().map(|b| b.line_groups.clone()).collect();
        self.hover_edge = None;
        self.drag_edge = None;
        self.edge_press = None;
        self.screen = RefCell::default();
        self.last_ray.set(None);
        self.choice = None;
        self.lit_edge = None;
        self.lit_spot = None;
        self.lit_through = Vec::new();
        self.held_target = None;
        let before = self.selection.picks.clone();
        self.selection.retain_bodies(|id| scene.body_index(id).is_some());
        let lines = &self.lines;
        let mut boxes = Boxes::default();
        self.selection.picks.retain_mut(|p| match p.selector() {
            Some(s) => resolve_with(scene, lines, &s, &mut boxes).map(|found| *p = found).is_some(),
            None => true,
        });
        if self.selection.picks != before {
            self.revision += 1;
            self.dropped += 1;
        }
    }

    /// Takes the edges of scene body `i` alone, for a mesh swapped in place without a rebuild.
    pub fn rescan_body(&mut self, scene: &Scene, i: usize) {
        let (Some(b), Some(lines)) = (scene.bodies.get(i), self.lines.get_mut(i)) else { return };
        *lines = b.lines.clone();
        self.reach[i] = b.lines_reach;
        self.groups[i] = b.line_groups.clone();
        self.screen = RefCell::default();
        self.last_ray.set(None);
    }

    pub fn lines(&self) -> &[edges::Lines] {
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
                (Pick::Face { face, .. }, Some(faces)) => match scene.run(i, *face) {
                    Some(run) if faces.contains(&run[0]) => {}
                    Some(run) => faces.extend(run),
                    None => faces.push(*face),
                },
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
        let mut tinted = Picking::tinted(self.shown_picks().iter().chain(&armed), &self.scene);
        tinted.extend(self.prop_tint());
        tinted
    }

    pub fn selection(&self) -> &Selection {
        &self.picking.selection
    }

    /// Bumped by every change of the selection but a rebuild's, and by a click on nothing.
    pub fn selection_revision(&self) -> u64 {
        self.picking.revision - self.picking.dropped
    }

    /// Bumped when a rebuild changes the selection, as when a picked body is hidden or gone.
    pub fn dropped_revision(&self) -> u64 {
        self.picking.dropped
    }

    pub fn set_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.picking.filter = filter;
        self.say(tr!("viewport.filterSaid", filter = filter.label()), cx);
    }

    pub fn set_selection(&mut self, picks: Vec<Pick>, cx: &mut Context<Self>) {
        if self.picking.selection.picks != picks {
            if !picks.is_empty() {
                self.light = None;
                self.prop = Default::default();
            }
            self.picking.selection.picks = picks;
            self.picking.revision += 1;
            cx.notify();
        }
    }

    pub fn clear_selection(&mut self, cx: &mut Context<Self>) {
        self.set_selection(Vec::new(), cx);
    }

    pub(super) fn screen_camera(&self) -> (Mat4, Vec2) {
        let b = self.win.bounds;
        let (w, h) = (b.size.width.as_f32().max(1.0), b.size.height.as_f32().max(1.0));
        (self.win.camera.projection(w / h) * self.win.camera.view(), Vec2::new(w, h))
    }

    pub(super) fn screen(&self) -> impl Fn(Vec3) -> Option<Vec2> + '_ {
        let (m, Vec2 { x: w, y: h }) = self.screen_camera();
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
        // A part shown apart is taken whole, but for the flat face a draft check asks for.
        if self.exploded().is_some() {
            let face = hit.map(|h| {
                let body = self.scene.bodies[h.body].source.id.clone();
                if !self.draft_aiming() {
                    return Pick::Body { body };
                }
                let point = (h.point - self.apart_of(h.body)).to_array();
                Pick::Face { body, face: h.face, point, normal: h.normal.to_array() }
            });
            return (face, None);
        }
        let face = hit.map(|h| {
            let body = self.scene.bodies[h.body].source.id.clone();
            Pick::Face { body, face: h.face, point: h.point.to_array(), normal: h.normal.to_array() }
        });
        let local = position - self.win.bounds.origin;
        let cursor = Vec2::new(local.x.as_f32(), local.y.as_f32());
        let project = self.screen();
        let mut cands: Vec<(usize, edges::Near, f32)> = Vec::new();
        let mut cache = self.picking.screen.borrow_mut();
        cache.hold(self.screen_camera(), self.picking.lines.len());
        let ScreenCache { boxes, groups: group_boxes, lines: shots, .. } = &mut *cache;
        for (bi, lines) in self.picking.lines.iter().enumerate() {
            let Some((lo, hi)) = self.picking.reach.get(bi).copied().flatten() else { continue };
            let shot = *boxes[bi].get_or_insert_with(|| edges::box_on_screen(lo, hi, &project));
            if !edges::near_box(shot, cursor, edges::GRAB_PX) {
                continue;
            }
            let body = &self.scene.bodies[bi];
            let line_groups = &self.picking.groups[bi];
            let group_shots = group_boxes.entry(bi).or_insert_with(|| vec![None; line_groups.len()]);
            for (gi, g) in line_groups.iter().enumerate() {
                let shot = *group_shots[gi].get_or_insert_with(|| edges::box_on_screen(g.lo, g.hi, &project));
                if !edges::near_box(shot, cursor, edges::GRAB_PX) {
                    continue;
                }
                let part = &lines[g.lines.clone()];
                let screen = shots.entry((bi, gi)).or_insert_with(|| edges::on_screen(part, &project));
                for n in edges::within_on_screen(part, screen, &project, cursor, edges::GRAB_PX) {
                    let n = edges::Near { edge: n.edge + g.lines.start, ..n };
                    if !self.clipped(n.point) {
                        cands.push((bi, n, edges::rank(&n, &body.source.edges.smooth)));
                    }
                }
            }
        }
        drop(cache);
        cands.sort_by(|a, b| a.2.total_cmp(&b.2));
        let banded = reach == EdgeReach::View && hit.is_some();
        let mut spent = 0;
        let best = cands.into_iter().find(|(bi, n, _)| {
            let smooth = self.scene.bodies[*bi].source.edges.smooth.contains(&(n.edge as u32));
            if reach == EdgeReach::View && n.distance > edges::band_px(smooth && hit.is_some()) {
                return false;
            }
            if hit.filter(|_| banded).is_some_and(|h| !self.wide_enough(&h, cursor, n.point)) {
                return false;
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
        let (origin, dir) = self.ray_at(self.win.bounds.origin + point(px(s.x), px(s.y)));
        let surface = self.pick_ray(origin, dir).map(|h| (h.point - origin).dot(dir));
        !edges::occluded((p - origin).dot(dir), surface, self.radius * 2.0)
    }

    /// Whether the hit face still lies twice as far from the edge point `p` past the cursor, so a narrow face keeps its
    /// middle third.
    fn wide_enough(&self, hit: &super::pick::Hit, cursor: Vec2, p: Vec3) -> bool {
        let Some(probe) = self.screen()(p).and_then(|e| edges::third_probe(cursor, e)) else { return true };
        let (origin, dir) = self.ray_at(self.win.bounds.origin + point(px(probe.x), px(probe.y)));
        self.pick_ray(origin, dir).is_some_and(|h| (h.body, h.face) == (hit.body, hit.face))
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
        let plane = match &pick {
            Some(Pick::Plane { id }) => Some(id.clone()),
            _ => None,
        };
        let face = match pick {
            Some(Pick::Face { body, face, .. }) => Some((body, face)),
            Some(Pick::Body { body }) => Some((body, super::renderer::WHOLE)),
            _ => None,
        };
        if plane != self.picking.lit_plane {
            self.picking.lit_plane = plane;
            cx.notify();
        }
        if edge != self.picking.lit_edge {
            self.picking.lit_edge = edge;
            cx.notify();
        }
        if face.is_some() || std::mem::take(&mut self.picking.lit_face) {
            self.picking.lit_face = face.is_some();
            self.set_highlight(face, cx);
        }
    }

    /// Lights a vertex row, as the next point of a running pick of points, None puts it out.
    pub fn light_spot(&mut self, spot: Option<crate::tools::Spot>, cx: &mut Context<Self>) {
        if self.point_picking() {
            return self.point_pick_show(spot.map(|s| (s, super::gizmo::parts::PointKind::Corner)), cx);
        }
        let at = spot.map(|s| s.at);
        if at != self.picking.lit_spot {
            self.picking.lit_spot = at;
            cx.notify();
        }
    }

    /// Whether `spot` is the one lit. A row further down hears the pointer come before the last one hears it leave.
    pub fn spot_lit(&self, spot: &crate::tools::Spot) -> bool {
        self.point_live().or(self.picking.lit_spot) == Some(spot.at)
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
        self.len_close();
        if self.stress_click(position, mods, cx) || self.prop_click(position, cx) {
            return;
        }
        self.select_prop(None, cx);
        let (face, ranked) = self.picks_ranked(position, self.edge_reach());
        let hit = ranked.as_ref().map(|(bi, ei, p, _)| (*bi, *ei, p.clone()));
        if self.inspect_takes_click() {
            if let Some((_, _, edge)) = &hit {
                self.len_spot(edge, position);
            }
            return self.inspect_click(face, hit, cx);
        }
        let edge = hit.as_ref().map(|(_, _, p)| p.clone());
        // As FC1 toolBusy, a click away from a Move the selection gizmo started commits it, then selects as usual.
        // A joint or a drive goes through `popup_click` below, which enters what its box holds first.
        if super::session::click_settles(self.running()) && !self.axis_placing() {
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
            if self.curve_picking() {
                return self.curve_click(position, cx);
            }
            if self.bridge_picking() {
                return self.bridge_take(self.bridge_end_under(position), cx);
            }
            let on_model = face.is_some() || edge.is_some();
            let pick = match arm.kind {
                PickKind::Edge if arm.field == "axisRef" => edge.or_else(|| face.clone()),
                PickKind::Edge if self.picks_path() => {
                    self.curve_under(position).or(edge).or_else(|| self.sketch_curve_pick(position))
                }
                PickKind::Edge => edge,
                _ if arm == crate::tools::cutters::CUTTERS => match self.picking.filter {
                    Filter::Bodies => body,
                    _ => {
                        self.plane_pick(position).or_else(|| self.sketch_curve_pick(position)).or_else(|| face.clone())
                    }
                },
                PickKind::Face if self.arm_takes_plane() => self.plane_pick(position).or_else(|| face.clone()),
                PickKind::Face | PickKind::Point => face.clone(),
                PickKind::Body if self.arm_takes_plane() => self.plane_pick(position).or(body),
                PickKind::Body => body,
                PickKind::Area if arm == crate::tools::build::EMBOSS_PROFILE => {
                    // A thin profile may fall entirely inside the screen-space curve tolerance.
                    // Give its interior priority and allow the outline from the outside.
                    self.area_pick(position).or_else(|| self.sketch_curve_pick(position))
                }
                PickKind::Area => self.area_pick(position),
                PickKind::Plane => self.plane_pick(position).or_else(|| face.clone()),
                PickKind::Sketch if arm == crate::tools::build::PATH => self.path_pick(position),
                PickKind::Sketch => self.sketch_curve_pick(position),
            };
            match pick {
                Some(pick) => {
                    let to_depth = arm.kind == PickKind::Area && !(mods.ctrl || mods.shift);
                    let to_depth = to_depth && self.extrude_regions() == Some(arm);
                    // Likewise one edge of a pattern's path is the path, Ctrl-click joins more to it.
                    let to_depth = to_depth || (self.picks_path() && !(mods.ctrl || mods.shift));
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
                None if arm.kind == PickKind::Area || (!on_model && self.holds_targets()) => {
                    self.popup_click(on_model, cx);
                }
                None if arm == crate::tools::joint::MATE || arm == crate::tools::joint::TO => {
                    self.say(crate::i18n::t("tool.joint.noBody"), cx);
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
        let on_model = face.is_some() || edge.is_some();
        if self.blend_click(position, ranked.as_ref(), on_model, mods.shift, cx) {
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
        if self.popup_click(on_model, cx) {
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
        // Counted even with nothing picked, as an Items row the view cannot show clears by it too.
        let cleared = pick.is_none() && !additive;
        if let Some(edge) = &pick {
            self.len_spot(edge, position);
        }
        let mut held = std::mem::take(&mut self.picking.selection);
        held.click_by(pick, mods, |a, b| self.same_face(a, b));
        self.picking.selection = held;
        if cleared || before != self.picking.selection {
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
        let ground = self.win.background.iter().fold(0, |c, b| c << 8 | u32::from(*b));
        let picked =
            self.win.select.map_or(super::highlight::SELECT, |own| super::pick_color::edge_select(own, ground));
        let (picked, hover) = (Hsla::from(gpui::rgb(picked)), Hsla::from(gpui::rgb(super::highlight::HOVER)));
        let project = self.screen();
        let origin = Vec2::new(bounds.origin.x.as_f32(), bounds.origin.y.as_f32());
        let mut stroke = |lines: &[Vec<Vec3>], at: Vec3, color: Hsla, width: f32| {
            let mut path = PathBuilder::stroke(px(width));
            let mut drawn = false;
            for line in lines {
                let pts: Vec<Point<Pixels>> = line
                    .iter()
                    .filter_map(|p| project(*p + at))
                    .map(|s| point(bounds.origin.x + px(s.x), bounds.origin.y + px(s.y)))
                    .collect();
                if pts.len() < 2 {
                    continue;
                }
                drawn = true;
                path.move_to(pts[0]);
                for p in &pts[1..] {
                    path.line_to(*p);
                }
            }
            if let Some(path) = drawn.then(|| path.build().ok()).flatten() {
                window.paint_path(path, color);
            }
        };
        if !self.picking.lit_through.is_empty() {
            stroke(&self.picking.lit_through, Vec3::ZERO, hover, 2.0);
        }
        let mut draw = |bi: usize, ei: usize, color: Hsla, width: f32| {
            let Some(line) = self.picking.lines.get(bi).and_then(|l| l.get(ei)) else { return };
            stroke(std::slice::from_ref(line), self.apart_of(bi), color, width);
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
        if let Some(s) = self.picking.lit_spot.and_then(&project) {
            super::point_pick::mark(window, Vec2::new(s.x, s.y) + origin, hover);
        }
    }
}

#[cfg(test)]
#[path = "pick_intent_tests.rs"]
mod tests;
