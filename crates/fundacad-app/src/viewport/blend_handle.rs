//! The Fillet / Chamfer tool's size handle, edgeFeatureTool.ts's gizmo: the edge drag's arrow on the middle of the
//! edge picked last, across it. Dragging it sizes the run's blend with the edge drag's swipe, snap and limit, back
//! through the origin turns a fillet into a chamfer and the other way, and on the origin the model shows no blend.

#[cfg(test)]
#[path = "blend_handle_tests.rs"]
mod tests;

use glam::{Vec2, Vec3};
use gpui::{Bounds, Context, CursorStyle, Hsla, Pixels, Point, Window};
use serde_json::{json, Value};

use super::blend::{mid_and_tangent, point_of};
use super::blend_tool::flip_run;
use super::Viewport;
use crate::edgedrag::{self as ed, Treatment};
use crate::tools::{self, run::Run, Doc};

/// edgeFeatureTool.ts onUp: a press that travels less than this is a click.
const CLICK_PX: f32 = 3.0;

#[derive(Default)]
pub(super) struct Handle {
    /// The run the state below belongs to.
    feature: String,
    /// What the arrow's own way means, the treatment the run opened on, flipped by Tab.
    positive: Option<Treatment>,
    grab: Option<Grab>,
    hot: bool,
}

struct Grab {
    signed: f64,
    proj: f64,
    /// The frame the swipe is measured in, held still while the handle is held.
    anchor: Vec3,
    tangent: Option<Vec3>,
    axis: Vec3,
    rates: [f64; 2],
    down: Vec2,
    moved: bool,
    last: f64,
}

pub(super) struct Frame {
    kind: Treatment,
    value: f64,
    pub anchor: Vec3,
    tangent: Option<Vec3>,
    pub axis: Vec3,
    rates: [f64; 2],
}

/// The run's blend sized to `signed`, `positive` the treatment the arrow's own way means. Across the origin the
/// treatment flips as Tab flips it, on it the size is 0 and the build stops just before the blend until the drag
/// leaves it, see `Run::enter_origin`.
pub(super) fn drag_to(r: &mut Run, d: &mut Doc, positive: Treatment, signed: f64) -> Result<(), String> {
    let f = tools::feature(d, &r.feature).ok_or("the tool's feature is gone")?;
    let kind = f.get("type").and_then(Value::as_str).and_then(Treatment::of).ok_or("the tool runs no blend")?;
    let (to, value) = ed::treatment_at(positive, signed);
    let value = (value * 1000.0).round() / 1000.0;
    if value < ed::MIN_EDGE_VALUE {
        set_size(r, d, kind, 0.0)?;
        r.enter_origin(d);
        return Ok(());
    }
    if to != kind {
        flip_run(r, d)?;
    }
    set_size(r, d, to, value)?;
    r.leave_origin(d);
    Ok(())
}

fn set_size(r: &Run, d: &mut Doc, kind: Treatment, value: f64) -> Result<(), String> {
    let at = tools::index_of(d, &r.feature).ok_or("the tool's feature is gone")?;
    let list = d.get_mut("features").and_then(Value::as_array_mut).ok_or("the document has no features")?;
    list[at][kind.field()] = json!(value);
    Ok(())
}

#[cfg(test)]
impl Frame {
    pub fn axis(&self) -> Vec3 {
        self.axis
    }
}

impl Viewport {
    /// The handle's state for the running tool, started afresh for a new run.
    fn own_handle(&mut self, kind: Treatment) -> &mut Handle {
        let id = self.tool.as_ref().map(|t| t.feature.clone()).unwrap_or_default();
        if self.blend_handle.feature != id {
            self.blend_handle = Handle { feature: id, positive: Some(kind), ..Default::default() };
        }
        &mut self.blend_handle
    }

    fn ours(&self) -> bool {
        self.tool.as_ref().is_some_and(|t| t.feature == self.blend_handle.feature)
    }

    fn handle_positive(&self, kind: Treatment) -> Treatment {
        self.blend_handle.positive.filter(|_| self.ours()).unwrap_or(kind)
    }

