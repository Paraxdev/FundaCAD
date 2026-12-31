//! FundaCAD 1's raised body gizmo (toolBusy.ts raiseBodyGizmo): the Move handles on a selection of whole bodies while
//! nothing runs. It is a picture of the selection, no tool and no feature, so dropping the selection drops it.

use std::collections::HashSet;
use std::sync::Arc;

use glam::Vec3;
use gpui::{Context, EventEmitter, Modifiers, Pixels, Point};
use serde_json::{json, Value};

use super::display::OverlayKind;
use super::gizmo::Kind;
use super::scene::Body;
use super::Viewport;
use crate::selection::Pick;
use crate::tools;

#[cfg(test)]
#[path = "ambient_tests.rs"]
mod tests;

/// A press on a handle of the gizmo on the selection, for the shell to start Move and press again on its run.
pub struct GizmoGrab {
    pub at: Point<Pixels>,
    pub mods: Modifiers,
}

impl EventEmitter<GizmoGrab> for Viewport {}

/// The pivot of the last selection and scene it was taken for, so a paint over 1000 bodies only compares two counters.
#[derive(Default)]
pub struct Ambient {
    key: Option<(u64, u64)>,
    pivot: Option<Vec3>,
    pub computed: u64,
}

/// The selected body ids in pick order, None unless every pick is a whole body.
pub fn all_bodies(picks: &[Pick]) -> Option<Vec<String>> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for p in picks {
        let Pick::Body { body } = p else { return None };
        if seen.insert(body.as_str()) {
            out.push(body.clone());
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Where Move puts its pivot on `ids` (gizmo_target), so a press that starts it does not jump. None when none is shown.
pub fn centre_of(ids: &[String], shown: &[Arc<Body>]) -> Option<Vec3> {
    let (lo, hi) = tools::sources_extent(&json!({ "bodies": ids }), shown)?;
    Some((Vec3::from(lo) + Vec3::from(hi)) * 0.5)
}

impl Viewport {
    /// FundaCAD 1 hid the raised gizmo with the handles overlay (moveTool.ts syncHidden) and under any other mode.
    pub(super) fn ambient_allowed(&self) -> bool {
        self.tool.is_none()
            && !self.sketching()
            && !self.point_picking()
            && !self.placing()
            && !self.mechanism_picking()
            && self.freeform.is_none()
            && self.push.is_none()
            && self.inspect.card.is_none()
            && !self.section_aiming()
            && self.stress_body().is_none()
            && self.exploded().is_none()
            && self.win.display.shows(OverlayKind::Handles)
    }

    pub(super) fn ambient_target(&mut self) -> Option<(Kind, Value, Vec3)> {
        if !self.ambient_allowed() {
            return None;
        }
        let key = (self.picking.revision, self.win.scene_revision);
        if self.ambient.key != Some(key) {
            self.ambient.key = Some(key);
            self.ambient.computed += 1;
            self.ambient.pivot =
                all_bodies(&self.picking.selection.picks).and_then(|ids| centre_of(&ids, &self.shown_bodies()));
        }
        Some((Kind::Move, json!({"type": "move"}), self.ambient.pivot?))
    }

    /// The handles on screen: the running tool's, else the ones on the selection.
    pub(super) fn shown_gizmo(&mut self) -> Option<(Kind, Value, Vec3)> {
        match self.tool {
            Some(_) => self.gizmo_target(),
            None => self.ambient_target(),
        }
    }

    pub fn ambient_shown(&mut self) -> bool {
        self.ambient_target().is_some()
    }

    /// A press on a handle consumes the click so the selection stays; anything else falls through to picking.
    pub(super) fn ambient_press(&mut self, position: Point<Pixels>, mods: &Modifiers, cx: &mut Context<Self>) -> bool {
        let Some((kind, f, at)) = self.ambient_target() else { return false };
        let Some(shapes) = self.gizmo_shapes(kind, &f, at) else { return false };
        if self.gizmo_hit(kind, &shapes, at, position).is_none() {
            return false;
        }
        cx.emit(GizmoGrab { at: position, mods: *mods });
        true
    }

    /// The press of a `GizmoGrab` again, once the shell started Move on it, so the drag begins on the same handle.
    pub fn grab_gizmo(&mut self, grab: &GizmoGrab, cx: &mut Context<Self>) -> bool {
        self.tool.is_some() && self.gizmo_press(grab.at, &grab.mods, cx)
    }
}
