//! FundaCAD 1's sectionTool: a click on a plane or a flat face arms the cut, an arrow on it drags it along its normal,
//! and Enter or Esc keeps the cut and hides the arrow. The cut is part of the view, so none of it is an undo step.

#[cfg(test)]
#[path = "section_tool_tests.rs"]
pub(crate) mod tests;

use glam::{Vec2, Vec3};
use gpui::{point, px, Context, CursorStyle, Hsla, MouseButton, MouseMoveEvent, Pixels, Point, Window};

use super::gizmo::{drag_handle, feel, parts, HandleKind};
use super::inspecting::Card;
use super::sketch_start::Target;
use super::{drag, Viewport};
use crate::i18n::{self, tr};
use crate::inspect::section::Section;
use crate::inspector::{parse_in, Kind};
use crate::prefs::units;
use crate::selection::Pick;
use crate::sketch::Plane;

#[derive(Default)]
pub struct Cutting {
    aim: bool,
    edit: Option<Edit>,
    /// The cut before, which the next one is drawn like.
    last: Option<Section>,
}

struct Edit {
    drag: Option<Drag>,
    hover: bool,
    /// What the offset box holds once typed into.
    typed: Option<String>,
    /// Nothing else has run since the edit began, so a tool running now has just started.
    saw_idle: bool,
    keys: bool,
}

struct Drag {
    press: Point<Pixels>,
    moved: bool,
    at: Vec3,
    slide: f64,
    travel: f32,
    before: Section,
}

/// The arrow on the cut: its root and tip on screen, and the point it stands on.
struct Handle {
    root: Vec2,
    tip: Vec2,
    at: Vec3,
    world_per_px: f32,
}

/// The offset box: its text, whether that is a value, and where it stands.
pub struct Readout {
    pub text: String,
    pub held: bool,
    pub at: Point<Pixels>,
    pub beside: (f32, f32, f32),
}

fn vec2(p: Point<Pixels>) -> Vec2 {
    Vec2::new(p.x.as_f32(), p.y.as_f32())
}

fn offset_of(typed: &str) -> Option<f64> {
    parse_in(Kind::Length, typed, units::current().to_mm(1.)).ok().filter(|v| v.is_finite())
}

/// Whether `c` goes into the offset box: what begins a number, then also units and arithmetic.
fn typable(c: char, begun: bool) -> bool {
    c.is_ascii_digit() || ".,-+(".contains(c) || (begun && (c.is_alphanumeric() || " */)'\"".contains(c)))
}

impl Viewport {
    pub fn section_aiming(&self) -> bool {
        self.inspect.cutting.aim
    }

    pub fn section_editing(&self) -> bool {
        self.inspect.cutting.edit.is_some()
    }

    /// Whether another tool owns the screen, FundaCAD 1's toolBusy.
    pub fn section_blocked(&self) -> bool {
        self.tool.as_ref().is_some_and(|t| !t.ambient)
            || self.sketching()
            || self.sketch_ui.picking
            || self.point_pick.is_some()
            || self.placing()
            || self.mechanism_picking()
            || self.freeform.is_some()
            || self.key_aim.is_some()
            || self.cube_pick.is_some()
            || self.blend.is_some()
            || self.push.as_ref().is_some_and(|p| !p.released)
            || self.inspect.card == Some(Card::Measure)
    }

    fn put_section(&mut self, section: Option<Section>, cx: &mut Context<Self>) {
        self.inspect.section = section;
        self.hover = None;
        cx.notify();
    }

    pub fn set_section(&mut self, section: Option<Section>, cx: &mut Context<Self>) {
        if self.inspect.section != section {
            // Saved with the document, so Files looks again at whether it differs from the file.
            self.win.changes += 1;
        }
        if section.is_some() {
            self.inspect.cutting.last = section;
        } else {
            self.inspect.cutting.edit = None;
        }
        self.put_section(section, cx);
    }

    /// The next click on a plane or a flat face arms the cut.
    pub fn aim_section(&mut self, cx: &mut Context<Self>) {
        self.end_plane_pick();
        self.end_pick_run();
        self.inspect.cutting.edit = None;
        self.inspect.draft_aim = false;
        self.inspect.cutting.aim = true;
        cx.notify();
    }

    pub(super) fn end_section_aim(&mut self) {
        if std::mem::take(&mut self.inspect.cutting.aim) && !self.sketch_ui.picking {
            self.end_plane_pick();
        }
    }

    /// Ends the tool and takes the cut away.
    pub fn stop_section(&mut self, cx: &mut Context<Self>) {
        self.end_section_aim();
        self.set_section(None, cx);
    }

