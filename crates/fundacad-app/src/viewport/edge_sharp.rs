//! Which bare edges a drag turns straight into a fillet: sharp, convex and near square, between planes or
//! cylinders, and on no fillet or chamfer face. Read off the mesh, whose split vertices know their face and normal.

#[cfg(test)]
#[path = "edge_sharp_tests.rs"]
mod tests;

use std::collections::{HashMap, HashSet};

use glam::{IVec3, Vec2, Vec3};

/// The material angle an edge's faces may meet at, in degrees: a box edge is 90.
pub const MIN_ANGLE: f32 = 60.0;
pub const MAX_ANGLE: f32 = 120.0;
/// Past a click's jitter, the screen travel before a press on an edge becomes its fillet.
pub const DRAG_PX: f32 = 10.0;
/// Within this many degrees of the edge on screen a drag runs along it, which selects or box selects instead.
const ALONG_DEG: f32 = 45.0;
/// Beyond this a body is an import too big to read on the UI thread, none of its edges drag.
const MAX_TRIANGLES: usize = 400_000;
const TANGENT_DEG: f32 = 8.0;
const SQUARE_DEG: f32 = 10.0;
/// An edge whose screen direction near the press spans less than this is seen end on.
pub const END_ON_PX: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Plane,
    Cylinder,
    Other,
}

/// Where an edge's two faces meet: which faces, and the material angle between them, 90 on a box's outside edge
/// and 270 on an inside corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meet {
    pub faces: (u32, u32),
    pub angle: f32,
}

#[derive(Default)]
pub struct Sharpness {
    pub meets: Vec<Option<Meet>>,
    pub surfaces: Vec<Surface>,
    /// Per face, its sharp edges that are neither square nor tangent, as a chamfer's two sides are.
    oblique: Vec<u32>,
    /// Per face, whether it meets a neighbour tangentially, as a fillet does.
    tangent: Vec<bool>,
}

#[derive(Clone, Copy)]
struct Corner {
    face: u32,
    at: Vec3,
    normal: Vec3,
    /// The middle of a triangle of the face at this corner, a point inside the face off its edge.
    inside: Vec3,
}

/// What the engine sent, as `build` reads it: positions with their normals, or the flat triangle's when none came.
pub fn of_body(body: &fundacad_client::Body, lines: &[Vec<Vec3>]) -> Sharpness {
    let at = |v: u32| Vec3::from_slice(body.positions.get(v as usize * 3..v as usize * 3 + 3).unwrap_or(&[0.0; 3]));
    let given = |v: u32| body.normals.as_ref()?.get(v as usize * 3..v as usize * 3 + 3).map(Vec3::from_slice);
    let tris: Vec<(u32, Tri)> = body
        .indices
        .chunks_exact(3)
        .enumerate()
        .map(|(t, tri)| {
            let flat = (at(tri[1]) - at(tri[0])).cross(at(tri[2]) - at(tri[0])).normalize_or_zero();
            let c = |v: u32| (at(v), given(v).unwrap_or(flat));
            (body.face_ids.get(t).copied().unwrap_or(t as u32), [c(tri[0]), c(tri[1]), c(tri[2])])
        })
        .collect();
    Sharpness::build(&tris, lines, &body.edges.smooth)
}

/// One face of a triangle mesh: the triangles' corners as (position, normal), three per triangle.
pub type Tri = [(Vec3, Vec3); 3];

