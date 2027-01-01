//! What the bracket keys and the Geometry commands ask of the view: a list row as a pick, a pick for the tool that
//! waits, and what Describe says of the view.

use glam::Vec3;
use gpui::{Context, FocusHandle};

use super::views::View;
use super::{popup_spot, PopupCommit, Viewport};
use crate::i18n::t;
use crate::items::geometry::{vertices, GeomKind, GeomRow};
use crate::overlay::{self, Toast};
use crate::selection::{Mods, Pick, PickKind};
use crate::tools::{edge_at, Spot, Target};

/// Within about 2.5 degrees, as FundaCAD 1's standardViewOf.
const STANDARD_COS: f32 = 0.999;

/// The standard view `eye` looks from, a direction from the target.
pub fn standard_view(eye: Vec3) -> Option<&'static str> {
    let eye = eye.try_normalize()?;
    let views = [View::Front, View::Back, View::Left, View::Right, View::Top, View::Bottom, View::Iso];
    views.into_iter().find_map(|v| {
        let (yaw, pitch) = v.angles();
        let at = Vec3::new(pitch.cos() * yaw.cos(), pitch.cos() * yaw.sin(), pitch.sin());
        (at.dot(eye) > STANDARD_COS).then(|| v.side().unwrap_or("iso"))
    })
}

impl Viewport {
    /// The handle a press on the model gives the keyboard to.
    pub fn canvas_focus(&mut self, cx: &mut Context<Self>) -> FocusHandle {
        self.sketch_focus(cx)
    }

