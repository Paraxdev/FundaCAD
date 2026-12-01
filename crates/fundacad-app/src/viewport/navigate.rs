//! Where a drag takes hold of the view, after FundaCAD 1's navigator anchors: an orbit turns about the model under the
//! press, a pan keeps the point it grabbed under the cursor.

use glam::{Vec2, Vec3};
use gpui::*;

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

/// Probe offsets as shares of the view height, two rings of eight with the outer turned half a step, inner first.
pub fn ring() -> impl Iterator<Item = Vec2> {
    (0..16).map(|i| {
        let (r, a) = if i < 8 { (0.08, i as f32) } else { (0.2, i as f32 - 7.5) };
        let a = a * std::f32::consts::FRAC_PI_4;
        Vec2::new(a.cos(), a.sin()) * r
    })
}

/// Where a ray from `o` along `d` enters the box, its distance along the ray, None when it misses or starts inside.
pub fn box_entry(o: Vec3, d: Vec3, (min, max): (Vec3, Vec3)) -> Option<f32> {
    let (mut lo, mut hi) = (f32::NEG_INFINITY, f32::INFINITY);
    for k in 0..3 {
        if d[k].abs() < 1e-15 {
            if o[k] < min[k] || o[k] > max[k] {
                return None;
            }
            continue;
        }
        let (a, b) = ((min[k] - o[k]) / d[k], (max[k] - o[k]) / d[k]);
        lo = lo.max(a.min(b));
        hi = hi.min(a.max(b));
    }
    (lo <= hi && lo > 0.0).then_some(lo)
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
    last: Point<Pixels>,
    /// An orbit waits for the press to travel, a press that does not is the right click menu.
    started: bool,
    pub(super) orbited: bool,
    pub(super) pivot: Option<Vec3>,
    grab: Option<Vec3>,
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
        if self.motion.locked() {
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
        self.motion.orbiting() || self.nav.as_ref().is_some_and(|d| d.orbited)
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
        let s = self.bounds.size;
        Vec2::new(s.width.as_f32().max(1.0), s.height.as_f32().max(1.0))
    }

    fn ray_local(&self, at: Vec2) -> (Vec3, Vec3) {
        self.ray_at(self.bounds.origin + point(px(at.x), px(at.y)))
    }

    fn on_ray(&self, (o, d): (Vec3, Vec3), depth: f32) -> Vec3 {
        let eye = self.camera.eye();
        let fwd = (self.camera.target - eye).normalize_or_zero();
        o + d * ((depth - self.camera.depth(o)) / d.dot(fwd).max(1e-6))
    }

    fn ortho(&self) -> bool {
        super::display::projection().ortho_for(&self.camera)
    }

    /// The model hits around `at`, inner ring first: the first one found and the least depth of all.
    fn probe(&self, at: Vec2) -> Option<(Vec3, f32)> {
        let size = self.view_size();
        let mut found: Option<(Vec3, f32)> = None;
        for off in ring() {
            let p = at + off * size.y;
            if p.x < 0.0 || p.y < 0.0 || p.x > size.x || p.y > size.y {
                continue;
            }
            let (o, d) = self.ray_local(p);
            let Some(hit) = self.pick_ray(o, d) else { continue };
            let depth = self.camera.depth(hit.point);
            if !self.ortho() && depth <= 0.0 {
                continue;
            }
            found = Some(match found {
                Some((first, least)) => (first, least.min(depth)),
                None => (hit.point, depth),
            });
        }
        found
    }

    /// The open sketch's plane, else the ground while the grid shows, within twice the eye distance.
    fn plane_depth(&self, (o, d): (Vec3, Vec3)) -> Option<f32> {
        let (origin, n) = match &self.sketch {
            Some(e) => (e.plane.origin.as_vec3(), e.plane.n.as_vec3()),
            None if self.display.shows(super::display::OverlayKind::Grid) => (Vec3::ZERO, Vec3::Z),
            None => return None,
        };
        let denom = n.dot(d);
        if denom.abs() <= 1e-9 {
            return None;
        }
        let t = n.dot(origin - o) / denom;
        let depth = self.camera.depth(o + d * t);
        (t > 0.0 && depth <= 2.0 * self.camera.distance && (self.ortho() || depth > 0.0)).then_some(depth)
    }

    /// How far in front of the eye the model or the plane lies at the middle of the view, FundaCAD 1's centreDepth.
    pub(super) fn centre_depth(&self) -> Option<f32> {
        let size = self.view_size();
        let ray = self.ray_local(size * 0.5);
        match self.pick_ray(ray.0, ray.1) {
            Some(hit) => Some(self.camera.depth(hit.point)),
            None => self.plane_depth(ray),
        }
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
        let (o, d) = self.ray_local(at);
        if let Some(hit) = self.pick_ray(o, d) {
            return hit.point;
        }
        if let Some((nearest, _)) = self.probe(at) {
            return nearest;
        }
        if let Some((lo, hi)) = self.scene.aabb() {
            let c = (lo + hi) * 0.5;
            let size = self.view_size();
            let in_front = self.ortho() || self.camera.depth(c) > 0.0;
            if let Some(s) = self.camera.pixel(c, size).filter(|_| in_front) {
                if s.cmpge(Vec2::ZERO).all() && s.cmple(size).all() {
                    return c;
                }
            }
        }
        self.camera.target
    }

    /// FundaCAD 1's zoomAnchor, what a pan takes hold of: the model under the pixel, the sketch plane or the ground,
    /// the nearest model depth around it, where the ray enters the content, and last the target's depth.
    pub(super) fn pan_grab(&self, at: Point<Pixels>) -> Vec3 {
        let at = self.local(at);
        let ray = self.ray_local(at);
        if let Some(hit) = self.pick_ray(ray.0, ray.1) {
            return hit.point;
        }
        if let Some(depth) = self.plane_depth(ray) {
            return self.on_ray(ray, depth);
        }
        if let Some((_, least)) = self.probe(at) {
            return self.on_ray(ray, least);
        }
        let entry = self.scene.aabb().and_then(|b| box_entry(ray.0, ray.1, b));
        match entry.map(|t| ray.0 + ray.1 * t).filter(|p| self.ortho() || self.camera.depth(*p) > 0.0) {
            Some(p) => p,
            None => self.on_ray(ray, self.camera.distance),
        }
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
            drag.pivot = None;
            drag.flick.stop();
            let from = drag.last;
            let grab = *drag.grab.get_or_insert_with(|| self.pan_grab(from));
            let cursor = self.local(event.position);
            self.motion.pan_to(&self.camera, grab, cursor, size);
        } else if !self.sketch_locked() {
            drag.grab = None;
            drag.orbited = true;
            let from = drag.last;
            let pivot = *drag.pivot.get_or_insert_with(|| self.orbit_pivot(from));
            self.motion.orbit_about(&self.camera, pivot, delta, size.y);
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
    use super::{box_entry, ring, PivotPref};
    use glam::{Vec2, Vec3};

    #[test]
    fn the_probe_rings_are_sixteen_inner_first() {
        let r: Vec<Vec2> = ring().collect();
        assert_eq!(r.len(), 16);
        assert!(r[..8].iter().all(|p| (p.length() - 0.08).abs() < 1e-6));
        assert!(r[8..].iter().all(|p| (p.length() - 0.2).abs() < 1e-6));
        let turned = r[8].y.atan2(r[8].x);
        assert!((turned - std::f32::consts::FRAC_PI_8).abs() < 1e-6);
    }

    #[test]
    fn a_ray_enters_a_box_on_its_near_side() {
        let b = (Vec3::splat(-1.0), Vec3::splat(1.0));
        let t = box_entry(Vec3::new(0.0, 0.0, 10.0), -Vec3::Z, b).unwrap();
        assert!((t - 9.0).abs() < 1e-6);
        assert!(box_entry(Vec3::new(5.0, 0.0, 10.0), -Vec3::Z, b).is_none());
        assert!(box_entry(Vec3::ZERO, -Vec3::Z, b).is_none(), "a ray starting inside does not enter");
        assert!(box_entry(Vec3::new(0.0, 0.0, 10.0), Vec3::Z, b).is_none(), "nor one pointing away");
    }

    #[test]
    fn the_pivot_preference_reads_fundacad_1s_names() {
        assert_eq!(PivotPref::parse(Some("origin")), PivotPref::Origin);
        assert_eq!(PivotPref::parse(Some("selection")), PivotPref::Selection);
        assert_eq!(PivotPref::parse(Some("auto")), PivotPref::Auto);
        assert_eq!(PivotPref::parse(None), PivotPref::Auto);
    }
}
