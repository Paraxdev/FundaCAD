//! The right click on the canvas, FundaCAD 1's openCanvasMenu: a right press that never travelled is a click, and the
//! viewport tells the shell what is under it. A right drag stays an orbit or a pan.

#[cfg(test)]
#[path = "canvas_click_tests.rs"]
mod tests;

use gpui::*;

use super::inspecting::Card;
use super::Viewport;
use crate::selection::{self, Pick};
use crate::sketch::menu::Entry;
use crate::sketch::palette::Toggle;

/// What a right click landed on, in FundaCAD 1's order: a plane square over the model, then what a left click would
/// select there.
#[derive(Clone, Debug, PartialEq)]
pub enum CanvasTarget {
    /// A world plane (XY, XZ, YZ) or a datum plane's feature id.
    Plane(String),
    Body(String),
    Face(Pick),
    Edge(Pick),
    Empty,
}

#[derive(Clone, Debug)]
pub struct CanvasClick {
    pub at: Point<Pixels>,
    pub target: CanvasTarget,
}

impl EventEmitter<CanvasClick> for Viewport {}

/// A right click inside a sketch, the rows FundaCAD 1's sketch menus show there.
#[derive(Clone, Debug)]
pub struct SketchMenu {
    pub at: Point<Pixels>,
    pub rows: Vec<Entry>,
}

impl EventEmitter<SketchMenu> for Viewport {}

#[derive(Default)]
pub(super) struct RightPress {
    from: Option<Point<Pixels>>,
    moved: bool,
    barrel: bool,
    /// The radial menu's mouse trigger: travel opens the ring instead of orbiting, a click is still the menu.
    gesture: bool,
    /// Only this button's release ends the press, a second button's comes and goes.
    button: Option<MouseButton>,
}

impl RightPress {
    pub(super) fn down(&mut self, at: Point<Pixels>) {
        *self = Self { from: Some(at), moved: false, barrel: false, gesture: false, button: Some(MouseButton::Right) };
    }

    pub(super) fn barrel_down(&mut self, at: Point<Pixels>) {
        self.down(at);
        self.barrel = true;
    }

    pub(super) fn barrel_origin(&self) -> Option<Point<Pixels>> {
        self.from.filter(|_| self.barrel)
    }

    pub(super) fn down_gesture(&mut self, at: Point<Pixels>, button: MouseButton) {
        *self = Self { from: Some(at), moved: false, barrel: false, gesture: true, button: Some(button) };
    }

    pub(super) fn gesture_held(&self) -> bool {
        self.gesture && self.from.is_some()
    }

    /// The press point, once, when a gesture press first travels: the ring opens there.
    pub(super) fn gesture_start(&mut self, at: Point<Pixels>) -> Option<Point<Pixels>> {
        let from = self.from.filter(|_| self.gesture && !self.moved)?;
        self.moved = Viewport::dragged(from, at);
        self.moved.then_some(from)
    }

    /// Whether this release ends a gesture that opened the ring, which then picks.
    pub(super) fn gesture_up(&mut self, button: MouseButton) -> bool {
        let ended = self.button == Some(button) && self.gesture_held() && self.moved;
        if ended {
            self.from = None;
        }
        ended
    }

    /// Once it has travelled it is a drag for good, even when it comes back to where it started.
    pub(super) fn moved(&mut self, at: Point<Pixels>) {
        if self.from.is_some_and(|f| Viewport::dragged(f, at)) {
            self.moved = true;
        }
    }

    /// Where the click was, None when the press dragged or never started here.
    pub(super) fn up(&mut self, at: Point<Pixels>, button: MouseButton) -> Option<Point<Pixels>> {
        if self.button != Some(button) {
            return None;
        }
        let from = self.from.take()?;
        (!self.moved && !Viewport::dragged(from, at)).then_some(at)
    }
}

/// The target for what a left click would pick, `plane` the plane square in front of the model if any.
pub fn target_of(plane: Option<Pick>, picked: Option<Pick>) -> CanvasTarget {
    match plane.or(picked) {
        Some(Pick::Plane { id }) => CanvasTarget::Plane(id),
        Some(Pick::Body { body }) => CanvasTarget::Body(body),
        Some(p @ Pick::Face { .. }) => CanvasTarget::Face(p),
        Some(p @ Pick::Edge { .. }) => CanvasTarget::Edge(p),
        _ => CanvasTarget::Empty,
    }
}

