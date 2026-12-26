//! Where a drag takes hold of the view, after FundaCAD 1's navigator anchors: an orbit turns about the model under the
//! press, a pan keeps the point it grabbed under the cursor.

use glam::{Vec2, Vec3};
use gpui::*;

use super::anchor::Ctx;
use super::scene::bodies_box;
use super::{Nav, Viewport};
use crate::selection::Pick;

/// FundaCAD 1's orbit pivot preference.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PivotPref {
    /// The model under the cursor.
    #[default]
    Auto,
    Origin,
    /// The centre of the selection, under the cursor while nothing is selected.
    Selection,
}

impl PivotPref {
    pub const ALL: [PivotPref; 3] = [PivotPref::Auto, PivotPref::Origin, PivotPref::Selection];

    pub fn id(self) -> &'static str {
        match self {
            PivotPref::Auto => "auto",
            PivotPref::Origin => "origin",
            PivotPref::Selection => "selection",
        }
    }

    pub fn parse(v: Option<&str>) -> Self {
        match v {
            Some("origin") => PivotPref::Origin,
            Some("selection") => PivotPref::Selection,
            _ => PivotPref::Auto,
        }
    }
}

/// A drag the right or middle button holds through a view step.
#[derive(Clone, Copy, Debug)]
pub(super) enum Held {
    /// An orbit about this pivot.
    Orbit(Vec3),
    /// A pan pulling this grabbed point onto this cursor pixel.
    Pan(Vec3, Vec2),
}

/// FundaCAD 1's ZOOM_PER_DRAG_PX: a zoom drag pixel counts as this many wheel pixels.
const ZOOM_PER_DRAG_PX: f32 = 3.0;

pub(super) struct NavDrag {
    pub kind: Nav,
    pub button: MouseButton,
    from: Point<Pixels>,
    pub(super) last: Point<Pixels>,
    /// An orbit waits for the press to travel, a press that does not is the right click menu.
    started: bool,
    pub(super) orbited: bool,
    pub(super) pivot: Option<Vec3>,
    pub(super) grab: Option<Vec3>,
    pub(super) flick: super::inertia::Flick,
}

impl NavDrag {
    pub fn new(kind: Nav, at: Point<Pixels>, button: MouseButton) -> Self {
        Self {
            kind,
            button,
            from: at,
            last: at,
            started: false,
            orbited: false,
            pivot: None,
            grab: None,
            flick: Default::default(),
        }
    }
}

impl Viewport {
    /// Whether the view takes input: not while a sketch's flight to its plane is in the air. Input while a sketch is
    /// open counts as navigating it, which keeps the view where the user took it on exit.
    pub(super) fn nav_input_open(&mut self) -> bool {
        if self.win.motion.locked() {
            return false;
        }
        if self.sketch.is_some() {
            self.sketch_navigated = true;
        }
        self.unsettled = true;
        true
    }

    /// An orbit drag has begun, or its easing has not finished.
    pub(super) fn orbiting(&self) -> bool {
        self.win.motion.orbiting() || self.nav.as_ref().is_some_and(|d| d.orbited)
    }

    /// The drag the right or middle button holds, its pivot or grab taken now if it has not moved yet, as FundaCAD 1's
    /// beginOrbit and beginPan take theirs at the press.
    pub(super) fn held_nav(&mut self) -> Option<Held> {
        let drag = self.nav.as_ref()?;
        let (last, grab, pivot) = (drag.last, drag.grab, drag.pivot);
        let held = if drag.kind == Nav::Zoom {
            return None;
        } else if grab.is_some() || drag.kind == Nav::Pan {
            Held::Pan(grab.unwrap_or_else(|| self.pan_grab(last)), self.local(last))
        } else if self.sketch_locked() {
            return None;
        } else {
            Held::Orbit(pivot.unwrap_or_else(|| self.orbit_pivot(last)))
        };
        let drag = self.nav.as_mut()?;
        match held {
            Held::Pan(g, _) => drag.grab = Some(g),
            Held::Orbit(p) => drag.pivot = Some(p),
        }
        Some(held)
    }

    pub(super) fn view_size(&self) -> Vec2 {
        let s = self.win.bounds.size;
        Vec2::new(s.width.as_f32().max(1.0), s.height.as_f32().max(1.0))
    }

    pub(super) fn nav_ctx<R>(&self, f: impl FnOnce(&Ctx) -> R) -> R {
        self.nav_ctx_at(&self.win.camera, f)
    }

    pub(super) fn nav_ctx_at<R>(&self, cam: &super::camera::Camera, f: impl FnOnce(&Ctx) -> R) -> R {
        let cast = |o: Vec3, d: Vec3| self.pick_ray(o, d).map(|h| h.point);
        let aabb = self.scene.aabb();
        let plane = match &self.sketch {
            Some(e) => Some((e.plane.origin.as_vec3(), e.plane.n.as_vec3())),
            None if self.win.display.shows(super::display::OverlayKind::Grid) => Some(super::anchor::ground(aabb)),
            None => None,
        };
        let ortho = super::display::projection().ortho_for(cam);
        f(&Ctx { cam, size: self.view_size(), ortho, cast: &cast, plane, aabb })
    }

