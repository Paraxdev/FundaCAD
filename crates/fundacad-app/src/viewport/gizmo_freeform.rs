//! The move gizmo on the picked parts of a freeform body: arrows and squares slide them, rings turn and cubes size
//! them about their middle, the middle itself follows the pointer in the view's plane.

use glam::{DQuat, DVec3, Vec2, Vec3};
use gpui::{AnyElement, App, Modifiers, Pixels, Point, Window};

use super::sketch::{flat, paint_handles};
use super::{angle_at, feel, free, outline, paint, parts, Handle, Kind, AXES, TURN_STEP};
use crate::freeform::Pose;
use crate::prefs::units::Unit;
use crate::viewport::Viewport;

/// A held handle, or a part pulled by itself. Places are the world's, the pose is the body's.
#[derive(Clone, Debug)]
pub struct Drag {
    pub handle: Handle,
    pub at: DVec3,
    grabbed: Vec3,
    /// What the handle read at the press.
    from: f64,
    extent: DVec3,
    turned: f64,
    pub pose: Pose,
}

const HANDLES: usize = 10;

/// The gizmo at `at`. A lone point has nothing to turn or to size, and parts in a plane nothing to size across it.
pub fn shown(at: Vec3, world_per_px: f32, extent: DVec3, lone: bool) -> Vec<(Handle, Vec<Vec3>)> {
    let mut out = Vec::with_capacity(HANDLES);
    out.extend(outline(Kind::Move, at, world_per_px).into_iter().filter(|(h, _)| match h {
        Handle::Ring(_) => !lone,
        Handle::Cube(k) => !lone && extent[*k] > 1e-6,
        _ => true,
    }));
    out
}

/// The held handle's value as its readout shows it.
pub fn reading(h: Handle, p: &Pose, unit: Unit) -> String {
    let times = |f: f64| format!("×{}", (f * 1000.0).round() / 1000.0);
    match h {
        Handle::Arrow(k) => unit.fmt_length(p.shift[k]),
        Handle::Ring(k) => feel::format_turn(p.turn.to_scaled_axis()[k].to_degrees()),
        Handle::Cube(k) => times(p.factor[k]),
        _ => [0, 1, 2].map(|k| unit.fmt_length(p.shift[k])).join(", "),
    }
}

impl Viewport {
    fn freeform_reading(&self, h: Handle, at: Vec3, position: Point<Pixels>) -> Option<f64> {
        let (o, d) = self.ray_at(position);
        match h {
            Handle::Arrow(k) | Handle::Cube(k) => crate::viewport::drag::axis_travel(at, AXES[k], o, d).map(f64::from),
            Handle::Ring(k) => Some(angle_at(self.plane_point(at, AXES[k], position)?, at, AXES[k])),
            _ => Some(0.0),
        }
    }

    fn freeform_spot(&self, h: Handle, through: Vec3, position: Point<Pixels>) -> Option<Vec3> {
        match h {
            Handle::Plane(n) => self.plane_point(through, AXES[n], position),
            _ => {
                let (o, d) = self.ray_at(position);
                free::view_plane_point(o, d, through, self.facing())
            }
        }
    }

    /// Takes hold of `handle` at `position`. A part pressed off the middle gives the place `on` it that was pressed.
    pub(in crate::viewport) fn freeform_grab(
        &self,
        handle: Handle,
        position: Point<Pixels>,
        on: Option<Vec3>,
    ) -> Option<Drag> {
        self.grab_about(handle, position, on, self.freeform_middle()?)
    }

    /// `freeform_grab` with the handles standing `at` a place for what turns `about` one and is `extent` long.
    pub(in crate::viewport) fn grab_about(
        &self,
        handle: Handle,
        position: Point<Pixels>,
        on: Option<Vec3>,
        (at, about, extent): (DVec3, DVec3, DVec3),
    ) -> Option<Drag> {
        let handle = if handle == Handle::Origin { Handle::Free } else { handle };
        let middle = at.as_vec3();
        Some(Drag {
            handle,
            at,
            grabbed: self.freeform_spot(handle, on.unwrap_or(middle), position).unwrap_or(middle),
            from: self.freeform_reading(handle, middle, position)?,
            extent,
            turned: 0.0,
            pose: Pose::still(about),
        })
    }