    /// Cuts across `axis` (0 X, 1 Y, 2 Z) through the middle of the model.
    pub fn section_across(&mut self, axis: usize, cx: &mut Context<Self>) {
        self.arm_section(Section::along(axis, self.model_centre().0), cx);
    }

    fn section_on(&mut self, plane: &Plane, cx: &mut Context<Self>) {
        let centre = self.model_centre().0;
        if let Some(s) = Section::on_plane(plane.origin.as_vec3(), plane.n.as_vec3(), centre) {
            self.arm_section(s, cx);
        }
    }

    fn arm_section(&mut self, s: Section, cx: &mut Context<Self>) {
        self.end_section_aim();
        let s = self.inspect.cutting.last.map_or(s, |last| s.looking_like(&last));
        self.set_section(Some(s), cx);
        self.edit_section(cx);
    }

    /// Shows the arrow and the offset box of the cut.
    pub fn edit_section(&mut self, cx: &mut Context<Self>) {
        if self.inspect.section.is_none() {
            return;
        }
        let saw_idle = !self.section_busy();
        let keys = crate::commands::single_keys(cx);
        self.inspect.cutting.edit = Some(Edit { drag: None, hover: false, typed: None, saw_idle, keys });
        cx.notify();
    }

    /// Keeps the cut and hides its arrow.
    pub fn keep_section(&mut self, cx: &mut Context<Self>) {
        self.section_release(cx);
        self.inspect.cutting.edit = None;
        cx.notify();
    }

    pub fn flip_section(&mut self, cx: &mut Context<Self>) {
        self.set_section(self.inspect.section.map(Section::flipped), cx);
    }

    /// Hides all but the cut faces, or shows the rest again.
    pub fn toggle_caps_only(&mut self, cx: &mut Context<Self>) {
        self.set_section(self.inspect.section.map(|s| Section { caps_only: !s.caps_only, ..s }), cx);
    }

    pub fn toggle_cut_outlines(&mut self, cx: &mut Context<Self>) {
        self.set_section(self.inspect.section.map(|s| Section { outlines: !s.outlines, ..s }), cx);
    }

    /// Turns the view square onto the cut, seen from the side taken away.
    pub fn look_at_section(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.inspect.section else { return };
        let toward = -s.kept();
        if toward.z.abs() > 0.999 {
            let view = if toward.z > 0.0 { super::views::View::Top } else { super::views::View::Bottom };
            let (yaw, pitch) = view.angles();
            return self.turn_to(yaw, pitch, cx);
        }
        self.look_along(toward, cx);
    }

    fn section_busy(&self) -> bool {
        self.section_blocked() || self.tool.is_some()
    }

    /// Lets go of the aim or the arrow once something else took the screen, true when it did.
    pub(super) fn section_watch(&mut self) -> bool {
        let busy = self.section_busy();
        if self.inspect.cutting.aim && busy {
            self.end_section_aim();
            return true;
        }
        let Some(edit) = self.inspect.cutting.edit.as_mut() else { return false };
        if busy && edit.saw_idle {
            self.inspect.cutting.edit = None;
            return true;
        }
        edit.saw_idle |= !busy;
        false
    }

    /// A row of the items browser while the tool waits for a plane, true when it took the click.
    pub fn section_take_row(&mut self, pick: Option<&Pick>, cx: &mut Context<Self>) -> bool {
        if !self.section_aiming() {
            return false;
        }
        let plane = match pick {
            Some(Pick::Plane { id }) => self.plane_of(id),
            _ => None,
        };
        if let Some(plane) = plane {
            self.section_on(&plane, cx);
            return true;
        }
        self.refuse_row(pick, cx);
        true
    }

    /// Says what a clicked row is where a plane or a flat face is needed.
    pub(super) fn refuse_row(&mut self, pick: Option<&Pick>, cx: &mut Context<Self>) {
        let row = match pick {
            Some(Pick::Plane { .. }) => "datumPlane",
            Some(Pick::Body { .. }) => "body",
            Some(Pick::Sketch { .. }) => "sketch",
            Some(Pick::Face { .. }) => "face",
            Some(Pick::Edge { .. }) => "edge",
            _ => "other",
        };
        self.say(tr!("pick.refused", row = row, wanted = "planeOrFlatFace"), cx);
    }

    /// The plane a click at `position` cuts along, None on a curved face, which has only a tangent plane.
    fn section_target(&self, position: Point<Pixels>) -> Option<Result<Plane, ()>> {
        Some(match self.sketch_target(position)? {
            Target::Tile(p, _) | Target::Datum(_, p, _) => Ok(p),
            Target::Face(..) => self.face_plane_at(position).map(|(p, _)| p).ok_or(()),
            Target::Refused => Err(()),
        })
    }

