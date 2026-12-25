//! A bare edge dragged across starts the fillet the selected edges' handle does, on the square edges `edge_sharp`
//! lets through only, so a click or a slip on any edge still selects.

#[cfg(test)]
#[path = "edge_drag_tests.rs"]
mod tests;

use glam::{Vec2, Vec3};
use gpui::*;

use super::blend::Target;
use super::edge_sharp::{self, Intent};
use super::select::EdgeReach;
use super::Viewport;
use crate::edgedrag::Treatment;
use crate::selection::{Filter, Mods, Pick};

/// The edge a press landed on, by scene body and edge index, and its pick.
#[derive(Clone)]
pub(super) struct Grab {
    pub bi: usize,
    pub ei: usize,
    pub pick: Pick,
}

impl Viewport {
    /// Whether edge `ei` of scene body `bi` drags into a fillet, as `edge_sharp` reads it with the history's owners.
    pub(super) fn edge_drags(&self, bi: usize, ei: usize) -> bool {
        let Some(body) = self.scene.bodies.get(bi) else { return false };
        let doc = self.doc();
        let blend_owned = |face: u32| {
            let kind =
                body.owner(face).zip(doc).and_then(|(id, d)| crate::tools::feature(d, id)?.get("type")?.as_str());
            kind.and_then(Treatment::of).is_some()
        };
        let smooth = body.source.edges.smooth.contains(&(ei as u32));
        body.sharpness().is_some_and(|s| s.drags(ei, smooth, blend_owned))
    }

    fn edge_drag_open(&self) -> bool {
        crate::prefs::direct_edit::edge_drag() && self.area_allowed() && self.picking.filter != Filter::Bodies
    }

    /// The bare edge under `position` that a drag across turns into a fillet. A selected edge has its handle instead.
    pub(super) fn drag_edge_at(&self, position: Point<Pixels>) -> Option<Grab> {
        if !self.edge_drag_open() {
            return None;
        }
        self.edge_under(position)
    }

    /// By the rule the hover lights an edge with, off the model beside an outline too.
    pub(super) fn edge_under(&self, position: Point<Pixels>) -> Option<Grab> {
        let (bi, ei, pick) = self.picks_at(position, EdgeReach::View).1?;
        if self.picking.selection.has(&pick) || !self.edge_drags(bi, ei) {
            return None;
        }
        Some(Grab { bi, ei, pick })
    }

    /// Lights the hovered edge's drag cue when it qualifies.
    pub(super) fn edge_drag_hover(&mut self, cx: &mut Context<Self>) {
        let next = self
            .picking
            .hover_edge
            .filter(|_| self.edge_drag_open())
            .filter(|&(bi, ei)| self.edge_drags(bi, ei))
            .filter(|&(bi, ei)| self.edge_pick(bi, ei).is_none_or(|p| !self.picking.selection.has(&p)));
        if next != self.picking.drag_edge {
            self.picking.drag_edge = next;
            cx.notify();
        }
    }

    pub(super) fn edge_drag_cursor(&self) -> Option<CursorStyle> {
        let shown = self.picking.drag_edge.is_some() && self.win.pointer.is_some() && self.edge_drag_open();
        shown.then_some(CursorStyle::OpenHand)
    }

    /// The edge's point nearest `at` on screen, with the edge's tangent in the world and its direction on screen there.
    pub(super) fn edge_spot(&self, bi: usize, ei: usize, at: Vec2) -> Option<(Vec3, Vec3, Vec2)> {
        let line = self.picking.lines().get(bi)?.get(ei)?;
        let project = self.screen();
        let mut best: Option<(f32, usize, Vec3, Vec3)> = None;
        for (i, w) in line.windows(2).enumerate() {
            let (Some(a), Some(b)) = (project(w[0]), project(w[1])) else { continue };
            let ab = b - a;
            let t =
                if ab.length_squared() > 0.0 { ((at - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
            let d = at.distance(a + ab * t);
            if best.is_none_or(|(bd, ..)| d < bd) {
                let Some(tangent) = (w[1] - w[0]).try_normalize() else { continue };
                best = Some((d, i, w[0].lerp(w[1], t), tangent));
            }
        }
        let (_, i, p, t) = best?;
        // A curved edge's own segments can be shorter on screen than the end on test, so its direction spans a few.
        let (a, b) = (i.saturating_sub(2), (i + 3).min(line.len() - 1));
        let screen = project(line[b]).zip(project(line[a])).map_or(Vec2::ZERO, |(b, a)| b - a);
        Some((p, t, screen))
    }

    /// A held press on a bare square edge, once it has moved to `to`: waits, starts the fillet, or hands the press back
    /// to the select and box select it would have been. True while it keeps the press.
    pub(super) fn edge_drag_move(
        &mut self,
        at: Point<Pixels>,
        to: Point<Pixels>,
        mods: Mods,
        fine: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let grab = match &self.picking.edge_press {
            Some((p, g)) if *p == at => g.clone(),
            _ => {
                let on_knob = self.blend_on_knob(at) || self.area_on_knob(at);
                let g = may_start(on_knob, mods).then(|| self.drag_edge_at(at)).flatten();
                self.picking.edge_press = Some((at, g.clone()));
                g
            }
        };
        let Some(grab) = grab else { return false };
        let (from, here) = (self.local(at), self.local(to));
        let spot = self.edge_spot(grab.bi, grab.ei, from);
        match edge_sharp::intent(here - from, spot.map(|(.., s)| s)) {
            Intent::Pass => {
                self.picking.edge_press = Some((at, None));
                false
            }
            Intent::Wait => true,
            Intent::Blend => {
                let Some((anchor, tangent, _)) = spot else { return false };
                self.picking.pressed = None;
                self.picking.edge_press = None;
                let t = Target { edges: grab.pick.selector().into_iter().collect(), anchor, tangent: Some(tangent) };
                // It counts from where the travel became a drag, so the size starts at 0.
                let from = at + (to - at) * (edge_sharp::DRAG_PX / (here - from).length());
                if self.blend_start(t, from, false, cx) {
                    self.blend_dragged();
                    self.blend_to(to, fine, cx);
                }
                true
            }
        }
    }
}

pub(super) fn beside(at: Point<Pixels>, by: Vec2) -> Point<Pixels> {
    at + point(px(by.x), px(by.y))
}

/// Whether a press may become an edge drag at all: never on a handle's knob, which keeps its own drag, nor with Shift
/// or Ctrl, which add to or toggle a box select.
pub(super) fn may_start(on_knob: bool, mods: Mods) -> bool {
    !on_knob && !mods.shift && !mods.ctrl
}
