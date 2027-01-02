//! Placing a joint, FundaCAD 1's jointTool.ts: an arrow along the mate's axis that slides the moving body and a dial
//! about it that turns it. The run is ambient, so starting another tool or clicking away keeps what was placed.

#[cfg(test)]
#[path = "gizmo_joint_tests.rs"]
mod tests;

use fundacad_client::Mesh;
use glam::{DVec3, Vec2};
use gpui::{Bounds, Context, CursorStyle, Hsla, Pixels, Point, Window};

use super::axis_handles::{self as ax, Held, Ink, Part, ANGLE_STEP};
use super::Viewport;
use crate::edgedrag as ed;
use crate::i18n::{self, tr};
use crate::tools::{self, joint};

#[derive(Default)]
pub(super) struct Handles {
    /// The run the state below belongs to.
    feature: String,
    grab: Option<Grab>,
    hot: Option<Part>,
    pub(super) stops: super::contact_stop::Stops,
    pub(super) play: super::drive_play::Play,
}

struct Grab {
    /// The value at the press, offset or angle, and the one last written.
    from: f64,
    last: f64,
    held: Held,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Frame {
    pub at: DVec3,
    pub dir: DVec3,
    /// Square to `dir`, where the dial reads 0.
    pub zero: DVec3,
    pub offset: f64,
    pub angle: f64,
    /// The one handle a mechanism's drive has.
    pub only: Option<Part>,
}

pub(super) fn frame_of((origin, dir): (DVec3, DVec3), [offset, angle]: [f64; 2]) -> Frame {
    let up = if dir.z.abs() < 0.9 { DVec3::Z } else { DVec3::X };
    Frame { at: origin + dir * offset, dir, zero: up.cross(dir).normalize(), offset, angle, only: None }
}

fn field_of(part: Part) -> &'static str {
    joint::VALUES[usize::from(part == Part::Arc)]
}

fn dragged(part: Part, from: f64, delta: f64, per_px: f64, fine: bool) -> f64 {
    match part {
        Part::Arrow => ax::rounded(ed::follow::follow(from + delta, from, per_px, fine)),
        Part::Arc if fine => ax::rounded(from + delta),
        Part::Arc => ed::snap(from + delta, ANGLE_STEP),
    }
}

impl Viewport {
    fn ours_joint(&self) -> bool {
        self.tool.as_ref().is_some_and(|t| t.feature == self.joint.feature)
    }

    pub(super) fn joint_axis(&self, id: &str) -> Option<(DVec3, DVec3)> {
        joint::axis(&self.datums.mesh.as_ref()?.result, id)
    }

    /// Whether the arrow or the dial is up, for a joint or a mechanism's drive.
    pub(super) fn axis_placing(&self) -> bool {
        self.joint_placing().is_some() || self.drive_frame().is_some()
    }

    /// The step a joint run places, None while it still picks its faces.
    pub(super) fn joint_placing(&self) -> Option<&str> {
        let tool = self.tool.as_ref().filter(|t| t.arm.is_none() && self.sketch.is_none())?;
        let doc = self.doc()?;
        tools::feature(doc, &tool.feature).filter(|f| joint::is(f) && tool.missing(doc).is_none())?;
        Some(&tool.feature)
    }

    pub(super) fn joint_frame(&self) -> Option<Frame> {
        if let Some(f) = self.drive_frame() {
            return Some(f);
        }
        let id = self.joint_placing()?;
        Some(frame_of(self.joint_axis(id)?, joint::values(self.doc()?, id)?))
    }

    fn joint_place(&mut self, id: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let name = self.doc().map(|d| crate::timeline::labels::name_of(d, id)).unwrap_or_default();
        let label = tr!("step.label.editStep", step = name);
        self.begin_tool(i18n::t("tool.joint"), label, id.to_string(), Vec::new(), |_| Ok(()), cx)?;
        self.mark_ambient(true);
        self.joint = Handles::default();
        self.stops_look(cx);
        Ok(())
    }

    /// The second face makes the step, and placing it starts as a step of its own.
    pub(super) fn joint_picked(&mut self, cx: &mut Context<Self>) {
        if self.tool.as_ref().is_none_or(|t| t.need != [joint::MATE, joint::TO]) {
            return;
        }
        let Some(id) = self.joint_placing().map(str::to_owned) else { return };
        self.finish(true, cx);
        if self.tool.is_some() {
            return;
        }
        if let Err(why) = self.joint_place(&id, cx) {
            self.say(why, cx);
        }
    }

    /// The handles of the joint `id`. False, saying so, where only its value rows can change it: a bound offset or
    /// angle, or a build without its axis.
    pub fn open_joint_step(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let Some(doc) = self.doc().filter(|d| tools::feature(d, id).is_some_and(joint::is)) else { return false };
        if joint::values(doc, id).is_none() || self.joint_axis(id).is_none() {
            self.say(i18n::t("edit.valuesInHistory"), cx);
            return false;
        }
        match self.joint_place(id, cx) {
            Ok(()) => true,
            Err(why) => {
                self.say(why, cx);
                false
            }
        }
    }