    pub(super) fn section_aim_hover(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.pick_hover(position, cx);
        // Only the face is taken, so an edge lit before the aim goes out.
        (self.picking.hover_edge, self.picking.drag_edge) = (None, None);
        if matches!(self.section_target(position), Some(Err(()))) {
            self.hover = None;
        }
    }

    fn section_handle(&self) -> Option<Handle> {
        if !self.section_editing() {
            return None;
        }
        let s = self.inspect.section?;
        let mut at = s.centre();
        // A cut saved without its own point can stand far beside the model, where the arrow would be out of sight.
        let (centre, radius) = self.model_centre();
        let on_plane = centre - s.normal * ((centre - at).dot(s.normal));
        if on_plane.distance(at) > radius {
            at = on_plane;
        }
        let world_per_px = self.world_per_px(at)?;
        let root = vec2(self.to_screen(at)?);
        let tip = vec2(self.to_screen(at + s.kept() * feel::SHORT_ARROW * world_per_px)?);
        Some(Handle { root, tip, at, world_per_px })
    }

    pub(super) fn section_arrow(&self) -> Option<(Vec2, Vec2)> {
        self.section_handle().map(|h| (h.root, h.tip))
    }

    pub(super) fn section_held(&self) -> bool {
        self.inspect.cutting.edit.as_ref().is_some_and(|e| e.drag.is_some())
    }

    fn on_section_handle(&self, position: Point<Pixels>) -> bool {
        self.section_handle().is_some_and(|h| parts::push_reach(h.root, h.tip, vec2(position), 1.0) <= 0.0)
    }

    fn section_travel(&self, at: Vec3, position: Point<Pixels>) -> Option<f32> {
        let (o, d) = self.ray_at(position);
        drag::axis_travel(at, self.inspect.section?.normal, o, d)
    }

    /// True when the press armed the cut or took hold of its arrow.
    pub(super) fn section_press(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        if self.section_aiming() {
            match self.section_target(position) {
                Some(Ok(plane)) => self.section_on(&plane, cx),
                Some(Err(())) => self.say(i18n::t("tool.curvedFace"), cx),
                None => {}
            }
            return true;
        }
        if !self.on_section_handle(position) {
            return false;
        }
        let (Some(h), Some(before)) = (self.section_handle(), self.inspect.section) else { return false };
        // Square on to the plane the arrow is a dot no drag can follow, but the press is still its own.
        let travel = self.section_travel(h.at, position).unwrap_or(0.0);
        if let Some(edit) = self.inspect.cutting.edit.as_mut() {
            edit.hover = true;
            edit.drag = Some(Drag { press: position, moved: false, at: h.at, slide: before.slide, travel, before });
        }
        self.hover = None;
        cx.notify();
        true
    }

    /// False while the view is being turned or panned, so navigation keeps its own handling.
    pub(super) fn section_move(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        if self.nav.is_some() || e.pressed_button.is_some_and(|b| b != MouseButton::Left) {
            return false;
        }
        if self.section_aiming() {
            self.win.pointer = Some(e.position);
            self.section_aim_hover(e.position, cx);
            return true;
        }
        if self.inspect.cutting.edit.as_ref().is_some_and(|edit| edit.drag.is_some()) {
            self.section_drag(e.position, e.modifiers.shift, cx);
            return true;
        }
        // A drag that began elsewhere passes over the arrow.
        let over = e.pressed_button.is_none() && self.on_section_handle(e.position);
        let Some(edit) = self.inspect.cutting.edit.as_mut() else { return false };
        if edit.hover != over {
            edit.hover = over;
            self.hover = None;
            cx.notify();
        }
        over
    }

    fn section_drag(&mut self, position: Point<Pixels>, fine: bool, cx: &mut Context<Self>) {
        let step = self.section_handle().map(|h| feel::drag_step(h.world_per_px, fine));
        let Some(edit) = self.inspect.cutting.edit.as_mut() else { return };
        let Some(drag) = edit.drag.as_mut() else { return };
        drag.moved |= Self::dragged(drag.press, position);
        if !drag.moved {
            return;
        }
        let (at, slide, from) = (drag.at, drag.slide, drag.travel);
        edit.typed = None;
        let (Some(step), Some(travel)) = (step, self.section_travel(at, position)) else { return };
        let slide = super::gizmo::snap(slide + f64::from(travel - from), step);
        self.put_section(self.inspect.section.map(|s| Section { slide, ..s }), cx);
    }

