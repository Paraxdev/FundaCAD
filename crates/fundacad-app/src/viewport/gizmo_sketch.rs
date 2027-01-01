//! FundaCAD 1's move gizmo on a sketch selection (sketchMoveTarget.ts with IN_PLANE_HANDLES): arrows along the
//! sketch's X and Y, the square between them, the ring about its normal and the cubes that resize it evenly. Its
//! geometry is in sketch millimetres, its hits and drawing on screen as the model gizmo's.

use glam::{DVec2, Vec2};
use gpui::{AnyElement, App, Context, Hsla, MouseButton, MouseMoveEvent, Pixels, Point, Window};

use super::{feel, paint, parts, Handle, TURN_STEP};
use crate::prefs::units::Unit;
use crate::sketch::modify::Similarity;
use crate::viewport::Viewport;

#[cfg(test)]
#[path = "gizmo_sketch_tests.rs"]
mod tests;

/// In drawing order, so the arrows sit on top.
pub const HANDLES: [Handle; 6] =
    [Handle::Ring(2), Handle::Plane(2), Handle::Cube(0), Handle::Cube(1), Handle::Arrow(0), Handle::Arrow(1)];
const RING_STEPS: usize = 48;

fn axis(k: usize) -> DVec2 {
    if k == 0 {
        DVec2::X
    } else {
        DVec2::Y
    }
}

fn square(c: DVec2, side: f64) -> Vec<DVec2> {
    let h = side / 2.0;
    [(-h, -h), (h, -h), (h, h), (-h, h), (-h, -h)].iter().map(|(a, b)| c + DVec2::new(*a, *b)).collect()
}

/// Each handle's polyline in sketch millimetres, at the model gizmo's screen size for `mm_per_px`.
pub fn outline(at: DVec2, mm_per_px: f64) -> Vec<(Handle, Vec<DVec2>)> {
    let m = |v: f32| f64::from(v) * mm_per_px;
    HANDLES
        .iter()
        .map(|&h| {
            let line = match h {
                Handle::Arrow(k) => vec![at, at + axis(k) * m(feel::MOVE_ARROW)],
                Handle::Ring(_) => (0..=RING_STEPS)
                    .map(|i| {
                        at + DVec2::from_angle(i as f64 / RING_STEPS as f64 * std::f64::consts::TAU) * m(feel::RING)
                    })
                    .collect(),
                Handle::Plane(_) => square(at + DVec2::splat(m(feel::PLANE_AT)), m(feel::PLANE_HIT)),
                Handle::Cube(k) => square(at + axis(k) * m(feel::SCALE_AT), m(feel::SCALE_BOX)),
                Handle::Origin | Handle::Push(_) | Handle::Taper | Handle::Free => vec![at],
            };
            (h, line)
        })
        .collect()
}

fn bearing(d: DVec2) -> Option<f64> {
    (d.length() > 1e-9).then(|| d.y.atan2(d.x).to_degrees())
}

/// A held handle: where it was pressed, about what, and the turn a ring has gathered across the seam.
pub struct Drag {
    pub handle: Handle,
    pub pivot: DVec2,
    press: DVec2,
    /// The selection's width and height at the press, which a cube's factor lands whole steps of.
    extent: DVec2,
    pub mm_per_px: f64,
    last: Option<f64>,
    turned: f64,
    /// Ctrl held at the press: letting go adds moved copies, the originals left where they are.
    pub copy: bool,
}

impl Drag {
    pub fn new(handle: Handle, pivot: DVec2, press: DVec2, extent: DVec2, mm_per_px: f64) -> Self {
        Drag { handle, pivot, press, extent, mm_per_px, last: bearing(press - pivot), turned: 0.0, copy: false }
    }

