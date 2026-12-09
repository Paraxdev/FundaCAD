//! Move's centre dragged on its own carries the bodies in the plane facing the view through it, the grabbed point
//! staying under the cursor. Shift at the press drags the pivot instead.

#[cfg(test)]
#[path = "gizmo_free_tests.rs"]
mod tests;

use glam::{DVec3, Vec2, Vec3};
use gpui::{Context, Modifiers, Pixels, Point};
use serde_json::{json, Value};

use super::{clean, decompose, feel, parts, snap, Handle, Kind};
use crate::viewport::Viewport;

/// Which drag a press on the centre starts. Read once at the press, a Shift pressed or let go mid drag changes nothing,
/// so the bodies never jump back to where they were nor the pivot to the cursor.
pub fn centre_grab(shift: bool) -> Handle {
    if shift {
        Handle::Origin
    } else {
        Handle::Free
    }
}

/// Whether a free drag skips every snap and follows the cursor exactly.
pub fn loose(mods: &Modifiers) -> bool {
    mods.control || mods.platform
}

/// Where the ray from `o` along `d` meets the plane through `through` square to the view direction `facing`, none
/// behind the ray's start or edge on.
pub fn view_plane_point(o: Vec3, d: Vec3, through: Vec3, facing: Vec3) -> Option<Vec3> {
    let denom = d.dot(facing);
    if denom.abs() < 1e-6 {
        return None;
    }
    let along = (through - o).dot(facing) / denom;
    (along > 0.0).then(|| o + d * along)
}

/// `travel` with each axis landing the pivot on whole `step`s from where it stood at `from`, as a square's slide does.
pub fn snapped_travel(from: DVec3, travel: DVec3, step: Option<f64>) -> DVec3 {
    let Some(step) = step.filter(|s| *s > 0.0) else { return travel };
    DVec3::from_array([0, 1, 2].map(|k| snap(from[k] + travel[k], step) - from[k]))
}

/// The move after its pivot travelled `travel` more from `start`. Only the d's change, so the turn keeps its numbers.
pub fn free_moved(start: &Value, pivot: Vec3, travel: DVec3, step: Option<f64>) -> Value {
    let mut f = start.clone();
    let (_, t) = decompose(start, pivot.as_dvec3());
    let by = snapped_travel(t, travel, step);
    for (k, key) in ["dx", "dy", "dz"].iter().enumerate() {
        let d = start.get(*key).and_then(Value::as_f64).unwrap_or(0.0);
        f[*key] = json!(clean(d + by[k]));
    }
    f
}

impl Viewport {
    /// The view's forward direction, the normal of the plane a free drag runs in.
    pub(in crate::viewport) fn facing(&self) -> Vec3 {
        self.camera.view().row(2).truncate().normalize()
    }

    /// The model's corners and edge middles a free drag may land the pivot on, none of the bodies it carries.
    pub(super) fn free_points(&self, f: &Value) -> Vec<(Vec3, parts::PointKind)> {
        let carried = super::super::move_preview::bodies(f);
        self.scene
            .bodies
            .iter()
            .filter(|b| !carried.iter().any(|id| *id == b.source.id))
            .flat_map(|b| parts::edge_points(&super::super::edges::polylines(&b.source)))
            .collect()
    }

    /// The bodies carried with the cursor: the pivot lands on a model point near it, else on whole steps, else with
    /// Ctrl exactly where the cursor takes it.
    pub(super) fn free_drag(&mut self, position: Point<Pixels>, mods: &Modifiers, cx: &mut Context<Self>) {
        let Some(drag) = &self.gizmo.drag else { return };
        let (o, d) = self.ray_at(position);
        let Some(p) = view_plane_point(o, d, drag.point, self.facing()) else { return };
        let (start, at, mut travel) = (drag.start.clone(), drag.at, p - drag.point);
        let loose = loose(mods);
        let to = |q: Vec3| self.to_screen(q).map(|s| Vec2::new(s.x.as_f32(), s.y.as_f32()));
        let landed = match (loose, to(at + travel)) {
            (false, Some(c)) => parts::pick_point(&drag.points, to, c, super::super::placing::SNAP_PX),
            _ => None,
        };
        if let Some((q, _)) = landed {
            travel = q - at;
        }
        let step =
            (!loose && landed.is_none()).then(|| feel::step(Kind::Move, self.world_per_px(at).unwrap_or(0.1), false));
        let next = free_moved(&start, self.gizmo.pivot, travel.as_dvec3(), step);
        if let Some(drag) = &mut self.gizmo.drag {
            drag.snapped = landed.is_some();
        }
        if let Some(dir) = travel.as_dvec3().try_normalize() {
            self.gizmo.free_dir = Some(dir);
        }
        self.gizmo_step(&start, &next, cx);
    }
}
