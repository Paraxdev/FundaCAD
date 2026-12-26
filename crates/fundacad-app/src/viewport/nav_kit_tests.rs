//! FundaCAD 1's navigator test kit (tests/viewport/navigator/kit.ts): an analytic scene of boxes and a camera driven
//! through the same anchor and motion calls the viewport makes, one frame every 1/60 s.

use std::cell::Cell;
use std::time::{Duration, Instant};

use glam::{Vec2, Vec3};

use super::{Anchor, Ctx};
use crate::viewport::camera::Camera;
use crate::viewport::clip;
use crate::viewport::motion::snap::{Look, RAY_BUDGET};
use crate::viewport::motion::{zoom_log, Motion, SMOOTH_TIME};

pub type Box3 = (Vec3, Vec3);

pub const UNIT_BOX: Box3 = (Vec3::new(-20.0, -15.0, 0.0), Vec3::new(20.0, 15.0, 20.0));

/// kit.ts rayBox: the entry distance, and from inside the far wall's, as a two sided mesh raycast gives.
pub fn ray_box(o: Vec3, d: Vec3, (lo, hi): Box3) -> Option<f32> {
    let (mut tmin, mut tmax) = (f32::NEG_INFINITY, f32::INFINITY);
    for k in 0..3 {
        if d[k].abs() < 1e-15 {
            if o[k] < lo[k] || o[k] > hi[k] {
                return None;
            }
            continue;
        }
        let (a, c) = ((lo[k] - o[k]) / d[k], (hi[k] - o[k]) / d[k]);
        tmin = tmin.max(a.min(c));
        tmax = tmax.min(a.max(c));
    }
    if tmin > tmax || tmax < 0.0 {
        return None;
    }
    Some(if tmin >= 0.0 { tmin } else { tmax })
}

pub fn contains((lo, hi): Box3, p: Vec3) -> bool {
    p.cmpge(lo).all() && p.cmple(hi).all()
}

pub struct Sim {
    pub cam: Camera,
    pub motion: Motion,
    pub boxes: Vec<Box3>,
    pub size: Vec2,
    /// The sketch plane or the ground the viewport would hand the anchors, none by default.
    pub plane: Option<(Vec3, Vec3)>,
    /// Rays cast into the scene so far.
    pub rays: Cell<usize>,
    /// Whether the frames look over the view to land a zoom early, as the viewport's do.
    pub looks: bool,
    /// What each ray costs on the look's clock, which moves only by rays.
    pub ray_cost: Duration,
    clock: Cell<Instant>,
    now: Instant,
}

fn cast_boxes(boxes: &[Box3], rays: &Cell<usize>, o: Vec3, d: Vec3) -> Option<Vec3> {
    rays.set(rays.get() + 1);
    let t = boxes.iter().filter_map(|b| ray_box(o, d, *b)).reduce(f32::min)?;
    Some(o + d * t)
}

impl Sim {
    pub fn new(boxes: Vec<Box3>, cam: Camera, size: Vec2) -> Self {
        clip::set_boxes(boxes.clone());
        clip::set_view_height(size.y);
        let now = Instant::now();
        Self {
            cam,
            motion: {
                let mut m = Motion::default();
                m.smooth = Some(SMOOTH_TIME);
                m
            },
            boxes,
            size,
            plane: None,
            rays: Cell::new(0),
            looks: true,
            ray_cost: Duration::ZERO,
            clock: Cell::new(now),
            now,
        }
    }

    pub fn cast(&self, o: Vec3, d: Vec3) -> Option<Vec3> {
        cast_boxes(&self.boxes, &self.rays, o, d)
    }

    pub fn ctx<R>(&self, f: impl FnOnce(&Ctx) -> R) -> R {
        let cast = |o: Vec3, d: Vec3| self.cast(o, d);
        let (aabb, ortho) = (self.aabb(), self.cam.ortho_now());
        f(&Ctx { cam: &self.cam, size: self.size, ortho, cast: &cast, plane: self.plane, aabb })
    }

    pub fn aabb(&self) -> Option<Box3> {
        self.boxes.iter().copied().reduce(|(a, b), (lo, hi)| (a.min(lo), b.max(hi)))
    }

    pub fn pixel(&self, p: Vec3) -> Option<Vec2> {
        self.cam.pixel(p, self.size)
    }

    pub fn near(&self) -> f32 {
        clip::planes(&self.cam, self.size.x / self.size.y, false).0
    }

    /// Viewport::zoom_by for a wheel of `px` pixels at `at`, positive in, and the anchor when it started a channel.
    pub fn wheel(&mut self, at: Vec2, px: f32) -> Option<Anchor> {
        let size = self.size;
        let same = |cam: &Camera, a: Vec3| cam.pixel(a, size).is_some_and(|p| (p - at).abs().max_element() < 0.5);
        self.motion.halt_orbit(&self.cam);
        let fresh = self.motion.wants_anchor(&self.cam, |a| same(&self.cam, a));
        let anchor = fresh.then(|| self.ctx(|c| c.zoom_anchor(at)));
        self.motion.wheel_at(&mut self.cam, anchor, zoom_log(px), same);
        anchor
    }

    /// A right drag from `at` by `delta`, moved ten pixels a frame about the pivot taken at the press, then held
    /// still until the view rests, so no flick carries it on.
    pub fn drag(&mut self, at: Vec2, delta: Vec2) {
        let pivot = self.ctx(|c| c.orbit_pivot(at));
        let steps = (delta.length() / 10.0).ceil().max(1.0) as usize;
        for _ in 0..steps {
            self.motion.orbit_about(&self.cam, pivot, delta / steps as f32, self.size.y);
            self.frame();
        }
        self.settle();
    }

    pub fn frame(&mut self) -> bool {
        self.now += Duration::from_secs_f64(1.0 / 60.0);
        if !self.looks {
            return self.motion.step(&mut self.cam, self.now, false);
        }
        let (boxes, rays, plane, size) = (&self.boxes, &self.rays, self.plane, self.size);
        let (clock, cost) = (&self.clock, self.ray_cost);
        let aabb = boxes.iter().copied().reduce(|(a, b), (lo, hi)| (a.min(lo), b.max(hi)));
        let depth_under = |cam: &Camera, at: Vec2| {
            let cast = |o: Vec3, d: Vec3| {
                clock.set(clock.get() + cost);
                cast_boxes(boxes, rays, o, d)
            };
            let ctx = Ctx { cam, size, ortho: cam.ortho_now(), cast: &cast, plane, aabb };
            ctx.depth_under(at)
        };
        let now = || clock.get();
        let look = Look { size, depth_under: &depth_under, budget: RAY_BUDGET, now: &now };
        self.motion.step_looking(&mut self.cam, self.now, false, Some(&look))
    }

    /// Frames until the view rests, then Viewport::tick's rest reseat.
    pub fn settle(&mut self) -> usize {
        let n = (1..=2000).find(|_| !self.frame()).unwrap_or(2000);
        self.rest();
        n
    }

    pub fn rest(&mut self) -> bool {
        if !self.motion.rest_due() {
            return false;
        }
        let depth = self.ctx(|c| c.centre_depth());
        let ball = self.aabb().map(|(lo, hi)| ((lo + hi) * 0.5, (hi - lo).length() * 0.5));
        self.motion.settle(&mut self.cam, depth, ball)
    }
}