    /// The pose with the pointer at `now`: slides snap to the move step, turns to 15 degrees and resizes to whole
    /// steps of the selection's extent, Shift making each finer.
    pub fn pose(&mut self, now: DVec2, fine: bool) -> Similarity {
        let mut s = Similarity::identity(self.pivot);
        let step = feel::move_step(self.mm_per_px as f32, fine);
        let d = now - self.press;
        match self.handle {
            Handle::Arrow(k) => s.t = axis(k) * super::snap(d.dot(axis(k)), step),
            Handle::Plane(_) => s.t = DVec2::new(super::snap(d.x, step), super::snap(d.y, step)),
            Handle::Ring(_) => {
                if let (Some(from), Some(to)) = (self.last, bearing(now - self.pivot)) {
                    self.turned += super::wrap(to - from);
                }
                self.last = bearing(now - self.pivot).or(self.last);
                s.angle = super::snap(self.turned, if fine { 1.0 } else { TURN_STEP });
            }
            Handle::Cube(k) => {
                let from = (self.press - self.pivot)[k];
                if from.abs() > 1e-9 {
                    let f = ((now - self.pivot)[k] / from).max(parts::MIN_SCALE);
                    let extent = if self.extent[k] > 1e-9 { self.extent[k] } else { self.extent.max_element() };
                    s.f = parts::snap_scale_factor(f, extent, step).max(parts::MIN_SCALE);
                }
            }
            Handle::Origin | Handle::Push(_) | Handle::Taper | Handle::Free => {}
        }
        s
    }
}

/// The held handle's value as its readout shows it.
pub fn reading(h: Handle, s: &Similarity, unit: Unit) -> String {
    match h {
        Handle::Arrow(k) => unit.fmt_length(s.t[k]),
        Handle::Plane(_) => format!("{}, {}", unit.fmt_length(s.t.x), unit.fmt_length(s.t.y)),
        Handle::Ring(_) => feel::format_turn(s.angle),
        _ => format!("×{}", (s.f * 1000.0).round() / 1000.0),
    }
}

pub(in crate::viewport) fn flat(p: Point<Pixels>) -> Vec2 {
    Vec2::new(p.x.as_f32(), p.y.as_f32())
}

impl Viewport {
    fn sketch_screen(&self, p: DVec2) -> Option<Vec2> {
        let e = self.sketch.as_ref()?;
        self.to_screen(e.plane.to_3d(p).as_vec3()).map(flat)
    }

    /// Where the gizmo stands and its scale: on the selection's centre, carried along by a held slide.
    fn sketch_gizmo_at(&self) -> Option<(DVec2, f64)> {
        let e = self.sketch.as_ref()?;
        if let Some(d) = &self.sketch_ui.gizmo {
            return Some((d.pivot + e.gizmo.map_or(DVec2::ZERO, |s| s.t), d.mm_per_px));
        }
        if !e.gizmo_shows() {
            return None;
        }
        let (lo, hi) = e.movable_box()?;
        Some(((lo + hi) / 2.0, 1.0 / self.px_per_mm()))
    }

    fn sketch_gizmo_shapes(&self) -> Option<Vec<(Handle, Vec<Vec2>)>> {
        let (at, m) = self.sketch_gizmo_at()?;
        outline(at, m)
            .into_iter()
            .map(|(h, l)| Some((h, l.into_iter().map(|p| self.sketch_screen(p)).collect::<Option<Vec<_>>>()?)))
            .collect()
    }

    /// A press on one of the gizmo's handles takes hold of it.
    pub(in crate::viewport) fn sketch_gizmo_press(
        &mut self,
        position: Point<Pixels>,
        copy: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(h) = self.sketch_gizmo_shapes().and_then(|s| super::hit(&s, flat(position), 1.0)) else {
            return false;
        };
        let (Some(p), mm_per_px) = (self.sketch_point(position), 1.0 / self.px_per_mm()) else { return false };
        let Some(e) = self.sketch.as_mut() else { return false };
        let Some((lo, hi)) = e.movable_box() else { return false };
        let pivot = (lo + hi) / 2.0;
        e.gizmo = Some(Similarity::identity(pivot));
        self.sketch_ui.gizmo = Some(Drag { copy, ..Drag::new(h, pivot, p, hi - lo, mm_per_px) });
        cx.notify();
        true
    }