    pub(super) fn centre_depth(&self) -> Option<f32> {
        self.nav_ctx(|c| c.centre_depth())
    }

    pub(super) fn selection_centre(&self) -> Option<Vec3> {
        let mut points: Vec<Vec3> = Vec::new();
        for p in &self.picking.selection.picks {
            match p {
                Pick::Face { point, .. } => points.push(Vec3::from(*point)),
                Pick::Edge { mid, .. } => points.push(Vec3::from(*mid)),
                Pick::Body { body } => {
                    let found = self.scene.bodies.iter().find(|b| b.source.id == *body);
                    if let Some((lo, hi)) = found.and_then(|b| bodies_box([&*b.source])) {
                        points.extend([lo, hi]);
                    }
                }
                _ => {}
            }
        }
        super::scene::span(points.into_iter()).map(|(lo, hi)| (lo + hi) * 0.5)
    }

    /// FundaCAD 1's orbitPivot: the preference, then the model under the pixel, the nearest model around it, the
    /// content's centre while it is on screen, and last the target.
    pub(super) fn orbit_pivot(&self, at: Point<Pixels>) -> Vec3 {
        match crate::prefs::navigation::current().pivot {
            PivotPref::Origin => return Vec3::ZERO,
            PivotPref::Selection => {
                if let Some(c) = self.selection_centre() {
                    return c;
                }
            }
            PivotPref::Auto => {}
        }
        let at = self.local(at);
        self.nav_ctx(|c| c.orbit_pivot(at))
    }

    /// FundaCAD 1's zoomAnchor is what a pan takes hold of.
    pub(super) fn pan_grab(&self, at: Point<Pixels>) -> Vec3 {
        let at = self.local(at);
        self.nav_ctx(|c| c.zoom_anchor(at).point)
    }

    /// A move while the right or middle button drives the view. False once the button is no longer held.
    pub(super) fn nav_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        let Some(mut drag) = self.nav.take() else { return false };
        if !self.nav_input_open() {
            drag.last = event.position;
            drag.grab = None;
            drag.pivot = None;
            self.nav = Some(drag);
            return true;
        }
        // gpui reports one held button, Left before Right before Middle, so a second button would hide this one. Its
        // own release ends the drag, this only catches a release that never reached the window.
        if event.pressed_button.is_none() {
            self.coast(&drag);
            cx.notify();
            return true;
        }
        let dt = drag.flick.tick(std::time::Instant::now());
        self.right.moved(event.position);
        if drag.kind == Nav::Zoom {
            let dy = event.position.y.as_f32() - drag.last.y.as_f32();
            drag.started = true;
            drag.last = event.position;
            let from = drag.from;
            self.nav = Some(drag);
            self.zoom_by(super::motion::zoom_log(-ZOOM_PER_DRAG_PX * dy), from, cx);
            return true;
        }
        // Shift turns a right orbit into a pan mid drag, as the default preset's Shift right pans.
        let shifted = event.modifiers.shift && drag.button == MouseButton::Right && drag.kind == Nav::Orbit;
        let pan = drag.kind == Nav::Pan || shifted;
        if !pan && !drag.started && !Self::dragged(drag.from, event.position) {
            self.nav = Some(drag);
            return true;
        }
        drag.started = true;
        let delta = self.local(event.position) - self.local(drag.last);
        let size = self.view_size();
        if pan {
            if drag.pivot.take().is_some() {
                drag.flick.stop();
            }
            drag.flick.add(delta, dt);
            let from = drag.last;
            let grab = *drag.grab.get_or_insert_with(|| self.pan_grab(from));
            let cursor = self.local(event.position);
            self.win.motion.pan_to(&self.win.camera, grab, cursor, size);
        } else if !self.sketch_locked() {
            if drag.grab.take().is_some() {
                drag.flick.stop();
            }
            drag.orbited = true;
            let from = drag.last;
            let pivot = *drag.pivot.get_or_insert_with(|| self.orbit_pivot(from));
            self.win.motion.orbit_about(&self.win.camera, pivot, delta, size.y);
            drag.flick.add(delta, dt);
        }
        drag.last = event.position;
        self.nav = Some(drag);
        cx.notify();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::PivotPref;

    #[test]
    fn the_pivot_preference_reads_fundacad_1s_names() {
        assert_eq!(PivotPref::parse(Some("origin")), PivotPref::Origin);
        assert_eq!(PivotPref::parse(Some("selection")), PivotPref::Selection);
        assert_eq!(PivotPref::parse(Some("auto")), PivotPref::Auto);
        assert_eq!(PivotPref::parse(None), PivotPref::Auto);
    }
}
