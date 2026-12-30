//! FundaCAD 1's selection box inside a sketch, sketchMode.ts boxDown and selectInBox: a drag from empty space with
//! Select armed boxes shapes, rightward a window taking those wholly inside, leftward a crossing taking those it
//! touches. Shift, Ctrl or Cmd adds to the selection held at the press. Only the screen geometry helpers of the model
//! box (area.rs) are shared, its picking stays off while a sketch is open.

use glam::Vec2;
use gpui::{point, px, quad, size, BorderStyle, Bounds, Context, Hsla, Modifiers, Pixels, Point, Window};

use super::area::{drag_box, polyline_in, Mode, Rect};
use super::Viewport;
use crate::sketch::Tool;

/// Just past the 3px click threshold, so a wobbling click never flashes a one pixel box.
const MIN_PX: f32 = 4.0;

#[derive(Clone, Debug, Default)]
pub(super) struct SketchBox {
    from: Vec2,
    to: Option<Vec2>,
    base: Vec<String>,
    additive: bool,
}

fn v(p: Point<Pixels>) -> Vec2 {
    Vec2::new(p.x.as_f32(), p.y.as_f32())
}

/// `base` and every shape whose screen polyline the box takes, each once, in `shapes` order after `base`.
pub fn boxed(shapes: &[(String, Vec<Vec2>)], r: &Rect, mode: Mode, base: &[String]) -> Vec<String> {
    let mut out = base.to_vec();
    for (id, pts) in shapes {
        if polyline_in(pts, r, mode) && !out.iter().any(|o| o.split('~').next() == Some(id.as_str())) {
            out.push(id.clone());
        }
    }
    out
}

impl Viewport {
    /// A Select press on empty space arms a box, read before the click settles the selection.
    pub(super) fn sketch_box_arm(&mut self, at: Point<Pixels>, p: glam::DVec2, mods: &Modifiers) {
        self.sketch_ui.boxing = None;
        let tol = crate::sketch::snap::PIXEL_TOL / self.px_per_mm();
        let Some(e) = self.sketch.as_ref() else { return };
        if e.tool != Tool::Select || e.pick_at(p, tol).is_some() {
            return;
        }
        let additive = mods.shift || mods.control || mods.platform;
        let base = if additive { e.selected.clone() } else { Vec::new() };
        self.sketch_ui.boxing = Some(SketchBox { from: v(at), to: None, base, additive });
    }

    /// The pointer moved with the button down, true while a box owns it.
    pub(super) fn sketch_box_to(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some(b) = self.sketch_ui.boxing.as_mut() else { return false };
        let to = v(at);
        if b.to.is_none() && to.distance(b.from) < MIN_PX {
            return true;
        }
        let (additive, begins) = (b.additive, b.to.is_none());
        b.to = Some(to);
        let (r, mode) = drag_box(b.from, to);
        let base = b.base.clone();
        let Some(e) = self.sketch.as_ref() else { return true };
        let plane = e.plane;
        let shapes: Vec<(String, Vec<Vec2>)> = e
            .outlines()
            .into_iter()
            .map(|(id, pts)| {
                let screen =
                    pts.iter().map(|q| self.to_screen(plane.to_3d(*q).as_vec3()).map_or(Vec2::NAN, v)).collect();
                (id, screen)
            })
            .collect();
        let next = boxed(&shapes, &r, mode, &base);
        if let Some(e) = self.sketch.as_mut() {
            if begins && !additive {
                e.sel_points.clear();
            }
            if e.selected != next {
                e.selected = next;
                cx.notify();
            }
        }
        true
    }

    /// A second finger took the drag over, so what it had boxed so far goes back.
    pub(super) fn sketch_box_drop(&mut self) {
        if let (Some(b), Some(e)) = (self.sketch_ui.boxing.take(), self.sketch.as_mut()) {
            e.selected = b.base;
        }
    }

    /// A finger's box waits for the word on whether it lifted or a second finger took over.
    pub(super) fn sketch_box_end(&mut self) {
        if self.touched.is_none() {
            self.sketch_ui.boxing = None;
        }
    }

    pub(super) fn paint_sketch_box(&self, color: Hsla, window: &mut Window) {
        let Some(SketchBox { from, to: Some(to), .. }) = &self.sketch_ui.boxing else { return };
        let (r, mode) = drag_box(*from, *to);
        let (fill, style) = match mode {
            Mode::Window => (0.1, BorderStyle::Solid),
            Mode::Crossing => (0.06, BorderStyle::Dashed),
        };
        let origin = point(px(r.min.x), px(r.min.y));
        let size = size(px(r.max.x - r.min.x), px(r.max.y - r.min.y));
        window.paint_quad(quad(Bounds { origin, size }, px(0.), color.opacity(fill), px(1.), color, style));
    }
}

#[cfg(test)]
#[path = "sketch_box_tests.rs"]
mod tests;
