//! What a picked edge ends on: the walls whose move changes a straight edge's length, or the round face behind a circle.

#[cfg(test)]
#[path = "edge_ends_tests.rs"]
mod tests;

use glam::{DVec3, Vec3};

use super::edge_sharp::{Sharpness, Surface};
use super::round_face::{self, Round};
use super::scene::SceneBody;

/// A wall this close to running along the edge would have to go far to change its length.
const LEAST_COS: f32 = 0.1;
const FLAT: f32 = 0.999;

/// The flat wall at an end of a straight edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wall {
    pub face: u32,
    pub normal: Vec3,
    /// A point inside the wall.
    pub at: Vec3,
    /// Outward travel of the wall per mm the edge grows, negative where the edge runs into the wall.
    pub cos: f32,
    /// Where the edge's line meets the wall, past the drawn end when a fillet or chamfer sits between them.
    pub corner: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct End {
    pub at: Vec3,
    /// The unit way the end goes when the edge grows.
    pub out: Vec3,
    pub wall: Option<Wall>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circle {
    pub center: Vec3,
    pub axis: Vec3,
    pub radius: f32,
    pub closed: bool,
    /// A point of the edge, on its middle.
    pub spot: Vec3,
    /// The round face behind it with its own radius, a point inside it and its outward normal there.
    pub face: u32,
    pub wall_radius: f32,
    pub at: Vec3,
    pub normal: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Found {
    Line { ends: [End; 2], length: f32 },
    Round(Circle),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Neither straight nor a circle.
    Freeform,
    /// A seam, or an edge no two faces of the mesh meet at.
    Seam,
    /// No end sits on a flat wall that can move it.
    Ends,
}

impl Found {
    /// The size the box shows, a straight edge's length, a circle's diameter or an arc's radius.
    pub fn size(&self) -> f32 {
        match self {
            Found::Line { length, .. } => *length,
            Found::Round(c) if c.closed => c.radius * 2.0,
            Found::Round(c) => c.radius,
        }
    }
}

struct Faces<'a> {
    body: &'a SceneBody,
    sharp: &'a Sharpness,
    /// Whether a fillet or chamfer owns the face.
    blend: &'a dyn Fn(u32) -> bool,
}

impl Faces<'_> {
    fn flat(&self, face: u32) -> bool {
        self.sharp.surfaces.get(face as usize) == Some(&Surface::Plane)
    }

    /// The faces that share an edge with `face`.
    fn beside(&self, face: u32) -> Vec<u32> {
        let mut out = Vec::new();
        for m in self.sharp.meets.iter().flatten() {
            let other = match m.faces {
                (a, b) if a == face => b,
                (a, b) if b == face => a,
                _ => continue,
            };
            if !out.contains(&other) {
                out.push(other);
            }
        }
        out
    }

    /// The faces with a corner of the mesh at `p`.
    fn around(&self, p: Vec3, tol: f32) -> Vec<u32> {
        let mut out = Vec::new();
        for v in self.body.vertices.iter().filter(|v| v.position().distance(p) <= tol) {
            if !out.contains(&v.face) {
                out.push(v.face);
            }
        }
        out
    }

    /// The middle of the largest triangle of `face`, with the normal there.
    fn inside(&self, face: u32) -> Option<(Vec3, Vec3)> {
        let v = |i: &u32| &self.body.vertices[*i as usize];
        let tris = self.body.indices.chunks_exact(3).filter(|t| v(&t[0]).face == face);
        let area = |t: &[u32]| {
            let [a, b, c] = [0, 1, 2].map(|k| v(&t[k]).position());
            (b - a).cross(c - a).length()
        };
        let t = tris.max_by(|a, b| area(a).total_cmp(&area(b)))?;
        let mid = t.iter().map(|i| v(i).position()).sum::<Vec3>() / 3.0;
        Some((mid, t.iter().map(|i| v(i).normal()).sum::<Vec3>().try_normalize()?))
    }

    fn wall(&self, face: u32, end: Vec3, out: Vec3) -> Option<Wall> {
        let (at, normal) = self.inside(face)?;
        let cos = normal.dot(out);
        (cos.abs() >= LEAST_COS).then(|| Wall {
            face,
            normal,
            at,
            cos,
            corner: end + out * ((at - end).dot(normal) / cos),
        })
    }

    fn end(&self, sides: (u32, u32), at: Vec3, out: Vec3, tol: f32) -> End {
        let side = |f: &u32| *f == sides.0 || *f == sides.1;
        let steepest = |faces: &mut dyn Iterator<Item = u32>| {
            faces
                .filter(|f| self.flat(*f))
                .filter_map(|f| self.wall(f, at, out))
                .max_by(|a, b| a.cos.abs().total_cmp(&b.cos.abs()))
        };
        let here: Vec<u32> = self.around(at, tol).into_iter().filter(|f| !side(f)).collect();
        // A fillet or chamfer at the end keeps its size, the wall behind it moves.
        let square = |f: u32| self.inside(f).is_some_and(|(_, n)| n.dot(out).abs() > FLAT);
        let trims = |f: &u32| !self.flat(*f) || ((self.blend)(*f) && self.slants(*f) && !square(*f));
        let mut near = here.iter().copied().filter(|f| !trims(f));
        let wall = steepest(&mut near).or_else(|| {
            let past = here.iter().filter(|f| trims(f)).flat_map(|f| self.beside(*f));
            let mut past = past.filter(|f| !side(f) && !here.contains(f) && !trims(f));
            steepest(&mut past)
        });
        End { at, out, wall }
    }

    /// Whether `face` runs between slanted edges, as a chamfer does.
    fn slants(&self, face: u32) -> bool {
        let meets = self.sharp.meets.iter().flatten().filter(|m| m.faces.0 == face || m.faces.1 == face);
        meets.filter(|m| [90.0, 270.0, 180.0].iter().all(|s| (m.angle - s).abs() > 10.0)).count() >= 2
    }

    fn cylinder(&self, face: u32) -> Option<(DVec3, DVec3, f64, bool)> {
        let of = |v: &&super::scene::Vertex| v.face == face;
        let (points, normals): (Vec<_>, Vec<_>) =
            self.body.vertices.iter().filter(of).map(|v| (v.position().as_dvec3(), v.normal().as_dvec3())).unzip();
        let fit = round_face::fit(&points, &normals)?;
        match fit.round {
            Round::Cylinder { point, axis, radius } => Some((point, axis, radius, fit.solid_inside)),
            Round::Sphere { .. } => None,
        }
    }

    /// The face that gives the circle its size: a cylinder on it, else one a fillet or chamfer joins to it.
    fn round(&self, sides: (u32, u32), mut c: Circle, tol: f32) -> Option<Circle> {
        let coaxial = |face: u32| {
            let (point, axis, radius, convex) = self.cylinder(face)?;
            let (point, axis) = (point.as_vec3(), axis.as_vec3());
            let on_axis = (c.center - point).reject_from_normalized(axis).length() <= tol.max(c.radius * 1e-3);
            (axis.dot(c.axis).abs() > FLAT && on_axis).then_some((face, radius as f32, convex, point, axis))
        };
        let sides = [sides.0, sides.1];
        let curved = || sides.into_iter().filter(|f| !self.flat(*f));
        let own = curved().filter_map(coaxial).find(|(_, r, ..)| (r - c.radius).abs() <= tol.max(r * 1e-3));
        let behind = || {
            let near =
                curved().filter(|f| (self.blend)(*f)).flat_map(|f| self.beside(f)).filter(|f| !sides.contains(f));
            near.filter_map(coaxial).min_by(|a, b| (a.1 - c.radius).abs().total_cmp(&(b.1 - c.radius).abs()))
        };
        let out = (c.spot - c.center).try_normalize()?;
        if let Some((face, radius, convex, point, axis)) = own.or_else(behind) {
            let (inside, n) = self.inside(face)?;
            let hub = point + axis * (inside - point).dot(axis);
            let radial = (inside - hub).try_normalize().unwrap_or(n);
            (c.face, c.wall_radius, c.at) = (face, radius, hub + radial * radius);
            c.normal = if convex { radial } else { -radial };
            return Some(c);
        }
        let face = curved().next()?;
        let on = self.body.vertices.iter().filter(|v| v.face == face);
        let v = on.min_by(|a, b| a.position().distance(c.spot).total_cmp(&b.position().distance(c.spot)))?;
        (c.face, c.wall_radius, c.at, c.normal) = (face, c.radius, c.spot, v.normal());
        (c.normal.dot(out).abs() >= LEAST_COS).then_some(c)
    }
}