    /// Once the newest build shows no axis for the joint being placed, there is nothing to drag.
    pub(super) fn joint_built(&mut self, mesh: &Mesh, cx: &mut Context<Self>) {
        let newest = self.session.as_ref().is_some_and(|s| mesh.revision >= s.sent);
        let Some(id) = self.joint_placing().filter(|_| newest && !mesh.result.contains_key("draft")) else { return };
        if joint::axis(&mesh.result, id).is_some() {
            return;
        }
        self.finish(true, cx);
        self.say(i18n::t("edit.valuesInHistory"), cx);
    }

    fn joint_dial(&self, f: &Frame) -> Option<Vec<Vec2>> {
        let at = f.at.as_vec3();
        let arc =
            super::gizmo::taper_arc(at, f.zero.as_vec3(), f.dir.cross(f.zero).as_vec3(), self.mm_per_px(at) as f32);
        self.axis_screen(arc)
    }

    pub(super) fn joint_shapes(&self, f: &Frame) -> (Option<ax::Arrow>, Option<Vec<Vec2>>) {
        let has = |part| f.only.is_none_or(|p| p == part);
        let arrow = has(Part::Arrow).then(|| (f.at.as_vec3(), f.dir.as_vec3()));
        (arrow, has(Part::Arc).then(|| self.joint_dial(f)).flatten())
    }

    fn joint_part(&self, f: &Frame, position: Point<Pixels>) -> Option<Part> {
        let (arrow, dial) = self.joint_shapes(f);
        self.axis_part(arrow, dial.as_deref(), position)
    }

    pub(super) fn joint_press(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some(f) = self.joint_frame() else { return false };
        let Some(part) = self.joint_part(&f, position) else { return false };
        let (held, from) = match part {
            Part::Arrow => (self.arrow_grab(f.at.as_vec3(), f.dir.as_vec3(), position), f.offset),
            Part::Arc => (self.arc_grab(f.at, f.dir, f.zero, position), f.angle),
        };
        let (Some(held), Some(tool)) = (held, self.tool.as_ref()) else { return false };
        let grab = Some(Grab { from, last: from, held });
        self.joint.feature = tool.feature.clone();
        (self.joint.grab, self.joint.hot) = (grab, Some(part));
        self.joint.stops.ok = false;
        self.hover = None;
        self.stops_look(cx);
        cx.notify();
        true
    }

    /// Drags a held handle, else lights the one under the cursor. True when it took the move.
    pub(super) fn joint_move(&mut self, position: Point<Pixels>, fine: bool, cx: &mut Context<Self>) -> bool {
        let Some(g) = self.joint.grab.as_ref().filter(|_| self.ours_joint()) else {
            let hot = self.joint_frame().and_then(|f| self.joint_part(&f, position));
            if hot != self.joint.hot {
                self.joint.hot = hot;
                cx.notify();
            }
            return false;
        };
        let (from, held) = (g.from, g.held);
        let Some((delta, now)) = self.axis_delta(held, position) else { return true };
        let per_px = match held {
            Held::Arrow { root, .. } => self.mm_per_px(root),
            Held::Arc { .. } => 0.0,
        };
        let field = field_of(held.part());
        let value = self.stopped(field, dragged(held.part(), from, delta, per_px, fine), cx);
        let Some(g) = self.joint.grab.as_mut() else { return true };
        g.held = now;
        if g.last != value {
            self.joint_write(field, value, cx);
        }
        true
    }

    pub(super) fn joint_write(&mut self, field: &'static str, value: f64, cx: &mut Context<Self>) {
        if let Some(g) = self.joint.grab.as_mut() {
            g.last = value;
        }
        let written = match self.drive_frame() {
            Some(_) => self.drive_write(value, cx),
            None => self.run_edit(|r, d| ax::write(d, &r.feature, |f| ax::with_value(f, field, value)), cx),
        };
        if let Some(Err(why)) = written {
            self.say(why, cx);
        }
    }

    pub(super) fn joint_release(&mut self, cx: &mut Context<Self>) -> bool {
        if self.joint.grab.take().is_none() {
            return false;
        }
        self.stops_look(cx);
        cx.notify();
        true
    }

    pub(super) fn joint_held(&self) -> bool {
        self.joint.grab.is_some() && self.ours_joint()
    }

    pub(super) fn joint_held_field(&self) -> Option<&'static str> {
        self.joint.grab.as_ref().filter(|_| self.ours_joint()).map(|g| field_of(g.held.part()))
    }

    pub(super) fn joint_cursor(&self) -> Option<CursorStyle> {
        ax::cursor(self.joint_held(), self.joint.hot.is_some() && self.joint_frame().is_some())
    }

    pub(super) fn paint_joint(&self, bounds: Bounds<Pixels>, [idle, hot, cut, bg]: [Hsla; 4], window: &mut Window) {
        let Some(f) = self.joint_frame() else { return };
        let ink = Ink { idle, hot, cut, bg, lit: self.joint.hot, refused: self.tool_refused() };
        let (arrow, dial) = self.joint_shapes(&f);
        self.paint_axis_handles(bounds, arrow, dial.as_deref(), ink, window);
    }
}
