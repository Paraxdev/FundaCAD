//! FundaCAD 1's navigator anchors (anchor.ts): what a wheel zoom scales about, what an orbit turns about and what a
//! pan takes hold of, worked out from a raycast and the camera alone so they run headless.

use glam::{Vec2, Vec3};

use super::camera::Camera;

#[cfg(test)]
#[path = "anchor_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "nav_kit_tests.rs"]
pub(crate) mod kit;

#[cfg(test)]
#[path = "dive_tests.rs"]
mod dive_tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Model,
    Plane,
    Probe,
    Box,
    Target,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    pub point: Vec3,
    pub kind: Kind,
    /// Along the view axis from the eye.
    pub depth: f32,
}

pub struct Ctx<'a> {
    pub cam: &'a Camera,
    /// The view in logical pixels.
    pub size: Vec2,
    pub ortho: bool,
    /// The nearest model point along a ray from an origin along a unit direction, both sides of every face.
    pub cast: &'a dyn Fn(Vec3, Vec3) -> Option<Vec3>,
    /// The open sketch's plane or the ground while the grid shows, as a point and its normal.
    pub plane: Option<(Vec3, Vec3)>,
    pub aabb: Option<(Vec3, Vec3)>,
}

/// Probe offsets as shares of the view height, two rings of eight with the outer turned half a step, inner first.
pub fn ring() -> impl Iterator<Item = Vec2> {
    (0..16).map(|i| {
        let (r, a) = if i < 8 { (0.08, i as f32) } else { (0.2, i as f32 - 7.5) };
        let a = a * std::f32::consts::FRAC_PI_4;
        Vec2::new(a.cos(), a.sin()) * r
    })
}

/// The ground plane while the grid shows: on the model's floor, where the renderer draws the grid, else z = 0.
pub fn ground(aabb: Option<(Vec3, Vec3)>) -> (Vec3, Vec3) {
    (Vec3::new(0.0, 0.0, aabb.map_or(0.0, |(lo, _)| lo.z)), Vec3::Z)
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

impl Ctx<'_> {
    fn ndc(&self, at: Vec2) -> Vec2 {
        Vec2::new(at.x / self.size.x * 2.0 - 1.0, 1.0 - at.y / self.size.y * 2.0)
    }

    pub fn ray(&self, at: Vec2) -> (Vec3, Vec3) {
        self.cam.nav_ray(self.ndc(at), self.size.x / self.size.y)
    }

    fn on_ray(&self, (o, d): (Vec3, Vec3), depth: f32) -> Vec3 {
        let fwd = (self.cam.target - self.cam.eye()).normalize_or_zero();
        o + d * ((depth - self.cam.depth(o)) / d.dot(fwd).max(1e-6))
    }

    fn in_front(&self, depth: f32) -> bool {
        self.ortho || depth > 0.0
    }

    fn anchor(&self, point: Vec3, kind: Kind) -> Anchor {
        Anchor { point, kind, depth: self.cam.depth(point) }
    }

    /// The model hits around `at`, inner ring first: the first one found and the least depth of all.
    pub fn probe(&self, at: Vec2) -> Option<(Vec3, f32)> {
        let mut found: Option<(Vec3, f32)> = None;
        for off in ring() {
            let p = at + off * self.size.y;
            if p.x < 0.0 || p.y < 0.0 || p.x > self.size.x || p.y > self.size.y {
                continue;
            }
            let (o, d) = self.ray(p);
            let Some(hit) = (self.cast)(o, d) else { continue };
            let depth = self.cam.depth(hit);
            if !self.in_front(depth) {
                continue;
            }
            found = Some(match found {
                Some((first, least)) => (first, least.min(depth)),
                None => (hit, depth),
            });
        }
        found
    }

    /// The plane's depth along the ray, when it lies ahead within twice the eye distance.
    pub fn plane_depth(&self, (o, d): (Vec3, Vec3)) -> Option<f32> {
        let (origin, n) = self.plane?;
        let denom = n.dot(d);
        if denom.abs() <= 1e-9 {
            return None;
        }
        let t = n.dot(origin - o) / denom;
        let depth = self.cam.depth(o + d * t);
        (t > 0.0 && depth <= 2.0 * self.cam.distance && self.in_front(depth)).then_some(depth)
    }

    /// FundaCAD 1's centreDepth: how far in front of the eye the model or the plane lies at the middle of the view.
    pub fn centre_depth(&self) -> Option<f32> {
        let ray = self.ray(self.size * 0.5);
        match (self.cast)(ray.0, ray.1) {
            Some(hit) => Some(self.cam.depth(hit)),
            None => self.plane_depth(ray),
        }
    }

    /// FundaCAD 1's orbitPivot past the preference: the model under the pixel, the nearest model around it, the
    /// content's centre while it is on screen, and last the target.
    pub fn orbit_pivot(&self, at: Vec2) -> Vec3 {
        let (o, d) = self.ray(at);
        if let Some(hit) = (self.cast)(o, d) {
            return hit;
        }
        if let Some((nearest, _)) = self.probe(at) {
            return nearest;
        }
        if let Some((lo, hi)) = self.aabb {
            let c = (lo + hi) * 0.5;
            let shown = self.cam.pixel(c, self.size).filter(|_| self.in_front(self.cam.depth(c)));
            if shown.is_some_and(|s| s.cmpge(Vec2::ZERO).all() && s.cmple(self.size).all()) {
                return c;
            }
        }
        self.cam.target
    }

    /// FundaCAD 1's zoomAnchor: the model under the pixel, the plane, the nearest model depth around it, where the
    /// ray enters the content, and last the target's depth.
    pub fn zoom_anchor(&self, at: Vec2) -> Anchor {
        let ray = self.ray(at);
        if let Some(hit) = (self.cast)(ray.0, ray.1) {
            return self.anchor(hit, Kind::Model);
        }
        if let Some(depth) = self.plane_depth(ray) {
            return self.anchor(self.on_ray(ray, depth), Kind::Plane);
        }
        if let Some((_, least)) = self.probe(at) {
            return self.anchor(self.on_ray(ray, least), Kind::Probe);
        }
        let entry = self.aabb.and_then(|b| box_entry(ray.0, ray.1, b)).map(|t| ray.0 + ray.1 * t);
        match entry.filter(|p| self.in_front(self.cam.depth(*p))) {
            Some(p) => self.anchor(p, Kind::Box),
            None => self.anchor(self.on_ray(ray, self.cam.distance), Kind::Target),
        }
    }

    /// What a wheel zooms about: the model under the pixel, else the point at the target's depth.
    pub fn wheel_anchor(&self, at: Vec2) -> Anchor {
        let (o, d) = self.ray(at);
        match (self.cast)(o, d) {
            Some(hit) => self.anchor(hit, Kind::Model),
            None => {
                let p = super::motion::zoom::plane_anchor(self.cam, self.ndc(at), self.size.x / self.size.y);
                self.anchor(p, Kind::Target)
            }
        }
    }
}
