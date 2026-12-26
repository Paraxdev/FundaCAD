//! Which way an edge's round grows: away from the edge line, between the edge's own two faces, 1:1 with the middle of
//! the round's face. A round that is there already is read the same way, off the spread of its own normals.

#[cfg(test)]
#[path = "crease_tests.rs"]
mod tests;

use glam::{Vec2, Vec3};

use super::pick::Hit;
use super::resolve::closest_on_triangle;
use super::scene::SceneBody;
use super::Viewport;
use crate::edgedrag::{self as ed, Treatment};
use crate::plastic::{Grip, Motion, Shape};

/// Below this part of its length on screen the way into the corner says too little, the rim of the round is dragged.
const SEEN: f64 = 0.5;
/// What a very flat or very sharp corner's rate is held to.
const RATES: [f64; 2] = [0.2, 10.0];

/// The ways into an edge's two faces, square to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Crease {
    into: [Vec3; 2],
}

impl Crease {
    fn new(a: Vec3, b: Vec3) -> Option<Self> {
        let into = [a.try_normalize()?, b.try_normalize()?];
        ((a + b).length_squared() > 0.0 && into[0].dot(into[1]) > -0.996).then_some(Self { into })
    }

    fn middle(&self) -> Vec3 {
        (self.into[0] + self.into[1]).normalize_or_zero()
    }

    /// Half the angle between the faces.
    fn half(&self) -> f64 {
        f64::from(self.into[0].dot(self.into[1]).clamp(-1.0, 1.0)).acos() / 2.0
    }

    /// Of the edge whose round has `normals` all around `axis`, `convex` with the solid inside it.
    pub(super) fn of_round(normals: &[Vec3], axis: Vec3, convex: bool) -> Option<Self> {
        let first = *normals.first()?;
        let far = |from: Vec3| normals.iter().copied().min_by(|a, b| a.dot(from).total_cmp(&b.dot(from)));
        let a = far(first)?;
        let b = far(a)?;
        let [a, b] = [a, b].map(|n| (n - axis * n.dot(axis)).normalize_or_zero());
        let spread = a.dot(b).clamp(-1.0, 1.0).acos();
        if !(0.09..3.05).contains(&spread) {
            return None;
        }
        let corner = (a + b).normalize_or_zero() / (spread / 2.0).cos();
        let side = if convex { 1.0 } else { -1.0 };
        Self::new((a - corner) * side, (b - corner) * side)
    }
}

/// How a handle at an edge reads the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Way {
    /// The way a round grows.
    round: Vec3,
    /// The size a round and a chamfer gain per mm the pointer swipes across the edge.
    rates: [f64; 2],
    /// The radius gained per mm along `round`.
    along: f64,
}

impl Way {
    /// The arrow's own way when it means `positive`.
    pub fn axis(&self, positive: Treatment) -> Vec3 {
        if positive == Treatment::Fillet {
            self.round
        } else {
            -self.round
        }
    }

    /// By the side of the origin, the arrow's own first.
    pub fn rates(&self, positive: Treatment) -> [f64; 2] {
        let [round, chamfer] = self.rates;
        if positive == Treatment::Fillet {
            [round, chamfer]
        } else {
            [chamfer, round]
        }
    }
}

/// The last edge asked for. A round takes its edge out of the mesh, so what was found before holds on for it.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Cache(Option<(Vec3, u64, Option<Crease>)>);

/// The faces on both sides of the edge through `at`, None where none runs or one face runs on through it.
fn crease_in(body: &SceneBody, at: Vec3, along: Option<Vec3>, tol: f32) -> Option<Crease> {
    let mut sides: Vec<(u32, f32, Vec3, Vec3)> = Vec::new();
    for tri in body.indices.chunks_exact(3) {
        let v = [0, 1, 2].map(|k| &body.vertices[tri[k] as usize]);
        let p = v.map(|v| v.position());
        for k in 0..3 {
            let (a, b, c) = (p[k], p[(k + 1) % 3], p[(k + 2) % 3]);
            let Some(dir) = (b - a).try_normalize() else { continue };
            if along.is_some_and(|t| t.dot(dir).abs() < 0.9) {
                continue;
            }
            let off = at.distance(a + dir * (at - a).dot(dir).clamp(0.0, a.distance(b)));
            if off > tol {
                continue;
            }
            let into = (c - a) - dir * (c - a).dot(dir);
            match sides.iter_mut().find(|s| s.0 == v[0].face) {
                Some(s) if off < s.1 => *s = (s.0, off, into, dir),
                Some(_) => {}
                None => sides.push((v[0].face, off, into, dir)),
            }
        }
    }
    sides.sort_by(|a, b| a.1.total_cmp(&b.1));
    let (_, _, first, dir) = *sides.first()?;
    let (_, _, second, _) = *sides[1..].iter().find(|s| s.3.dot(dir).abs() > 0.9)?;
    Crease::new(first, second)
}

