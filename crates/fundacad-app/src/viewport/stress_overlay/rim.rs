//! A spot's rim handle, from FundaCAD 1's stressGlyphs.ts: a ball on the rim of each placed spot, to the camera's
//! right of its centre, that a drag resizes the spot by. The radius is the distance from the centre in the plane
//! through it facing the camera, to two significant figures. The panel takes the drag as events, Esc puts it back.

use glam::{Vec2, Vec3};
use gpui::*;

use super::probe::{pill, Mode, Spot};
use super::round_sig;
use crate::i18n::tr;
use crate::theme::Theme;
use crate::viewport::{OverlayKind, Viewport};

/// The ball drawn on the rim, px.
pub const RIM_R: f32 = 5.;
/// How near the rim's ball a press must land, px, FundaCAD 1's grab ball.
pub const GRAB_R: f32 = 11.;
/// The smallest radius a drag sets, mm.
pub const SPOT_MIN: f64 = 0.1;
/// So a click or a tremble on the rim leaves the spot as it is.
const DRAG_SLOP_PX: f32 = 3.;

#[derive(Clone, Debug, PartialEq)]
pub enum RimEvent {
    /// Spot `spot`, by its place in the spots the view was handed, dragged to `radius` mm.
    Radius { spot: usize, radius: f64 },
    /// The drag ended, `cancelled` by Esc when the radius should go back.
    End { spot: usize, cancelled: bool },
}

struct Drag {
    spot: usize,
    at: Vec3,
    from: Vec2,
    moved: bool,
    /// The readout beside the cursor, and where the cursor is in view pixels.
    label: Option<(Vec2, String)>,
}

#[derive(Default)]
pub struct Rims {
    hover: Option<usize>,
    drag: Option<Drag>,
    events: Vec<RimEvent>,
}

/// Where a spot's rim handle stands: to the camera's `right` of its centre by its radius.
pub fn rim_point(spot: &Spot, right: Vec3) -> Vec3 {
    let at = Vec3::new(spot.at[0] as f32, spot.at[1] as f32, spot.at[2] as f32);
    at + right.normalize_or_zero() * spot.radius as f32
}