    /// The running blend's handle: its treatment and size, and where it stands. None while a pick is armed, with no
    /// edges, or with a size that is an expression.
    pub(super) fn blend_handle_frame(&self) -> Option<Frame> {
        let tool = self.tool.as_ref().filter(|t| t.arm.is_none())?;
        if self.sketch.is_some() {
            return None;
        }
        let doc = self.doc()?;
        let f = tools::feature(doc, &tool.feature)?;
        let kind = f.get("type").and_then(Value::as_str).and_then(Treatment::of)?;
        let value = f.get(kind.field())?.as_f64()?;
        if let Some(g) = self.blend_handle.grab.as_ref().filter(|_| self.ours()) {
            return Some(Frame { kind, value, anchor: g.anchor, tangent: g.tangent, axis: g.axis, rates: g.rates });
        }
        // edgeFeatureTool.ts placeOnLastPick: an average of several edges would land in mid air.
        let last = tools::entries(doc, &tool.feature, "edges").pop()?;
        let (anchor, tangent) = match self.picking.ghosts.line(&last).and_then(mid_and_tangent) {
            Some(at) => at,
            None => (point_of(&last)?, None),
        };
        let (way, positive) = (self.handle_way(anchor, tangent), self.handle_positive(kind));
        Some(Frame { kind, value, anchor, tangent, axis: way.axis(positive), rates: way.rates(positive) })
    }

    fn on_blend_handle(&self, f: &Frame, position: Point<Pixels>) -> bool {
        self.handle_reach(f.anchor, f.axis, self.local(position)).is_some_and(|r| r <= 0.0)
    }

    pub(super) fn blend_handle_press(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some(f) = self.blend_handle_frame().filter(|f| self.on_blend_handle(f, position)) else { return false };
        let side = if self.handle_positive(f.kind) == f.kind { 1.0 } else { -1.0 };
        let signed = if self.blend_handle_at_origin() { 0.0 } else { side * f.value };
        let proj = self.swipe_at(f.anchor, f.tangent, f.axis, position);
        let down = self.local(position);
        let h = self.own_handle(f.kind);
        h.grab = Some(Grab {
            signed,
            proj,
            anchor: f.anchor,
            tangent: f.tangent,
            axis: f.axis,
            rates: f.rates,
            down,
            moved: false,
            last: signed,
        });
        h.hot = true;
        self.hover = None;
        // Here the document still has the size that is on screen.
        self.round_sync();
        cx.notify();
        true
    }

    /// The pointer over the view: drags a held handle, else lights it under the cursor. True when it took the move.
    pub(super) fn blend_handle_move(&mut self, position: Point<Pixels>, fine: bool, cx: &mut Context<Self>) -> bool {
        let Some(g) = self.blend_handle.grab.as_ref().filter(|_| self.ours()) else {
            let hot = self.blend_handle_frame().is_some_and(|f| self.on_blend_handle(&f, position));
            if hot != self.blend_handle.hot {
                self.blend_handle.hot = hot;
                cx.notify();
            }
            return false;
        };
        let signed = ed::scrub_signed(&ed::Scrub {
            grab_signed: g.signed,
            grab_proj: g.proj,
            proj: self.swipe_at(g.anchor, g.tangent, g.axis, position),
            per_px: self.mm_per_px(g.anchor),
            fine,
            rates: g.rates,
            limit: ed::drag_limit(Some(self.radius as f64 * 2.0)),
        });
        let moved = self.local(position).distance(g.down) > CLICK_PX;
        let last = g.last;
        let g = self.blend_handle.grab.as_mut().expect("checked above");
        g.moved |= moved;
        if signed == last {
            return true;
        }
        g.last = signed;
        self.blend_handle_size(signed, cx);
        true
    }

    fn blend_handle_size(&mut self, signed: f64, cx: &mut Context<Self>) {
        let Some(kind) = self.blend_handle_frame().map(|f| f.kind) else { return };
        let positive = self.handle_positive(kind);
        let done = self.run_edit(|r, d| drag_to(r, d, positive, signed), cx);
        self.round_sync();
        if let Some(Err(why)) = done {
            self.say(why, cx);
        }
    }