/// Reads edge `ei` of `body`.
pub fn read(body: &SceneBody, line: &[Vec3], ei: usize, blend: &dyn Fn(u32) -> bool) -> Result<Found, Why> {
    body.warm_sharpness();
    let sharp = body.sharpness().ok_or(Why::Seam)?;
    let size = body.extent().map_or(1.0, |(lo, hi)| (hi - lo).length());
    let tol = size * 1e-5 + 1e-6;
    let faces = Faces { body, sharp, blend };
    let sides = sharp.meets.get(ei).copied().flatten().map(|m| m.faces).filter(|(a, b)| a != b);
    if let Some(dir) = super::edges::straight(line) {
        let sides = sides.ok_or(Why::Seam)?;
        let (a, b) = (line[0], line[line.len() - 1]);
        let ends = [faces.end(sides, a, -dir, tol), faces.end(sides, b, dir, tol)];
        if ends.iter().all(|e| e.wall.is_none()) {
            return Err(Why::Ends);
        }
        return Ok(Found::Line { ends, length: a.distance(b) });
    }
    let c = circle(line, tol).ok_or(Why::Freeform)?;
    faces.round(sides.ok_or(Why::Seam)?, c, tol).map(Found::Round).ok_or(Why::Freeform)
}

/// The circle every point of `line` lies on, its face not read yet.
pub fn circle(line: &[Vec3], tol: f32) -> Option<Circle> {
    let n = line.len();
    if n < 4 {
        return None;
    }
    let closed = line[0].distance(line[n - 1]) <= tol;
    let (i, j, k) = if closed { (0, n / 3, 2 * n / 3) } else { (0, n / 2, n - 1) };
    let [a, b, c] = [i, j, k].map(|i| line[i].as_dvec3());
    let (ab, ac) = (b - a, c - a);
    let cross = ab.cross(ac);
    let axis = cross.try_normalize()?;
    let center = a
        + (cross.cross(ab) * ac.length_squared() + ac.cross(cross) * ab.length_squared())
            / (2.0 * cross.length_squared());
    let radius = center.distance(a);
    let off = tol.max(radius as f32 * 1e-4) as f64;
    let on = line.iter().all(|p| {
        let v = p.as_dvec3() - center;
        v.dot(axis).abs() <= off && (v.length() - radius).abs() <= off
    });
    on.then_some(Circle {
        center: center.as_vec3(),
        axis: axis.as_vec3(),
        radius: radius as f32,
        closed,
        spot: line[n / 2],
        face: 0,
        wall_radius: radius as f32,
        at: line[n / 2],
        normal: Vec3::ZERO,
    })
}