/// For an edge already rounded away: a square corner that opens toward the surface nearest to it.
fn crease_to_surface(bodies: &[SceneBody], at: Vec3, along: Vec3, tol: f32) -> Option<Crease> {
    let near = bodies
        .iter()
        .flat_map(|b| b.indices.chunks_exact(3).map(|t| [0, 1, 2].map(|k| b.vertices[t[k] as usize].position())))
        .map(|[a, b, c]| closest_on_triangle(at, a, b, c))
        .min_by(|a, b| a.distance_squared(at).total_cmp(&b.distance_squared(at)))?;
    let way = near - at;
    let way = (way - along * way.dot(along)).try_normalize().filter(|_| near.distance(at) > tol)?;
    let side = along.cross(way);
    Crease::new(way + side, way - side)
}

impl Viewport {
    fn crease_at(&self, at: Vec3, along: Option<Vec3>) -> Option<Crease> {
        let tol = self.radius.max(1e-3) * 1e-3;
        let now = self.scene.revision;
        let known = self.picking.crease.get().0.filter(|(p, ..)| p.distance(at) < tol);
        if let Some((_, revision, crease)) = known {
            if revision == now {
                return crease;
            }
        }
        let holds =
            |b: &&SceneBody| b.reach.is_some_and(|(lo, hi)| at.cmpge(lo - tol).all() && at.cmple(hi + tol).all());
        let found = self
            .scene
            .bodies
            .iter()
            .filter(holds)
            .find_map(|b| crease_in(b, at, along, tol))
            .or(known.and_then(|k| k.2))
            .or_else(|| crease_to_surface(&self.scene.bodies, at, along?, tol));
        self.picking.crease.set(Cache(Some((at, now, found))));
        found
    }

    /// How the handle on the edge through `anchor` reads the pointer from where the eye is now.
    pub(super) fn handle_way(&self, anchor: Vec3, tangent: Option<Vec3>) -> Way {
        match self.crease_at(anchor, tangent) {
            Some(crease) => self.way_of(crease, anchor, tangent),
            None => Way { round: self.handle_across(anchor, tangent), rates: [1.0; 2], along: 1.0 },
        }
    }

    fn way_of(&self, crease: Crease, anchor: Vec3, tangent: Option<Vec3>) -> Way {
        let held = |rate: f64| rate.clamp(RATES[0], RATES[1]);
        let seen = |way: Vec3| self.swiped_part(anchor, tangent, way);
        let (half, middle) = (crease.half(), crease.middle());
        let part = seen(middle);
        if part >= SEEN {
            let round = held(1.0 / (1.0 / half.sin() - 1.0));
            return Way { round: middle, rates: [round / part, held(1.0 / half.cos()) / part], along: round };
        }
        let [a, b] = crease.into.map(|w| (w, seen(w).max(RATES[0])));
        let (way, part) = if b.1 > a.1 { b } else { a };
        let round = held(half.tan());
        Way { round: way, rates: [round / part, 1.0 / part], along: round }
    }

    /// The mm the pointer swipes across the edge for each mm along `way`.
    fn swiped_part(&self, anchor: Vec3, tangent: Option<Vec3>, way: Vec3) -> f64 {
        let Some(o) = self.project(anchor) else { return 1.0 };
        let mm = self.mm_per_px(anchor);
        let along = |v: Vec3| self.project(anchor + v * (mm * 40.0) as f32).map_or(Vec2::ZERO, |p| p - o);
        let to = along(way);
        f64::from(ed::swipe_offset_px(o, tangent.map_or(Vec2::ZERO, along), to, o + to).abs()) / 40.0
    }

    /// A press on the face of a fillet drags it along the way its edge's own handle would, whatever part of the face
    /// was taken.
    pub(super) fn round_pull(&self, hit: Hit, grip: Grip) -> (Hit, Grip) {
        let kind = self.doc().and_then(|d| crate::tools::feature(d, &grip.feature)?.get("type")?.as_str());
        if kind != Some("fillet") || grip.motion != Motion::Radial || grip.press_pull.is_some() {
            return (hit, grip);
        }
        let body = &self.scene.bodies[hit.body];
        let Shape::Round { axis: Some(axis), convex, .. } = super::drag::shape(body, hit.face, hit.normal, hit.point)
        else {
            return (hit, grip);
        };
        let normals: Vec<Vec3> = body.vertices.iter().filter(|v| v.face == hit.face).map(|v| v.normal()).collect();
        let Some(crease) = Crease::of_round(&normals, axis, convex) else { return (hit, grip) };
        let way = self.way_of(crease, hit.point, Some(axis));
        (Hit { normal: way.round, ..hit }, Grip { rate: way.along, ..grip })
    }
}