impl Sharpness {
    /// Reads every edge in `lines` against the mesh `tris`, each with its face. `smooth` lists the edges the engine
    /// marked tangent.
    pub fn build(tris: &[(u32, Tri)], lines: &[Vec<Vec3>], smooth: &[u32]) -> Self {
        if tris.is_empty() || tris.len() > MAX_TRIANGLES {
            return Self::default();
        }
        let faces = tris.iter().map(|(f, _)| *f as usize + 1).max().unwrap_or(0);
        let (lo, hi) = tris
            .iter()
            .flat_map(|(_, t)| t.iter().map(|c| c.0))
            .fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), p| (lo.min(p), hi.max(p)));
        let cell = ((hi - lo).length() * 1e-5).max(1e-9);
        let key = |p: Vec3| (p / cell).round().as_ivec3();
        let mut grid: HashMap<IVec3, Vec<Corner>> = HashMap::new();
        let mut normals: Vec<Vec<(Vec3, Vec3)>> = vec![Vec::new(); faces];
        for (face, t) in tris {
            let inside = (t[0].0 + t[1].0 + t[2].0) / 3.0;
            for &(at, normal) in t {
                let cells = grid.entry(key(at)).or_default();
                if !cells.iter().any(|c| c.face == *face && c.at == at) {
                    cells.push(Corner { face: *face, at, normal, inside });
                }
                normals[*face as usize].push((at, normal));
            }
        }
        let near = |p: Vec3| -> Vec<Corner> {
            let k = key(p);
            let mut out: Vec<Corner> = Vec::new();
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        let Some(cs) = grid.get(&(k + IVec3::new(dx, dy, dz))) else { continue };
                        for c in cs.iter().filter(|c| c.at.distance(p) <= cell * 1.5) {
                            if !out.iter().any(|o| o.face == c.face) {
                                out.push(*c);
                            }
                        }
                    }
                }
            }
            out
        };
        let meets: Vec<Option<Meet>> = lines.iter().map(|line| meet(line, &near)).collect();
        let surfaces = normals.iter().map(|n| surface(n)).collect();
        let smooth: HashSet<u32> = smooth.iter().copied().collect();
        let mut oblique = vec![0; faces];
        let mut tangent = vec![false; faces];
        for (i, m) in meets.iter().enumerate() {
            let Some(m) = m else { continue };
            let (a, b) = (m.faces.0 as usize, m.faces.1 as usize);
            if smooth.contains(&(i as u32)) || (m.angle - 180.0).abs() <= TANGENT_DEG {
                tangent[a] = true;
                tangent[b] = true;
            } else if [90.0, 270.0].iter().all(|s| (m.angle - s).abs() > SQUARE_DEG) {
                oblique[a] += 1;
                oblique[b] += 1;
            }
        }
        Self { meets, surfaces, oblique, tangent }
    }

    /// Whether edge `line` drags into a fillet. `blend_owned` says a face's owner in the history is a fillet or
    /// chamfer, which owns the faces it trims as well as its own.
    pub fn drags(&self, line: usize, smooth: bool, blend_owned: impl Fn(u32) -> bool) -> bool {
        let Some(Some(m)) = self.meets.get(line) else { return false };
        if smooth || !(MIN_ANGLE..=MAX_ANGLE).contains(&m.angle) {
            return false;
        }
        [m.faces.0, m.faces.1].into_iter().all(|f| self.plain(f, blend_owned(f)))
    }

    /// A face that is no fillet or chamfer of its own: a plane, unless a blend owns it and it runs between two
    /// slanted edges as a chamfer does, or a cylinder no blend made, tangent to nothing.
    fn plain(&self, face: u32, blend_owned: bool) -> bool {
        let f = face as usize;
        match self.surfaces.get(f) {
            Some(Surface::Plane) => !(blend_owned && self.oblique[f] >= 2),
            Some(Surface::Cylinder) => !blend_owned && !self.tangent[f],
            _ => false,
        }
    }
}

fn meet(line: &[Vec3], near: &impl Fn(Vec3) -> Vec<Corner>) -> Option<Meet> {
    let (sides, at, t) = if line.len() > 2 {
        let i = line.len() / 2;
        (near(line[i]), line[i], (line[i + 1] - line[i - 1]).try_normalize()?)
    } else {
        let (a, b) = (*line.first()?, *line.last()?);
        let ends = near(b);
        let both: Vec<Corner> = near(a).into_iter().filter(|c| ends.iter().any(|e| e.face == c.face)).collect();
        (both, a, (b - a).try_normalize()?)
    };
    let [a, b] = sides[..] else { return None };
    let into = |c: &Corner| (c.inside - at).reject_from_normalized(t).try_normalize();
    let (da, db) = (into(&a)?, into(&b)?);
    let between = a.normal.dot(b.normal).clamp(-1.0, 1.0).acos().to_degrees();
    let convex = a.normal.dot(db) + b.normal.dot(da) < 0.0;
    let angle = if convex { 180.0 - between } else { 180.0 + between };
    Some(Meet { faces: (a.face.min(b.face), a.face.max(b.face)), angle })
}

/// A plane when every normal agrees, a cylinder when every normal is square to one axis and every point lies one
/// radius along its normal from that axis, so a cone's sliver is not taken for one.
fn surface(corners: &[(Vec3, Vec3)]) -> Surface {
    let Some(&(p0, n0)) = corners.first() else { return Surface::Other };
    let Some(&(p1, n1)) = corners.iter().min_by(|a, b| a.1.dot(n0).total_cmp(&b.1.dot(n0))) else {
        return Surface::Other;
    };
    if n1.dot(n0) > 0.9995 {
        return Surface::Plane;
    }
    let Some(axis) = n0.cross(n1).try_normalize() else { return Surface::Other };
    if corners.iter().any(|(_, n)| n.dot(axis).abs() > 0.005) {
        return Surface::Other;
    }
    let flat = |v: Vec3| v.reject_from_normalized(axis);
    let dn = flat(n0 - n1);
    let radius = flat(p0 - p1).dot(dn) / dn.length_squared();
    let centre = flat(p0 - n0 * radius);
    let tol = radius.abs() * 2e-4 + 1e-5;
    if corners.iter().all(|(p, n)| flat(*p - *n * radius).distance(centre) <= tol) {
        Surface::Cylinder
    } else {
        Surface::Other
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    /// Not far enough yet to tell.
    Wait,
    Blend,
    /// Along the edge, or the edge is seen end on: the press goes on as a select or box select.
    Pass,
}

/// What a press on a dragging edge becomes after `travel` px on screen, `along` the edge's screen direction there.
pub fn intent(travel: Vec2, along: Option<Vec2>) -> Intent {
    let len = travel.length();
    let Some(along) = along.filter(|a| a.length() >= END_ON_PX).and_then(Vec2::try_normalize) else {
        return Intent::Pass;
    };
    if len <= f32::EPSILON {
        return Intent::Wait;
    }
    let off = (travel.dot(along).abs() / len).clamp(0.0, 1.0).acos().to_degrees();
    if len > 2.0 && off < ALONG_DEG {
        Intent::Pass
    } else if len < DRAG_PX {
        Intent::Wait
    } else {
        Intent::Blend
    }
}