    /// The pointer over the gizmo: lights the handle under it, or moves the held one. True when a drag took it.
    pub(in crate::viewport) fn sketch_gizmo_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        if self.sketch_ui.gizmo.is_none() {
            let hover = self.sketch_gizmo_shapes().and_then(|s| super::hit(&s, flat(event.position), 1.0));
            if hover != self.sketch_ui.gizmo_hover {
                self.sketch_ui.gizmo_hover = hover;
                cx.notify();
            }
            return false;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            self.sketch_gizmo_release(cx);
            return true;
        }
        if let Some(p) = self.sketch_point(event.position) {
            let pose = self.sketch_ui.gizmo.as_mut().map(|d| d.pose(p, event.modifiers.shift));
            if let Some(e) = self.sketch.as_mut() {
                e.gizmo = pose;
            }
        }
        cx.notify();
        true
    }

    /// Letting go applies the pose as one undo step.
    pub(in crate::viewport) fn sketch_gizmo_release(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(drag) = self.sketch_ui.gizmo.take() else { return false };
        let label = self.sketch.as_mut().and_then(|e| e.gizmo.take().and_then(|s| e.gizmo_apply(s, drag.copy)));
        self.sketch_notice(cx);
        if let Some(label) = label {
            self.commit_sketch(label, cx);
        }
        cx.notify();
        true
    }

    /// Esc while a handle is held puts the selection back.
    pub(in crate::viewport) fn sketch_gizmo_cancel(&mut self, cx: &mut Context<Self>) -> bool {
        if self.sketch_ui.gizmo.take().is_none() {
            return false;
        }
        if let Some(e) = self.sketch.as_mut() {
            e.gizmo = None;
        }
        cx.notify();
        true
    }

    pub(in crate::viewport) fn paint_sketch_gizmo(&self, window: &mut Window) {
        let Some(shapes) = self.sketch_gizmo_shapes() else { return };
        let grabbed = self.sketch_ui.gizmo.as_ref().map(|d| d.handle);
        let hover = self.sketch_ui.gizmo_hover;
        paint_handles(&shapes, hover, grabbed, window);
    }

    /// The held handle's value beside the gizmo.
    pub(in crate::viewport) fn sketch_gizmo_layer(&self, cx: &App) -> Option<AnyElement> {
        let d = self.sketch_ui.gizmo.as_ref()?;
        let s = self.sketch.as_ref()?.gizmo?;
        let out = f64::from(feel::RING + feel::DIAL_LABEL_OUT) * d.mm_per_px;
        let p = self.to_screen(self.sketch.as_ref()?.plane.to_3d(d.pivot + s.t + DVec2::new(out, -out)).as_vec3())?;
        Some(paint::readout(p - self.win.bounds.origin, reading(d.handle, &s, crate::prefs::units::current()), cx))
    }
}

/// Draws a gizmo from its handles on screen, the held or hovered one lit.
pub(in crate::viewport) fn paint_handles(
    shapes: &[(Handle, Vec<Vec2>)],
    hover: Option<Handle>,
    grabbed: Option<Handle>,
    window: &mut Window,
) {
    let lit = grabbed.or(hover);
    let look = feel::arrow(super::Kind::Move);
    let origin = Hsla::from(gpui::rgb(feel::ORIGIN_IDLE));
    for (h, line) in shapes {
        let on = lit == Some(*h);
        let color = if on { feel::hot() } else { feel::axis(axis_of(*h)) };
        match (*h, line.as_slice()) {
            (Handle::Ring(k), _) => {
                let r = feel::ring_look(*h, hover, grabbed);
                let color = if r.held { feel::hot() } else { feel::axis(k) };
                paint::shape(window, line, Some((r.width, 0.0)), color.opacity(r.opacity));
            }
            (Handle::Arrow(_), &[root, tip]) => {
                let dir = (tip - root).try_normalize().unwrap_or(Vec2::X);
                let base = tip - dir * look.head.min(tip.distance(root));
                paint::shape(window, &[root, base], Some((look.shaft, 0.0)), color);
                let side = dir.perp() * look.head_r;
                paint::shape(window, &[tip, base + side, base - side], None, color);
            }
            (Handle::Cube(_), quad) if quad.len() >= 4 => paint::shape(window, quad, None, color),
            (Handle::Origin, &[at]) => {
                paint::shape(window, &paint::disc(at, feel::ORIGIN_R), None, if on { color } else { origin });
            }
            (Handle::Plane(n), quad) if quad.len() >= 4 => {
                let c = quad[..4].iter().copied().sum::<Vec2>() / 4.0;
                let k = feel::PLANE_SIZE / feel::PLANE_HIT;
                let small: Vec<Vec2> = quad[..4].iter().map(|p| c + (*p - c) * k).collect();
                let opacity = if on { feel::PLANE_HOT_OPACITY } else { feel::PLANE_OPACITY };
                paint::shape(window, &small, None, feel::axis(n).opacity(opacity));
            }
            _ => {}
        }
    }
}

fn axis_of(h: Handle) -> usize {
    match h {
        Handle::Arrow(k) | Handle::Ring(k) | Handle::Plane(k) | Handle::Cube(k) | Handle::Push(k) => k,
        Handle::Origin | Handle::Taper | Handle::Free => 0,
    }
}
