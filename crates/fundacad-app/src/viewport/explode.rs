//! The parts shown apart, a state of this view alone: the model, its export and the saved file never see it.

use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::Arc;

use glam::Vec3;
use gpui::Context;

use super::inspecting::{same_view, Card};
use super::{clip, Camera, Viewport};
use crate::inspect::explode::{offsets, Way};
use crate::inspect::isolate;
use crate::selection::Pick;

#[cfg(test)]
#[path = "explode_tests.rs"]
pub(crate) mod tests;

#[derive(Clone, Debug, PartialEq)]
pub struct Explode {
    /// The bodies spread apart, None for all of them.
    pub parts: Option<Vec<String>>,
    pub way: Way,
    /// How far the outermost parts move, in mm.
    pub distance: f32,
}

#[derive(Default)]
pub(super) struct Exploding {
    on: Option<Explode>,
    /// The view before the parts were framed, and the view that framed them.
    view: Option<(Camera, Camera)>,
    memo: RefCell<Option<Placed>>,
}

/// The offsets worked out last, with the scene they belong to.
type Placed = (u64, Arc<Vec<Vec3>>);

impl Viewport {
    pub fn exploded(&self) -> Option<&Explode> {
        self.inspect.exploding.on.as_ref()
    }

    /// Whether there are two bodies in view to spread.
    pub fn explodable(&self) -> bool {
        self.scene.bodies.len() > 1
    }

    /// The most the distance goes up to, twice the size of the model.
    pub fn explode_room(&self) -> f32 {
        self.model_centre().1 * 4.0
    }

    /// The selected bodies, None while there are fewer than two to spread.
    pub fn explode_picked(&self) -> Option<Vec<String>> {
        let picked = isolate::unique(self.selection().picks.iter().filter_map(|p| p.body().map(str::to_string)));
        Some(picked).filter(|p| p.len() > 1)
    }

    /// Spreads the selected bodies, or all of them when fewer than two are selected.
    pub fn explode(&mut self, cx: &mut Context<Self>) {
        let parts = self.explode_picked();
        let distance = self.model_centre().1;
        self.set_explode(Some(Explode { parts, way: Way::Center, distance }), cx);
    }

    pub fn set_explode(&mut self, to: Option<Explode>, cx: &mut Context<Self>) {
        if self.exploded() == to.as_ref() {
            return;
        }
        if to.is_some() && self.section_blocked() {
            return self.say(crate::i18n::t("shell.section.blockedTip"), cx);
        }
        let (starts, ends) = (self.exploded().is_none(), to.is_none());
        self.inspect.exploding.on = to;
        self.parts_moved();
        if starts {
            let bodies = isolate::unique(self.selection().picks.iter().filter_map(|p| p.body().map(str::to_string)));
            self.set_selection(bodies.into_iter().map(|body| Pick::Body { body }).collect(), cx);
            let from = self.heading_camera();
            let framed = self.framed(from.clone());
            self.inspect.exploding.view = Some((from, framed.clone()));
            self.fly_to(framed, cx);
        }
        if ends {
            self.explode_ended(super::power::snap(cx));
        }
        cx.notify();
    }

    fn parts_moved(&mut self) {
        self.inspect.exploding.memo.take();
        self.picking.last_ray.set(None);
        self.picking.hover_edge = None;
        self.hover = None;
        self.fit_planes();
    }

    /// Closes the card and puts the view back, unless it was moved since the parts were framed.
    fn explode_ended(&mut self, reduce: bool) {
        self.inspect.card.take_if(|c| *c == Card::Explode);
        let Some((before, framed)) = self.inspect.exploding.view.take() else { return };
        if same_view(&self.heading_camera(), &framed) {
            self.win.motion.fly(&mut self.win.camera, before, reduce);
        }
    }

    /// What reads or edits true positions puts the parts back, this frame notices.
    pub(super) fn explode_watch(&mut self, reduce: bool) {
        let exact =
            matches!(self.inspect.card, Some(Card::Measure | Card::Interference | Card::Printability | Card::BedFit));
        let busy = self.tool.is_some() || self.section_blocked() || self.section_aiming();
        if self.exploded().is_some() && (exact || busy || self.stress_body().is_some()) {
            self.inspect.exploding.on = None;
            self.parts_moved();
            self.explode_ended(reduce);
        }
    }

    /// How far each body of the scene is drawn from its place, empty while the parts are together.
    pub(super) fn apart(&self) -> Arc<Vec<Vec3>> {
        let Some(e) = self.exploded() else { return Arc::default() };
        let mut memo = self.inspect.exploding.memo.borrow_mut();
        if let Some((_, at)) = memo.as_ref().filter(|(r, _)| *r == self.scene.revision) {
            return at.clone();
        }
        let parts: Option<HashSet<&String>> = e.parts.as_ref().map(|p| p.iter().collect());
        let spread = |id: &String| parts.as_ref().is_none_or(|p| p.contains(id));
        let boxes: Vec<_> = self.scene.bodies.iter().map(|b| b.extent().filter(|_| spread(&b.source.id))).collect();
        let at = Arc::new(offsets(&boxes, e.way, e.distance));
        *memo = Some((self.scene.revision, at.clone()));
        at
    }

    pub(super) fn apart_of(&self, body: usize) -> Vec3 {
        self.apart().get(body).copied().unwrap_or_default()
    }

    /// The box around every body where it is drawn.
    pub(super) fn shown_box(&self) -> Option<(Vec3, Vec3)> {
        self.shown_boxes().into_iter().reduce(|(lo, hi), (l, h)| (lo.min(l), hi.max(h)))
    }

    /// Centre and radius of a sphere around [`Self::shown_box`].
    pub(super) fn shown_ball(&self) -> Option<(Vec3, f32)> {
        self.shown_box().map(|(lo, hi)| ((lo + hi) * 0.5, (hi - lo).length() * 0.5))
    }

    fn shown_boxes(&self) -> Vec<(Vec3, Vec3)> {
        let apart = self.apart();
        let at = |i: usize| apart.get(i).copied().unwrap_or_default();
        let bodies = self.scene.bodies.iter().enumerate();
        bodies.filter_map(|(i, b)| b.extent().map(|(lo, hi)| (lo + at(i), hi + at(i)))).collect()
    }

    /// Fits the near and far planes to what is drawn.
    pub(super) fn fit_planes(&self) {
        match self.exploded() {
            None => clip::set_content(&self.scene, self.stress_aabb()),
            Some(_) => clip::set_boxes(self.shown_boxes()),
        }
    }
}
