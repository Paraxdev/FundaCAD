//! moveTool.ts refreshPreview: a body move's drag carries the shown meshes by a matrix, the document is written once
//! on release, and the matrix holds until the mesh of that write is on screen.

#[cfg(test)]
#[path = "move_preview_tests.rs"]
mod tests;

use glam::{DMat4, DQuat, DVec3, EulerRot, Mat4};
use serde_json::Value;

use crate::tools::sketch_move::carries;

fn num(f: &Value, k: &str) -> f64 {
    f.get(k).and_then(Value::as_f64).unwrap_or(0.0)
}

/// The engine's placement, transform.rs placed: turned about the world origin (Rx Ry Rz), then translated.
pub fn placement(f: &Value) -> DMat4 {
    let r = |k| num(f, k).to_radians();
    let rot = DQuat::from_euler(EulerRot::XYZ, r("rx"), r("ry"), r("rz"));
    DMat4::from_rotation_translation(rot, DVec3::new(num(f, "dx"), num(f, "dy"), num(f, "dz")))
}

/// What carries a mesh built with the move at `built` to where the move at `now` puts it.
pub fn carry(built: &Value, now: &Value) -> Mat4 {
    (placement(now) * placement(built).inverse()).as_mat4()
}

/// Only a plain move with listed bodies previews: a copy leaves its originals where they are and needs a second
/// draw, a move of the active body names no body to carry, and a moved sketch rebuilds what stands on it.
pub fn previews(f: &Value) -> bool {
    f.get("type").and_then(Value::as_str) == Some("move") && !bodies(f).is_empty() && !carries(f)
}

pub fn bodies(f: &Value) -> Vec<String> {
    let list = f.get("bodies").and_then(Value::as_array);
    list.map(|a| a.iter().filter_map(|b| b.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

#[derive(Clone, Debug, PartialEq)]
pub struct MovePreview {
    pub feature: String,
    pub bodies: Vec<String>,
    /// The move the meshes on screen were built with.
    pub built: Value,
    /// The move to show.
    pub now: Value,
    /// Each value written on a release, with the revision it made.
    pub sent: Vec<(u64, Value)>,
    pub dragging: bool,
    /// Bumped on every drag step, so a card can follow a drag that leaves the document as it was.
    pub ticks: u64,
}

impl MovePreview {
    /// A drag step to `next`. A preview still waiting on an earlier release keeps the move its meshes show.
    pub fn step(held: Option<Self>, start: &Value, next: &Value) -> Self {
        let id = next.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
        let mut p = held.filter(|p| p.feature == id).unwrap_or_else(|| MovePreview {
            feature: id,
            bodies: bodies(start),
            built: start.clone(),
            now: start.clone(),
            sent: Vec::new(),
            dragging: true,
            ticks: 0,
        });
        p.bodies = bodies(next);
        p.now = next.clone();
        p.dragging = true;
        p.ticks += 1;
        p
    }

    /// The drag let go and wrote `now` as `revision`, None when nothing was written.
    pub fn released(mut self, revision: Option<u64>) -> Option<Self> {
        self.dragging = false;
        if let Some(r) = revision {
            self.sent.push((r, self.now.clone()));
        }
        self.waiting().then_some(self)
    }

    /// The mesh of `revision` is on screen. None once it shows everything sent and no drag holds the preview.
    pub fn shown(mut self, revision: u64) -> Option<Self> {
        let landed = self.sent.iter().take_while(|(r, _)| *r <= revision).count();
        if let Some((_, v)) = self.sent.drain(..landed).last() {
            self.built = v;
        }
        self.waiting().then_some(self)
    }

    /// The build of `revision` failed. Its writes never reach the screen, so the meshes keep what they were built with.
    pub fn failed(mut self, revision: u64) -> Option<Self> {
        self.sent.retain(|(r, _)| *r > revision);
        self.waiting().then_some(self)
    }

    fn waiting(&self) -> bool {
        self.dragging || !self.sent.is_empty()
    }

    pub fn matrix(&self) -> Mat4 {
        carry(&self.built, &self.now)
    }
}

impl super::Viewport {
    /// The running tool's feature as the drag shows it, else as the document holds it.
    pub(super) fn live_feature(&self, id: &str) -> Option<Value> {
        let p = self.move_preview.as_ref().filter(|p| p.dragging && p.feature == id);
        p.map(|p| p.now.clone()).or_else(|| crate::tools::feature(self.doc()?, id).cloned())
    }

    pub(super) fn moved_bodies(&self) -> Option<(Vec<bool>, Mat4)> {
        let p = self.move_preview.as_ref()?;
        let mut moved = vec![false; self.scene.bodies.len()];
        for i in p.bodies.iter().filter_map(|id| self.scene.body_index(id)) {
            moved[i] = true;
        }
        Some((moved, p.matrix()))
    }

    /// Bumped on every previewed drag step.
    pub fn move_ticks(&self) -> u64 {
        self.move_preview.as_ref().map_or(0, |p| p.ticks)
    }

    /// The drag's step: a previewed move only carries the meshes, anything else is written at once.
    pub(super) fn gizmo_step(&mut self, start: &Value, next: &Value, cx: &mut gpui::Context<Self>) -> Option<u64> {
        if !previews(start) {
            return self.gizmo_apply(next, cx);
        }
        let held = self.move_preview.take();
        self.move_preview = Some(MovePreview::step(held, start, next));
        cx.notify();
        None
    }

    /// Writes the drag's preview once, the release moveTool.ts commits on. `write` false drops it unwritten.
    pub(super) fn move_preview_release(&mut self, write: bool, cx: &mut gpui::Context<Self>) {
        let Some(p) = self.move_preview.take() else { return };
        if !p.dragging {
            self.move_preview = Some(p);
            return;
        }
        let revision = if write { self.gizmo_apply(&p.now.clone(), cx) } else { None };
        self.move_preview = p.released(revision);
    }
}