impl Viewport {
    pub(super) fn right_up(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(at) = self.right.up(at, MouseButton::Right) else { return };
        if self.sketch.is_some() && !self.sketch_ui.picking {
            self.sketch_menu(at, cx);
            return;
        }
        // FundaCAD 1's toolOwnsScreen: a running tool, a sketch or a drag keeps the right click to itself.
        let busy = self.tool.is_some()
            || self.sketch.is_some()
            || self.freeform.is_some()
            || self.sketch_ui.picking
            || self.section_aiming()
            || self.cube_pick.is_some()
            || self.blend.is_some()
            || self.placing()
            || self.push.as_ref().is_some_and(|p| !p.released);
        if self.other_feeds_tool() {
            self.offer_found(at, cx);
            return;
        }
        if busy || self.session.is_none() {
            return;
        }
        let target = self.canvas_target(at);
        cx.emit(CanvasClick { at, target });
    }

    fn sketch_menu(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let p = self.sketch_point(at);
        let tol = crate::sketch::snap::PIXEL_TOL / self.px_per_mm();
        let Some(e) = self.sketch.as_mut() else { return };
        let rows = e.menu(p, tol);
        cx.notify();
        if !rows.is_empty() {
            cx.emit(SketchMenu { at, rows });
        }
    }

    /// Runs a sketch menu row, an edit as its own undo step.
    pub fn sketch_menu_run(&mut self, row: &Entry, cx: &mut Context<Self>) {
        match row {
            Entry::Exit => self.finish_sketch(cx),
            Entry::Driven(on) => self.set_sketch_toggle(Toggle::Reference, !on, cx),
            row => self.sketch_do(cx, |e| e.menu_run(row)),
        }
    }

    pub(super) fn canvas_target(&self, at: Point<Pixels>) -> CanvasTarget {
        let (origin, dir) = self.ray_at(at);
        if self.prop_on_ray(origin, dir).is_some() {
            return CanvasTarget::Empty;
        }
        let (face, edge) = self.picks_at(at, super::select::EdgeReach::View);
        let dwelt = self.dwelt_under(face.as_ref());
        let edge = edge.map(|(_, _, p)| p);
        let picked = selection::resolve(self.picking.filter, &self.picking.selection, face, edge, false, dwelt);
        target_of(self.plane_pick(at), picked)
    }

    /// Whether `pick` is a flat face, the kind a sketch or an offset plane sits on.
    pub fn flat_face(&self, pick: &Pick) -> bool {
        let Pick::Face { body, face, normal, .. } = pick else { return false };
        let Some(b) = self.scene.bodies.iter().find(|b| b.source.id == *body) else { return false };
        super::drag::flat(b, *face, glam::Vec3::from(*normal))
    }

    /// Opens Measure with the face or edge at `at` as its first pick, FundaCAD 1's measure.startWith.
    pub fn measure_from(&mut self, at: Point<Pixels>, edge: bool, cx: &mut Context<Self>) {
        self.open_card(Some(Card::Measure), cx);
        let (face, near) = self.picks_at(at, super::select::EdgeReach::Tool);
        match edge {
            true => self.inspect_click(None, near, cx),
            false => self.inspect_click(face, None, cx),
        }
    }
}

#[cfg(test)]
mod barrel_tests {
    use super::{MouseButton, RightPress};
    #[test]
    fn a_barrel_tap_opens_the_menu_but_a_drag_back_to_the_start_does_not() {
        let mut press = RightPress::default();
        let at = gpui::point(gpui::px(30.), gpui::px(40.));
        press.barrel_down(at);
        assert_eq!(press.up(at, MouseButton::Right), Some(at));
        assert_eq!(press.barrel_origin(), None);
        press.barrel_down(at);
        press.moved(gpui::point(gpui::px(80.), gpui::px(100.)));
        assert_eq!(press.barrel_origin(), Some(at));
        assert_eq!(press.up(at, MouseButton::Right), None);
    }
}
