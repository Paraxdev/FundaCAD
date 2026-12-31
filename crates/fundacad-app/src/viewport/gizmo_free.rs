//! Move's centre dragged on its own carries the bodies in the plane facing the view through it, the grabbed point
//! staying under the cursor. Shift at the press drags the pivot instead.

#[cfg(test)]
#[path = "gizmo_free_tests.rs"]
mod tests;

use std::sync::Arc;

use glam::{DVec3, Vec2, Vec3};
use gpui::{Context, Modifiers, Pixels, Point};
use serde_json::{json, Value};

use super::{clean, decompose, feel, parts, snap, Handle, Kind};
use crate::viewport::scene::Body;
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

/// The handle a body move's values run along once `handle` is pressed. A press on the centre leaves the one before
/// armed until the drag moves, so a click on it never loses the arrow a value was about to be typed along.
pub fn last_at_press(prev: Option<Handle>, handle: Handle) -> Option<Handle> {
    match handle {
        Handle::Origin | Handle::Free => prev,
        h => Some(h),
    }
}

/// The ids of the bodies a move carries: the ones it names, else those the features it names made, else the last one
/// shown, as sources_extent reaches them.
pub fn carried(f: &Value, shown: &[Arc<Body>]) -> Vec<String> {
    let list = |field: &str| -> Vec<&str> {
        f.get(field).and_then(Value::as_array).map_or_else(Vec::new, |a| a.iter().filter_map(Value::as_str).collect())
    };
    let (owners, named) = (list("features"), list("bodies"));
    if !owners.is_empty() {
        let made = |b: &&Arc<Body>| b.face_owners.iter().flatten().any(|o| owners.contains(&o.as_str()));
        return shown.iter().filter(made).map(|b| b.id.clone()).collect();
    }
    if !named.is_empty() || crate::tools::sketch_move::carries(f) {
        return named.into_iter().map(str::to_string).collect();
    }
    shown.last().map(|b| vec![b.id.clone()]).unwrap_or_default()
}

/// `travel` held in the plane spanned by the view's `right` and `up`, each landing on whole `step`s, so a snapped
/// light still rides the view plane and moves by whole steps from where it was grabbed.
pub fn snapped_in_plane(travel: Vec3, right: Vec3, up: Vec3, step: Option<f64>) -> Vec3 {
    let along = |axis: Vec3| {
        let v = f64::from(travel.dot(axis));
        step.filter(|s| *s > 0.0).map_or(v, |s| snap(v, s)) as f32
    };
    right * along(right) + up * along(up)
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
        self.win.camera.view().row(2).truncate().normalize()
    }

    /// The model's corners and edge middles a free drag may land the pivot on, none of the bodies it carries.
    pub(super) fn free_points(&self, f: &Value) -> Vec<(Vec3, parts::PointKind)> {
        let shown: Vec<Arc<Body>> = self.scene.bodies.iter().map(|b| b.source.clone()).collect();
        let carried = carried(f, &shown);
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
        // Under the slop a press is a click, which must leave the move and the armed handle as they were.
        let Some(drag) = self.gizmo.drag.as_ref().filter(|d| d.moved) else { return };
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
        self.gizmo.last = Some(Handle::Free);
        // From what was written, so the number the chip shows types back to the same place.
        let pivot = self.gizmo.pivot.as_dvec3();
        if let Some(dir) = (decompose(&next, pivot).1 - decompose(&start, pivot).1).try_normalize() {
            self.gizmo.free_dir = Some(dir);
        }
        self.gizmo_step(&start, &next, cx);
    }
}