    /// Letting go ends the drag, the popup and OK are still to come. A press that never travelled from the origin
    /// puts the usual size up, as edgeFeatureTool.ts onUp.
    pub(super) fn blend_handle_release(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(g) = self.blend_handle.grab.take() else { return false };
        if !g.moved && self.blend_handle_at_origin() {
            if let Some(f) = self.blend_handle_frame() {
                let seed = ed::seed_value(f.kind, ed::value_bounds(Some(self.radius as f64 * 2.0)));
                let side = if self.handle_positive(f.kind) == f.kind { 1.0 } else { -1.0 };
                self.blend_handle_size(side * seed, cx);
            }
        }
        cx.notify();
        true
    }

    pub(super) fn blend_handle_held(&self) -> bool {
        self.blend_handle.grab.is_some() && self.ours()
    }

    pub(super) fn blend_handle_cursor(&self) -> Option<CursorStyle> {
        match (self.blend_handle_held(), self.blend_handle.hot && self.blend_handle_frame().is_some()) {
            (true, _) => Some(CursorStyle::ClosedHand),
            (false, true) => Some(CursorStyle::OpenHand),
            _ => None,
        }
    }

    /// The run's blend stands on the origin, where OK makes nothing, as edgeFeatureTool.ts commit cancels.
    pub(super) fn blend_handle_at_origin(&self) -> bool {
        self.tool.as_ref().is_some_and(|t| t.at_origin())
    }

    /// Tab flipped the run's treatment in place, so the arrow's way now means the other one.
    pub(super) fn blend_handle_flipped(&mut self) {
        if self.ours() {
            self.blend_handle.positive = self.blend_handle.positive.map(Treatment::other);
            if let Some(g) = self.blend_handle.grab.as_mut() {
                g.rates.reverse();
            }
        }
    }

    pub(super) fn blend_handle_reset(&mut self) {
        self.blend_handle = Handle::default();
    }

    /// A size typed in the popup while on the origin brings the blend back into the build.
    pub(super) fn blend_handle_settle(&mut self, cx: &mut Context<Self>) {
        if !self.blend_handle_at_origin() || self.blend_handle_held() {
            return;
        }
        let Some(f) = self.blend_handle_frame() else { return };
        if f.value < ed::MIN_EDGE_VALUE {
            return;
        }
        self.run_edit(|r, d| r.leave_origin(d), cx);
    }

    /// The tool's arrow over the model, lit while hovered or held and in `cut` while the build refuses the blend.
    pub(super) fn paint_blend_handle(
        &self,
        bounds: Bounds<Pixels>,
        [idle, hot, cut, bg]: [Hsla; 4],
        window: &mut Window,
    ) {
        let Some(f) = self.blend_handle_frame() else { return };
        let Some((a, k)) = self.handle_px(f.anchor, f.axis) else { return };
        let id = &self.blend_handle.feature;
        let refused = self.ours() && self.issues.iter().any(|i| &i.feature_id == id && !i.warning);
        let color = match (refused, self.blend_handle_held() || self.blend_handle.hot) {
            (true, _) => cut,
            (false, true) => hot,
            (false, false) => idle,
        };
        let band = super::edge_band::band_colour(refused || self.round_drawn(), self.engine_behind(), hot);
        if let Some(band) = band.filter(|_| self.blend_handle_held() && f.value > 0.0) {
            let entries = self.doc().map(|d| tools::entries(d, id, "edges")).unwrap_or_default();
            let lines: Vec<&Vec<Vec3>> = entries.iter().filter_map(|e| self.picking.ghosts.line_vec(e)).collect();
            self.paint_band(lines, f.value, bounds, band, window);
        }
        let o = Vec2::new(bounds.origin.x.as_f32(), bounds.origin.y.as_f32());
        let grip = super::gizmo::HandleKind::Blend((!self.blend_handle_at_origin()).then_some(f.kind));
        super::gizmo::drag_handle(window, grip, [a + o, k + o], self.handle_scale(f.anchor), [color, bg]);
    }
}