    /// The drag with the pointer at `position`, None where it reads nothing, as edge on. Shift makes the steps finer,
    /// Ctrl drops them for a pull and sizes all ways alike on a cube.
    pub(in crate::viewport) fn freeform_dragged(
        &self,
        drag: &Drag,
        position: Point<Pixels>,
        mods: &Modifiers,
    ) -> Option<Drag> {
        let mut out = drag.clone();
        let at = drag.at.as_vec3();
        let wpp = self.world_per_px(at)?;
        let (loose, step) = (free::loose(mods), feel::move_step(wpp, mods.shift));
        match drag.handle {
            Handle::Arrow(k) => {
                let by = self.freeform_reading(drag.handle, at, position)? - drag.from;
                out.pose.shift = AXES[k].as_dvec3() * if loose { by } else { super::snap(by, step) };
            }
            Handle::Ring(k) => {
                let now = self.freeform_reading(drag.handle, at, position)?;
                out.turned += super::wrap(now - drag.from);
                out.from = now;
                let turn =
                    if loose { out.turned } else { super::snap(out.turned, if mods.shift { 1.0 } else { TURN_STEP }) };
                out.pose.turn = DQuat::from_axis_angle(AXES[k].as_dvec3(), turn.to_radians());
            }
            Handle::Cube(k) => {
                let now = self.freeform_reading(drag.handle, at, position)?;
                let f = (now / drag.from).max(parts::MIN_SCALE);
                let f = parts::snap_scale_factor(f, drag.extent[k], step).max(parts::MIN_SCALE);
                out.pose.factor = if loose { DVec3::splat(f) } else { with_axis(DVec3::ONE, k, f) };
            }
            h => {
                let by = (self.freeform_spot(h, drag.grabbed, position)? - drag.grabbed).as_dvec3();
                let by = match h {
                    Handle::Plane(n) if !loose => {
                        let snapped = DVec3::from_array([0, 1, 2].map(|k| super::snap(by[k], step)));
                        with_axis(snapped, n, 0.0)
                    }
                    Handle::Plane(_) => by,
                    _ => free::snapped_travel(drag.at, by, (!loose).then_some(step)),
                };
                out.pose.shift = by;
            }
        }
        Some(out)
    }

    fn freeform_gizmo_shapes(&self) -> Option<Vec<(Handle, Vec<Vec2>)>> {
        let e = self.freeform_edit()?;
        let (at, _, extent) = self.freeform_middle()?;
        let at = e.drag().map_or(at, |d| d.at + d.pose.shift).as_vec3();
        let extent = e.drag().map_or(extent, |d| d.extent);
        self.handle_shapes(at, extent, e.lone())
    }

    /// The handles of `shown` on screen.
    pub(in crate::viewport) fn handle_shapes(
        &self,
        at: Vec3,
        extent: DVec3,
        lone: bool,
    ) -> Option<Vec<(Handle, Vec<Vec2>)>> {
        let line = |(h, l): (Handle, Vec<Vec3>)| {
            let l = l.into_iter().map(|p| self.to_screen(p).map(flat)).collect::<Option<Vec<_>>>()?;
            Some((h, if matches!(h, Handle::Cube(_)) { parts::hull(&l) } else { l }))
        };
        shown(at, self.world_per_px(at)?, extent, lone).into_iter().map(line).collect()
    }

    pub(in crate::viewport) fn freeform_handle_at(&self, position: Point<Pixels>) -> Option<Handle> {
        super::hit(&self.freeform_gizmo_shapes()?, flat(position), 1.0)
    }

    pub(in crate::viewport) fn paint_freeform_gizmo(&self, hover: Option<Handle>, window: &mut Window) {
        let Some(shapes) = self.freeform_gizmo_shapes() else { return };
        let held = self.freeform_edit().and_then(|e| e.drag()).map(|d| d.handle);
        // A part that follows the pointer hides the gizmo, which would cover what it is pulled to.
        if held != Some(Handle::Free) {
            paint_handles(&shapes, hover, held, window);
        }
    }

    pub(in crate::viewport) fn freeform_gizmo_layer(&self, cx: &App) -> Option<AnyElement> {
        self.readout_of(self.freeform_edit()?.drag()?, cx)
    }

    pub(in crate::viewport) fn readout_of(&self, d: &Drag, cx: &App) -> Option<AnyElement> {
        let at = (d.at + d.pose.shift).as_vec3();
        let out = (feel::RING + feel::DIAL_LABEL_OUT) * self.world_per_px(at)?;
        let view = self.win.camera.view();
        let (right, up) = (view.row(0).truncate().normalize(), view.row(1).truncate().normalize());
        let p = self.to_screen(at + (right - up) * out)?;
        let text = reading(d.handle, &d.pose, crate::prefs::units::current());
        Some(paint::readout(p - self.win.bounds.origin, text, cx))
    }
}

pub(in crate::viewport) fn fill(window: &mut Window, pts: &[Vec2], color: gpui::Hsla) {
    let mut path = gpui::PathBuilder::fill();
    for (i, p) in pts.iter().enumerate() {
        let p = gpui::point(gpui::px(p.x), gpui::px(p.y));
        if i == 0 {
            path.move_to(p);
        } else {
            path.line_to(p);
        }
    }
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn with_axis(mut of: DVec3, k: usize, v: f64) -> DVec3 {
    of[k] = v;
    of
}