    /// Why the rows cannot be picked now, a catalog key.
    pub fn picks_blocked(&self) -> Option<&'static str> {
        if self.sketching() {
            Some("geometry.browser.finishSketch")
        } else if self.running().is_some() && self.arm().is_none() {
            Some("geometry.browser.finishTool")
        } else {
            None
        }
    }

    /// Whether a running tool or the sketch command waits for a pick.
    pub fn waits_for_pick(&self) -> bool {
        self.arm().is_some() || self.picking_plane()
    }

    /// The number of the running tool among all started. Note: a step's id does not tell two runs apart, one canceled
    /// leaves its id to the next.
    pub fn tool_run(&self) -> Option<u64> {
        (self.running().is_some() || self.point_picking()).then_some(self.win.runs)
    }

    /// Whether a click still gives the running tool picks, or takes them back, with no pick armed.
    pub fn takes_more(&self) -> bool {
        self.running().is_some_and(|r| r.arm.is_none()) && (self.blend_entries().is_some() || self.takes_faces())
    }

    /// Says that the running tool takes no picks. False when it does, or when a sketch is open.
    pub fn refuse_step(&mut self, cx: &mut Context<Self>) -> bool {
        let refused = !self.sketching() && !self.takes_more();
        let Some(why) = self.picks_blocked().filter(|_| refused) else { return false };
        self.say(t(why), cx);
        true
    }

    /// `row` of `body` as the pick a click on it makes. None once the view no longer draws it.
    pub fn row_pick(&self, body: Option<&str>, row: &GeomRow) -> Option<Pick> {
        match row.kind {
            GeomKind::Faces => {
                let b = &self.scene.bodies[self.scene.body_index(body?)?];
                let (point, normal) = popup_spot::face_centre(b, row.index as u32)?;
                Some(Pick::Face {
                    body: b.source.id.clone(),
                    face: row.index as u32,
                    point: point.to_array(),
                    normal: normal.to_array(),
                })
            }
            GeomKind::Edges => self.edge_pick(self.scene.body_index(body?)?, row.index),
            GeomKind::Planes => {
                let id = row.key.strip_prefix("p:o:").or_else(|| row.key.strip_prefix("p:"))?;
                Some(Pick::Plane { id: id.to_string() })
            }
            GeomKind::Vertices => None,
        }
    }

    /// The vertex `row` of `body` as a pick of points takes it. None for every other row.
    pub fn row_spot(&self, body: Option<&str>, row: &GeomRow) -> Option<Spot> {
        if row.kind != GeomKind::Vertices {
            return None;
        }
        let bi = self.scene.body_index(body?)?;
        let v = vertices(self.picking.lines().get(bi)?).get(row.index).copied()?;
        let edge = self.edge_pick(bi, v.edge)?.selector()?;
        let by = edge_at(edge, if v.last { "end" } else { "start" }, v.at.to_array());
        Some(Spot { at: v.at, by: Some(by) })
    }

    /// `pick` as the armed field takes it.
    pub(super) fn arm_takes(&self, arm: Target, pick: Pick) -> Option<Pick> {
        let kind = pick.kind();
        let takes = match arm.kind {
            PickKind::Edge => kind == PickKind::Edge || kind == PickKind::Face && arm.field == "axisRef",
            PickKind::Face => kind == PickKind::Face || kind == PickKind::Plane && self.arm_takes_plane(),
            PickKind::Plane => matches!(kind, PickKind::Face | PickKind::Plane),
            PickKind::Point => kind == PickKind::Face,
            PickKind::Body if kind == PickKind::Plane => self.arm_takes_plane(),
            PickKind::Body => return pick.body().map(|b| Pick::Body { body: b.to_string() }),
            PickKind::Area | PickKind::Sketch => false,
        };
        takes.then_some(pick)
    }

    /// Enter on a lit row, `add` for Space: what waits for a pick gets it, a plane starts a sketch, the rest is
    /// selected.
    pub fn take_step(&mut self, pick: Pick, add: bool, cx: &mut Context<Self>) {
        if let Some(arm) = self.arm() {
            let Some(pick) = self.arm_takes(arm, pick) else {
                let words = self.prompt().unwrap_or_else(|| t("geometry.commands.pickWaiting"));
                return overlay::toast(cx, Toast::info(words));
            };
            let path = !add && self.picks_path();
            self.pick_target(pick, true, cx);
            if path && self.holds_targets() {
                self.set_arm(None, cx);
            }
            if arm == crate::tools::build::UP_TO && self.arm().is_none() {
                cx.emit(PopupCommit);
            }
            return;
        }
        if self.takes_more() {
            if self.blend_entries().is_some() {
                return self.blend_take(&pick, cx);
            }
            if !matches!(pick, Pick::Face { .. }) {
                let words = self.prompt().unwrap_or_else(|| t("geometry.commands.pickWaiting"));
                return overlay::toast(cx, Toast::info(words));
            }
            self.ctrl_push_face(Some(&pick), cx);
            return;
        }
        if self.picking_plane() {
            self.sketch_take_row(Some(&pick), cx);
            return;
        }
        let plane = matches!(pick, Pick::Plane { .. }) && !add;
        if let Some(spec) = plane.then(|| self.pick_spec(&pick)).flatten() {
            self.clear_selection(cx);
            return self.new_sketch(spec, cx);
        }
        let mut next = self.selection().clone();
        next.click(Some(pick), Mods { ctrl: add, ..Mods::default() });
        self.set_selection(next.picks, cx);
    }

    pub fn standard_view(&self) -> Option<&'static str> {
        let cam = self.camera();
        let (sin, cos) = cam.pitch.sin_cos();
        standard_view(Vec3::new(cos * cam.yaw.cos(), cos * cam.yaw.sin(), sin))
    }

    pub fn orthographic(&self) -> bool {
        self.display().projection.ortho_for(self.camera())
    }

    pub fn section_shown(&self) -> bool {
        self.inspect.section.is_some()
    }

    #[cfg(test)]
    pub fn step_said(&self) -> Option<String> {
        self.said.clone()
    }

    /// The sketch command waiting for a plane, whichever way the view looks.
    #[cfg(test)]
    pub fn wait_for_plane(&mut self, cx: &mut Context<Self>) {
        self.sketch_ui.picking = true;
        cx.notify();
    }

    /// Puts `bodies` in the place of what the engine built.
    #[cfg(test)]
    pub fn put_bodies(&mut self, bodies: Vec<std::sync::Arc<fundacad_client::Body>>, cx: &mut Context<Self>) {
        self.ignore_builds();
        self.built = bodies;
        self.show_built();
        cx.notify();
    }
}

#[cfg(test)]
#[path = "steps_tests.rs"]
mod tests;
