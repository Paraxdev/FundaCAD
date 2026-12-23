//! The extrude tool's depth drag stretches the far cap on the GPU, as a face push does, so the model follows the
//! hand every frame while the engine builds each depth.

#[cfg(test)]
#[path = "reach_tests.rs"]
mod tests;

use glam::Vec3;
use serde_json::Value;

use super::drag;
use super::scene::SceneBody;

pub struct Reach {
    pub feature: String,
    pivot: Vec3,
    normal: Vec3,
    symmetric: bool,
    /// The depth the mesh on screen was built with, and the one the handle reads.
    built: f64,
    now: f64,
    /// Each depth written, with the revision it made.
    sent: Vec<(u64, f64)>,
    pub mask: Vec<f32>,
    pub body: usize,
    mesh_plane: f32,
    pub lost: bool,
}

/// An extrude's far cap and a Press/Pull's face move along the arrow by the distance, their walls stretch with them.
pub fn stretches(f: &Value) -> bool {
    matches!(f.get("type").and_then(Value::as_str), Some("extrude" | "press-pull"))
}

fn depth(f: &Value) -> f64 {
    f.get("distance").and_then(Value::as_f64).unwrap_or(0.0)
}

impl Reach {
    pub fn new(start: &Value, pivot: Vec3, normal: Vec3) -> Self {
        Reach {
            feature: start.get("id").and_then(Value::as_str).unwrap_or_default().to_string(),
            pivot,
            normal,
            symmetric: start.get("symmetric").and_then(Value::as_bool) == Some(true),
            built: depth(start),
            now: depth(start),
            sent: Vec::new(),
            mask: Vec::new(),
            body: 0,
            mesh_plane: 0.0,
            lost: true,
        }
    }

    /// A drag step to `next`, written as `revision` when the document changed.
    /// A step the document refused writes nothing, and the cap stays at the last depth it took.
    pub fn step(&mut self, next: &Value, revision: Option<u64>) {
        if let Some(r) = revision {
            self.now = depth(next);
            self.sent.push((r, self.now));
        }
    }

    /// Whether a write is still on its way to the screen.
    pub fn waiting(&self) -> bool {
        !self.sent.is_empty()
    }

    /// The mesh of `revision` is on screen. False once it shows everything sent.
    pub fn shown(&mut self, revision: u64) -> bool {
        let landed = self.sent.iter().take_while(|(r, _)| *r <= revision).count();
        if let Some((_, v)) = self.sent.drain(..landed).last() {
            self.built = v;
        }
        self.waiting()
    }

    /// The build of `revision` failed. False when the preview should go and leave the last good mesh as it is.
    pub fn failed(&mut self, revision: u64) -> bool {
        let last = self.sent.last().is_some_and(|(r, _)| *r == revision);
        !last && self.stopped(revision)
    }

    /// The build of `revision` stopped with no mesh. False when nothing newer is on its way.
    pub fn stopped(&mut self, revision: u64) -> bool {
        self.sent.retain(|(r, _)| *r > revision);
        self.waiting()
    }

    /// Finds the far cap in `bodies` as the mesh on screen builds it and masks what rides with it.
    pub fn retarget(&mut self, bodies: &[SceneBody], tolerance: f32) {
        let found = bodies.iter().enumerate().find_map(|(i, b)| Some((i, self.cap(b, tolerance)?)));
        self.lost = found.is_none();
        if let Some((i, (plane, mask))) = found {
            self.body = i;
            self.mesh_plane = plane;
            self.mask = mask;
        }
    }

    fn cap(&self, body: &SceneBody, tolerance: f32) -> Option<(f32, Vec<f32>)> {
        if !body.source.face_owners.iter().any(|o| o.as_deref() == Some(self.feature.as_str())) {
            return None;
        }
        let far = self.pivot + self.normal * self.built as f32;
        let mirror = self.symmetric.then_some(self.pivot);
        // A join's cap faces out along the depth, a cut's floor faces back up the hole.
        [self.normal, -self.normal].into_iter().find_map(|axis| {
            let (plane, mask) = drag::cap(body, &self.feature, axis, far.dot(axis), mirror, tolerance)?;
            Some((plane * axis.dot(self.normal), mask))
        })
    }

    /// The offset the masked vertices ride by, None while nothing is to be stretched.
    pub fn stretch(&self) -> Option<(usize, Vec3)> {
        if self.lost {
            return None;
        }
        // Past the base plane the walls would turn inside out, the cap waits there for the flipped build.
        let now = if self.now * self.built < 0.0 { 0.0 } else { self.now };
        let target = (self.pivot + self.normal * now as f32).dot(self.normal);
        Some((self.body, self.normal * (target - self.mesh_plane)))
    }
}

impl super::Viewport {
    pub(super) fn reach_stopped(&mut self, revision: u64) {
        self.reach = self.reach.take().and_then(|mut r| r.stopped(revision).then_some(r));
    }

    pub(super) fn reach_shown(&mut self, revision: u64) {
        let Some(r) = &mut self.reach else { return };
        if !r.shown(revision) {
            self.reach = None;
            return;
        }
        r.retarget(&self.scene.bodies, self.radius * 1e-4);
        self.win.mask_revision += 1;
    }

    /// The extrude depth drag's step from the feature as the document held it, `shown`, to `next`, written as
    /// `revision`, its arrow standing at `pivot` along `normal`.
    pub(super) fn reach_step(
        &mut self,
        shown: &Value,
        next: &Value,
        revision: Option<u64>,
        [pivot, normal]: [Vec3; 2],
    ) {
        let id = next.get("id").and_then(Value::as_str);
        if self.reach.as_ref().is_none_or(|r| Some(r.feature.as_str()) != id) {
            let mut r = Reach::new(shown, pivot, normal);
            r.retarget(&self.scene.bodies, self.radius * 1e-4);
            self.reach = Some(r);
            self.win.mask_revision += 1;
        }
        // Held only while a write is on its way, so a depth typed or stepped later never meets a stale stretch.
        self.reach = self.reach.take().and_then(|mut r| {
            r.step(next, revision);
            r.waiting().then_some(r)
        });
    }
}