/// The handle nearest `cursor` within the grab radius, of handles at these view pixels.
pub fn rim_at(handles: &[Option<Vec2>], cursor: Vec2) -> Option<usize> {
    handles
        .iter()
        .enumerate()
        .filter_map(|(i, h)| Some((i, h.as_ref()?.distance(cursor))))
        .filter(|&(_, d)| d <= GRAB_R)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// The radius a ray sets for a spot centred at `at`: the distance from it where the ray crosses the plane through
/// it facing along `view`, never under SPOT_MIN. None when the ray runs along the plane.
pub fn radius_at(at: Vec3, view: Vec3, origin: Vec3, dir: Vec3) -> Option<f64> {
    let denom = dir.dot(view);
    if denom.abs() < 1e-9 {
        return None;
    }
    let p = origin + dir * ((at - origin).dot(view) / denom);
    let d = f64::from(p.distance(at));
    d.is_finite().then(|| round_sig(d, 2).max(SPOT_MIN))
}

/// Whether spot `spot` of `spots` is still the one a drag began on at `at`, which a reread study or a removed spot can
/// take away or put another in the place of.
pub fn still_held(spots: &[Spot], spot: usize, at: Vec3) -> bool {
    spots.get(spot).is_some_and(|s| Vec3::new(s.at[0] as f32, s.at[1] as f32, s.at[2] as f32) == at)
}

pub fn radius_label(radius: f64) -> String {
    tr!("stress.drag.radius", radius = radius.to_string())
}

impl Viewport {
    fn rim_handles(&self) -> Vec<Option<Vec2>> {
        let right = self.win.camera.view().row(0).truncate();
        let project = self.screen();
        self.stress.probe.spots().iter().map(|s| project(rim_point(s, right))).collect()
    }

    fn rim_under(&self, position: Point<Pixels>) -> Option<usize> {
        if !self.win.display.shows(OverlayKind::Stress) {
            return None;
        }
        rim_at(&self.rim_handles(), self.local(position))
    }

    /// A press on a rim's ball starts its drag. True when it took the press.
    pub(in crate::viewport) fn rim_press(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some(spot) = self.rim_under(position) else { return false };
        let Some(s) = self.stress.probe.spots().get(spot) else { return false };
        let at = Vec3::new(s.at[0] as f32, s.at[1] as f32, s.at[2] as f32);
        self.stress.rims.drag = Some(Drag { spot, at, from: self.local(position), moved: false, label: None });
        self.hover = None;
        cx.notify();
        true
    }

    /// Moves a drag, or marks the rim under the cursor. True when the move was the rim's, so nothing under it hovers.
    pub(in crate::viewport) fn rim_move(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        if self.stress.rims.drag.is_some() {
            self.rim_drag_to(e, true, cx);
            return true;
        }
        if e.pressed_button.is_some() || self.nav.is_some() {
            return false;
        }
        let placing = matches!(self.stress.probe.mode(), Mode::Placing { .. });
        let hover = if placing { None } else { self.rim_under(e.position) };
        if hover != self.stress.rims.hover {
            self.stress.rims.hover = hover;
            cx.notify();
        }
        if hover.is_some() {
            self.hover = None;
        }
        hover.is_some()
    }

    /// The drag follows the pointer, with its readout only while the pointer is `inside` the view.
    pub(in crate::viewport) fn rim_drag_to(&mut self, e: &MouseMoveEvent, inside: bool, cx: &mut Context<Self>) {
        if e.pressed_button != Some(MouseButton::Left) {
            self.rim_release(cx);
            return;
        }
        let cursor = self.local(e.position);
        let (origin, dir) = self.ray_at(e.position);
        let view = (self.win.camera.target - self.win.camera.eye()).normalize_or_zero();
        let Some(d) = self.stress.rims.drag.as_mut() else { return };
        if !d.moved && cursor.distance(d.from) <= DRAG_SLOP_PX {
            return;
        }
        d.moved = true;
        if let Some(radius) = radius_at(d.at, view, origin, dir) {
            d.label = inside.then(|| (cursor, radius_label(radius)));
            self.stress.rims.events.push(RimEvent::Radius { spot: d.spot, radius });
            cx.notify();
        }
    }

    /// Ends a drag where it is. True when there was one.
    pub(in crate::viewport) fn rim_release(&mut self, cx: &mut Context<Self>) -> bool {
        self.rim_end(false, cx)
    }

    fn rim_end(&mut self, cancelled: bool, cx: &mut Context<Self>) -> bool {
        let Some(d) = self.stress.rims.drag.take() else { return false };
        self.stress.rims.events.push(RimEvent::End { spot: d.spot, cancelled });
        cx.notify();
        true
    }

    /// The spots were handed again: as FundaCAD 1's rebuild, a drag whose spot is gone ends there, so its radius goes
    /// to no other spot, and a hover past the last spot goes.
    pub(in crate::viewport) fn rims_follow_spots(&mut self) {
        let spots = self.stress.probe.spots();
        let rims = &mut self.stress.rims;
        if rims.hover.is_some_and(|h| h >= spots.len()) {
            rims.hover = None;
        }
        if let Some(d) = rims.drag.take_if(|d| !still_held(spots, d.spot, d.at)) {
            rims.events.push(RimEvent::End { spot: d.spot, cancelled: false });
        }
    }

    pub fn stress_rim_dragging(&self) -> bool {
        self.stress.rims.drag.is_some()
    }

    /// Esc in a drag: the spot goes back to the radius it had.
    pub fn stress_rim_cancel(&mut self, cx: &mut Context<Self>) {
        self.rim_end(true, cx);
    }

    /// The drags made for the panel since it last asked.
    pub fn take_stress_rim_events(&mut self) -> Vec<RimEvent> {
        std::mem::take(&mut self.stress.rims.events)
    }

    /// The pointer left the view: the readouts beside it go, a drag holds until the button comes up.
    pub(in crate::viewport) fn stress_left(&mut self, cx: &mut Context<Self>) {
        let rims = &mut self.stress.rims;
        let had = rims.hover.take().is_some() | rims.drag.as_mut().is_some_and(|d| d.label.take().is_some());
        let had = self.arrow_left() | had;
        if self.stress_readout_off() || had {
            cx.notify();
        }
    }

    /// FundaCAD 1's ew-resize over a rim and through its drag.
    pub(in crate::viewport) fn stress_rim_cursor(&self) -> bool {
        self.stress.rims.hover.is_some() || self.stress.rims.drag.is_some()
    }

    pub(in crate::viewport) fn paint_stress_rims(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        let spots = self.stress.probe.spots();
        for (s, h) in spots.iter().zip(self.rim_handles()) {
            let Some(c) = h else { continue };
            let mut path = PathBuilder::fill();
            for k in 0..16 {
                let a = k as f32 / 16. * std::f32::consts::TAU;
                let q = point(bounds.origin.x + px(c.x + RIM_R * a.cos()), bounds.origin.y + px(c.y + RIM_R * a.sin()));
                if k == 0 {
                    path.move_to(q);
                } else {
                    path.line_to(q);
                }
            }
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, Hsla::from(rgb(s.color)));
            }
        }
    }

    /// The radius beside the cursor through a drag.
    pub(in crate::viewport) fn stress_rim_layer(&self, t: &Theme) -> Option<AnyElement> {
        let (c, text) = self.stress.rims.drag.as_ref()?.label.as_ref()?;
        let label = pill(t, text.clone()).left(px(c.x + 14.)).top(px(c.y + 14.));
        Some(div().absolute().top_0().left_0().size_full().child(label).into_any_element())
    }
}

#[cfg(test)]
#[path = "rim_tests.rs"]
mod tests;