    pub(super) fn section_release(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(drag) = self.inspect.cutting.edit.as_mut().and_then(|e| e.drag.take()) else { return false };
        if self.inspect.section != Some(drag.before) {
            self.win.changes += 1;
        }
        cx.notify();
        true
    }

    pub(super) fn section_left(&mut self, cx: &mut Context<Self>) {
        if self.section_aiming() {
            self.end_plane_pick();
            cx.notify();
        } else if let Some(edit) = self.inspect.cutting.edit.as_mut().filter(|e| e.hover && e.drag.is_none()) {
            edit.hover = false;
            cx.notify();
        }
    }

    pub(super) fn section_escape(&mut self, cx: &mut Context<Self>) -> bool {
        if self.section_aiming() {
            self.end_section_aim();
            cx.notify();
            return true;
        }
        let editing = self.section_editing();
        if editing {
            self.keep_section(cx);
        }
        editing
    }

    /// A key while the arrow shows, `text` what it types, true when it was used.
    pub fn section_key(&mut self, key: &str, text: Option<&str>, cx: &mut Context<Self>) -> bool {
        let single = crate::commands::single_keys(cx);
        let Some(edit) = self.inspect.cutting.edit.as_mut() else { return false };
        edit.keys = single;
        let begun = edit.typed.as_ref().is_some_and(|t| !t.is_empty());
        match key {
            "enter" => {
                self.keep_section(cx);
                return true;
            }
            "backspace" => {
                let mut left = edit.typed.take().unwrap_or_default();
                left.pop();
                edit.typed = Some(left);
            }
            "delete" if begun => edit.typed = Some(String::new()),
            "f" if single && !begun => {
                self.flip_section(cx);
                return true;
            }
            "g" if single && !begun => {
                self.set_section(self.inspect.section.map(Section::next_ghost), cx);
                return true;
            }
            "c" if single && !begun => {
                self.toggle_caps_only(cx);
                return true;
            }
            "o" if single && !begun => {
                self.toggle_cut_outlines(cx);
                return true;
            }
            "v" if single && !begun => {
                self.look_at_section(cx);
                return true;
            }
            _ => {
                let Some(c) = text.and_then(|t| t.chars().next()).filter(|c| typable(*c, begun)) else { return false };
                if crate::shell::numpad::replacing() {
                    edit.typed = None;
                }
                edit.typed.get_or_insert_default().push(c);
            }
        }
        let slide = edit.typed.as_deref().and_then(offset_of);
        if let Some(slide) = slide {
            self.set_section(self.inspect.section.map(|s| Section { slide, ..s }), cx);
        }
        cx.notify();
        true
    }

    pub(super) fn section_prompt(&self) -> Option<String> {
        if self.section_aiming() {
            return Some(i18n::t("tool.section.pick"));
        }
        let edit = self.inspect.cutting.edit.as_ref()?;
        let ghost = self.inspect.section?.ghost_label();
        Some(tr!(
            "tool.section.edit",
            keys = if edit.keys && !crate::ui::fingers() { "yes" } else { "other" },
            ghost = ghost
        ))
    }

    pub fn section_readout(&self) -> Option<Readout> {
        let edit = self.inspect.cutting.edit.as_ref()?;
        let h = self.section_handle()?;
        let slide = self.inspect.section?.slide;
        let (text, held) = match &edit.typed {
            Some(t) => (format!("{t}|"), offset_of(t).is_some()),
            None => {
                let shown = units::display_round(units::current().length(slide)) + 0.;
                (i18n::show_stored(&shown.to_string(), i18n::decimal_mark()), true)
            }
        };
        let gap = super::popup_spot::CURSOR;
        let x = h.root.x.max(h.tip.x);
        let at = point(px(x + gap), px(h.root.y + gap));
        Some(Readout { text, held, at, beside: (x, gap, self.win.bounds.origin.x.as_f32()) })
    }

    pub(super) fn section_cursor(&self) -> Option<CursorStyle> {
        let edit = self.inspect.cutting.edit.as_ref()?;
        match edit.drag {
            Some(_) => Some(CursorStyle::ClosedHand),
            None => edit.hover.then_some(CursorStyle::OpenHand),
        }
    }

    pub(super) fn paint_section(&self, [idle, hot, bg]: [Hsla; 3], window: &mut Window) {
        let (Some(h), Some(edit)) = (self.section_handle(), self.inspect.cutting.edit.as_ref()) else { return };
        let lit = edit.hover || edit.drag.is_some();
        drag_handle(window, HandleKind::Slide, [h.root, h.tip], 1.0, [if lit { hot } else { idle }, bg]);
    }
}
