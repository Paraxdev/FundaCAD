//! The handles a value box hangs by, for the shell to place the box beside them under a finger, and a press on the box
//! that was meant for one.

use glam::{Vec2, Vec3};
use gpui::{Context, Modifiers, MouseMoveEvent, Pixels, Point};

use super::Viewport;

/// What the running tool or edge drag is pulled by, each as a line in the window, an arrow from its root to its tip.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Handles {
    pub lines: Vec<Vec<Vec2>>,
    pub held: bool,
}

/// The point of `lines` nearest to `at`, and how far it is.
fn nearest(lines: &[Vec<Vec2>], at: Vec2) -> Option<(Vec2, f32)> {
    let on = |a: Vec2, b: Vec2| {
        let d = b - a;
        let t = if d == Vec2::ZERO { 0. } else { ((at - a).dot(d) / d.length_squared()).clamp(0., 1.) };
        a + d * t
    };
    let spots = lines.iter().flat_map(|l| l.windows(2)).map(|w| on(w[0], w[1]));
    spots.map(|p| (p, p.distance(at))).min_by(|a, b| a.1.total_cmp(&b.1))
}

impl Viewport {
    pub fn value_handles(&mut self) -> Option<Handles> {
        let mut lines = Vec::new();
        if self.tool.is_some() {
            let arrow = self.blend_handle_frame().map(|f| (f.anchor, f.axis));
            lines.extend(arrow.and_then(|(at, axis)| self.arrow_line(self.handle_px(at, axis))));
            if let Some(f) = self.revolve_frame() {
                lines.extend(self.arrow_line(self.handle_px(f.end.as_vec3(), f.arrow.as_vec3())));
                lines.extend(self.revolve_arc(&f));
            }
            if let Some((arrow, dial)) = self.joint_frame().map(|f| self.joint_shapes(&f)) {
                lines.extend(arrow.and_then(|(at, dir): (Vec3, Vec3)| self.arrow_line(self.handle_px(at, dir))));
                lines.extend(dial);
            }
            if let Some(f) = self.radial_frame() {
                lines.extend(self.arrow_line(self.face_handle_px(f.anchor.as_vec3(), f.out.as_vec3())));
            }
            let shapes = self.gizmo_target().and_then(|(kind, f, at)| self.gizmo_shapes(kind, &f, at));
            lines.extend(shapes.into_iter().flatten().map(|(_, line)| line));
        } else if let Some((at, axis)) = self.blend_arrow() {
            lines.extend(self.arrow_line(self.handle_px(at, axis)));
        } else {
            lines.extend(self.section_arrow().map(|(root, tip)| vec![root, tip]));
            lines.extend(self.len_arrows().into_iter().map(|(root, tip)| vec![root, tip]));
        }
        lines.retain(|l| l.len() > 1);
        (!lines.is_empty()).then(|| Handles { lines, held: self.value_handle_held() })
    }

    fn arrow_line(&self, arrow: Option<(Vec2, Vec2)>) -> Option<Vec<Vec2>> {
        let o = self.win.bounds.origin;
        let o = Vec2::new(o.x.as_f32(), o.y.as_f32());
        arrow.map(|(root, tip)| vec![root + o, tip + o])
    }

    fn value_handle_held(&self) -> bool {
        self.gizmo_dragging()
            || self.revolve_held()
            || self.joint_held()
            || self.radial_held()
            || self.blend_held()
            || self.section_held()
    }

    pub fn handle_at(&mut self, from: Point<Pixels>) -> Option<Point<Pixels>> {
        let h = self.value_handles()?;
        let (on, away) = nearest(&h.lines, Vec2::new(from.x.as_f32(), from.y.as_f32()))?;
        (away <= crate::ui::compact::TARGET).then(|| gpui::point(gpui::px(on.x), gpui::px(on.y)))
    }

    /// Return the offset so the first move measures only the drag, even when the press just missed the arrow.
    pub fn take_handle(&mut self, from: Point<Pixels>, cx: &mut Context<Self>) -> Option<Point<Pixels>> {
        let at = self.handle_at(from)?;
        let took = self.section_press(at, cx)
            || self.revolve_press(at, cx)
            || self.joint_press(at, cx)
            || self.radial_press(at, cx)
            || self.blend_grab_edit(at, cx)
            || self.gizmo_press(at, &Modifiers::none(), cx);
        took.then_some(at - from)
    }

    /// The next move of a finger that took a handle through the value box, which hides the view from it.
    pub fn pull_handle(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) {
        if self.blend_held() {
            self.blend_to(e.position, e.modifiers.shift, cx);
        } else if !(self.section_move(e, cx)
            || self.revolve_move(e.position, e.modifiers.shift, cx)
            || self.joint_move(e.position, e.modifiers.shift, cx)
            || self.radial_move(e.position, e.modifiers.shift, cx))
        {
            self.gizmo_move(e, cx);
        }
    }
}
