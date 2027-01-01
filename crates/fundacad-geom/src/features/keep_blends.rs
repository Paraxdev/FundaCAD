//! A flat face ringed by fillets or chamfers pushed as a direct edit: the blends come off, the face moves on the
//! sharp body and each blend goes back on at the size it had, so it follows the face undistorted.

use std::collections::{HashMap, HashSet};

use glam::{dvec3, DVec3};
use opencascade::primitives::{Shape, ShapeType, SurfaceType};
use opencascade::topology::AncestorMap;

use super::blend::ops::{self as blend_ops, Built};
use super::solid_ops::{faces_of, surface_type};
use crate::builder::owners::face_key;
use crate::kernel::{self, Kind};
use crate::mesh::edges::SMOOTH_EDGE_DEG;
use crate::select::entity::EdgeEnt;

const ON: f64 = 1e-6;
/// How far apart a chamfer's corners may sit from its sharp edge and still be one distance.
const EVEN: f64 = 1e-5;
/// How far a fillet's tangent line may sit from where its radius and the corner angle put it.
const FITS: f64 = 1e-4;
/// How much nearer the matched sharp edge must be than any other edge running the same way.
const CLEAR: f64 = 1e-4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Made {
    Round,
    Bevel,
}

/// The faces of a body a fillet or chamfer feature made, by face key. Faces put back here are added, so a later
/// face of the same press-pull still knows them.
pub struct Owned {
    made: HashMap<String, Made>,
    /// On a body from a file, the faces modeled here, whose rounds are design geometry.
    modeled: Option<HashSet<String>>,
}

impl Owned {
    pub fn new(made: HashMap<String, Made>, modeled: Option<HashSet<String>>) -> Owned {
        Owned { made, modeled }
    }

    pub fn made(&self, f: &Shape) -> Option<Made> {
        face_key(f).and_then(|k| self.made.get(&k).copied())
    }

    pub fn note(&mut self, key: String, made: Made) {
        self.made.insert(key, made);
    }

    /// No feature here made the fillets of a body from a file, so those running on from `face` are known by shape.
    pub fn read_rounds(&mut self, part: &Shape, face: &Shape) {
        let Some(modeled) = &self.modeled else { return };
        let faces = part.ancestor_map(ShapeType::Edge, ShapeType::Face);
        let mut run = vec![face.clone()];
        let mut at = 0;
        while let Some(f) = run.get(at).cloned() {
            for other in kernel::subshapes(&f, Kind::Edge).iter().flat_map(|e| faces.ancestors(e)) {
                if run.iter().any(|r| r.is_same(&other)) {
                    continue;
                }
                let Some(key) = face_key(&other).filter(|k| !modeled.contains(k)) else { continue };
                if self.made.contains_key(&key) || is_round(&faces, &other) {
                    self.made.entry(key).or_insert(Made::Round);
                    run.push(other);
                }
            }
            at += 1;
        }
    }
}

/// How far a fillet turns at most, in degrees. The round end of a slot turns 180.
const TURN: f64 = 150.0;

/// Whether `f` rounds a corner: it leaves two faces smoothly, turning from one to the other, or is the ball where
/// such rounds meet.
fn is_round(faces: &AncestorMap, f: &Shape) -> bool {
    let ball = match surface_type(f) {
        Some(SurfaceType::Cylinder | SurfaceType::Torus) => false,
        Some(SurfaceType::Sphere) => true,
        _ => return false,
    };
    let normal = |f: &Shape, p: DVec3| f.as_face().map(|f| f.normal_at(p).normalize_or_zero());
    let mut smooth: Vec<DVec3> = Vec::new();
    for edge in kernel::subshapes(f, Kind::Edge) {
        let Some(other) = faces.ancestors(&edge).into_iter().find(|o| !o.is_same(f)) else { continue };
        let Some(p) = EdgeEnt::new(edge).ok().map(|e| e.mid) else { continue };
        let (Some(a), Some(b)) = (normal(f, p), normal(&other, p)) else { continue };
        if a.dot(b).abs() > SMOOTH_EDGE_DEG.to_radians().cos() {
            smooth.push(a);
        } else if ball {
            return false;
        }
    }
    let turns = |a: &DVec3, b: &DVec3| (1.0..TURN).contains(&a.dot(*b).clamp(-1.0, 1.0).acos().to_degrees());
    smooth.iter().enumerate().any(|(i, a)| smooth[..i].iter().any(|b| turns(a, b)))
}

#[derive(Clone, Copy)]
enum Size {
    Round(f64),
    Bevel(f64),
}

impl Size {
    fn made(self) -> Made {
        match self {
            Size::Round(_) => Made::Round,
            Size::Bevel(_) => Made::Bevel,
        }
    }

    fn value(self) -> f64 {
        match self {
            Size::Round(v) | Size::Bevel(v) => v,
        }
    }
}

struct Blend {
    face: Shape,
    made: Made,
    /// The edge it shares with the pushed face.
    seam: EdgeEnt,
}

fn point(v: &Shape) -> Option<DVec3> {
    kernel::bbox(v).map(|b| dvec3(b[0], b[1], b[2]))
}

fn dist(s: &Shape, p: DVec3) -> f64 {
    kernel::distance_to_point(s, p.to_array()).unwrap_or(f64::INFINITY)
}

/// The neighbours of `face` a fillet or chamfer feature made, fillets running smoothly into it. None when one of
/// them cannot be read.
fn ring(part: &Shape, face: &Shape, owned: &Owned) -> Option<Vec<Blend>> {
    let edges = part.ancestor_map(ShapeType::Edge, ShapeType::Face);
    let mut out: Vec<Blend> = Vec::new();
    for edge in kernel::subshapes(face, Kind::Edge) {
        for other in edges.ancestors(&edge) {
            if other.is_same(face) || out.iter().any(|b| b.face.is_same(&other)) {
                continue;
            }
            let flat = surface_type(&other) == Some(SurfaceType::Plane);
            // dihedral_deg ignores face orientation, so a smooth edge reads 0 or 180.
            let smooth = || blend_ops::dihedral_deg(part, &edge).is_some_and(|a| a.min(180.0 - a) < SMOOTH_EDGE_DEG);
            // A chamfer trimming a fillet takes the fillet face over.
            let made = match owned.made(&other) {
                Some(Made::Bevel) if flat => Made::Bevel,
                Some(_) if !flat && smooth() => Made::Round,
                _ => continue,
            };
            let seam = EdgeEnt::new(edge.clone()).ok()?;
            out.push(Blend { face: other, made, seam });
        }
    }
    Some(out)
}

/// The flat face of `shape` through `p` facing `n`.
fn face_at(shape: &Shape, p: DVec3, n: DVec3) -> Option<Shape> {
    faces_of(shape).into_iter().find(|f| {
        surface_type(f) == Some(SurfaceType::Plane)
            && dist(f, p) < ON
            && kernel::face_normal_mid(f).is_some_and(|m| DVec3::from_array(m).dot(n) > 0.999)
    })
}

/// Whether `e` runs the way `seam` does: parallel lines, or circles about one centre.
fn runs_with(e: &EdgeEnt, seam: &EdgeEnt) -> bool {
    if e.curve_name() != seam.curve_name() {
        return false;
    }
    match (e.centre(), seam.centre()) {
        (Some(a), Some(b)) => a.distance(b) < FITS,
        (None, None) => e.dir().dot(seam.dir()).abs() > 1.0 - 1e-9,
        _ => false,
    }
}

/// The edge of `face` a blend along `seam` through `p` was cut from: running with `seam` and clearly the nearest
/// such, with its distance from `p`.
fn sharp_edge(face: &Shape, p: DVec3, seam: &EdgeEnt) -> Option<(Shape, f64)> {
    let mut near: Vec<(Shape, f64)> = kernel::subshapes(face, Kind::Edge)
        .into_iter()
        .filter(|e| EdgeEnt::new(e.clone()).is_ok_and(|e| runs_with(&e, seam)))
        .map(|e| {
            let d = dist(&e, p);
            (e, d)
        })
        .collect();
    near.sort_by(|a, b| a.1.total_cmp(&b.1));
    let first = near.first()?;
    near.get(1).is_none_or(|second| second.1 - first.1 > CLEAR).then(|| first.clone())
}

/// The angle the surface turns through across `edge`, from the outward normals of `top` and the other face of
/// `edge` in `shape`.
fn turn(shape: &Shape, top: &Shape, edge: &Shape, at: DVec3) -> Option<f64> {
    let faces = shape.ancestor_map(ShapeType::Edge, ShapeType::Face);
    let wall = faces.ancestors(edge).into_iter().find(|f| !f.is_same(top))?;
    let a = top.as_face()?.normal_at(at).normalize_or_zero();
    let b = wall.as_face()?.normal_at(at).normalize_or_zero();
    Some(a.dot(b).clamp(-1.0, 1.0).acos())
}

/// A blend's size: a fillet's radius, or a chamfer's distance when it is the same on both walls. `reach` is how far
/// its seam sits from the sharp `edge` of `top` in `sharp`, checked against the size so a wrong edge shows.
fn size_of(sharp: &Shape, top: &Shape, edge: &Shape, b: &Blend, reach: f64) -> Option<Size> {
    if !(reach > ON) {
        return None;
    }
    if b.made == Made::Bevel {
        let corners: Vec<f64> =
            kernel::subshapes(&b.face, Kind::Vertex).iter().filter_map(point).map(|p| dist(edge, p)).collect();
        return corners.iter().all(|c| (c - reach).abs() < EVEN).then_some(Size::Bevel(reach));
    }
    let half = turn(sharp, top, edge, EdgeEnt::new(edge.clone()).ok()?.mid)? / 2.0;
    if half < 1e-3 {
        return None;
    }
    let r = b.face.as_face().and_then(|f| f.cylinder_radius()).unwrap_or(reach / half.tan());
    ((r * half.tan() - reach).abs() < FITS).then_some(Size::Round(r))
}

/// The fillets or chamfers (`made`) of `blends` put back on the sharp edges of the face through `inside` facing
/// `n`, each found from its seam's moved middle, with the middles of the edges blended.
fn put_back(
    shape: &Shape,
    inside: DVec3,
    n: DVec3,
    blends: &[(DVec3, &EdgeEnt, Size)],
    made: Made,
) -> Option<(Shape, Vec<DVec3>)> {
    let mine: Vec<_> = blends.iter().filter(|(_, _, s)| s.made() == made).collect();
    if mine.is_empty() {
        return Some((shape.clone(), Vec::new()));
    }
    let top = face_at(shape, inside, n)?;
    let edges: Vec<Shape> =
        mine.iter().map(|(p, seam, _)| sharp_edge(&top, *p, seam).map(|e| e.0)).collect::<Option<_>>()?;
    if edges.iter().enumerate().any(|(i, e)| edges[..i].iter().any(|o| o.is_same(e))) {
        return None;
    }
    let mids: Vec<DVec3> = edges.iter().map(|e| EdgeEnt::new(e.clone()).ok().map(|e| e.mid)).collect::<Option<_>>()?;
    let sizes: Vec<f64> = mine.iter().map(|(_, _, s)| s.value()).collect();
    let built = match made {
        Made::Round => blend_ops::fillet(shape, &edges, &sizes),
        Made::Bevel => blend_ops::chamfer(shape, &edges, &sizes, &sizes),
    };
    match built.ok()? {
        (out, Built::Done) => Some((out, mids)),
        _ => None,
    }
}

/// The face of `shape` nearest `p` of the kind `made` leaves.
fn made_face(shape: &Shape, p: DVec3, made: Made) -> Option<Shape> {
    faces_of(shape)
        .into_iter()
        .filter(|f| (surface_type(f) == Some(SurfaceType::Plane)) == (made == Made::Bevel))
        .min_by(|a, b| dist(a, p).total_cmp(&dist(b, p)))
}

fn remove(part: &Shape, faces: &[Shape]) -> Option<Shape> {
    let faces: Vec<_> = faces.iter().filter_map(Shape::as_face).collect();
    let refs: Vec<_> = faces.iter().collect();
    let out = part.remove_features(&refs, true, &crate::cancel::progress().start()).ok()?.shape;
    (out.is_valid().unwrap_or(false) && kernel::count(&out, Kind::Solid) == 1).then_some(out)
}

/// `part` with the flat `face` pushed `d` along its normal by `push`, the fillets and chamfers around it carried
/// along at their size and noted in `owned`. None when nothing blends the face, or the blends cannot be read, taken
/// off, pushed or put back, so the caller pushes the face as it would without them.
pub fn push(
    part: &Shape,
    face: &Shape,
    n: DVec3,
    inside: DVec3,
    d: f64,
    owned: &mut Owned,
    push: impl Fn(&Shape, &Shape) -> Option<Shape>,
) -> Option<Shape> {
    let ring = ring(part, face, owned)?;
    // Defeaturing fillets and chamfers together leaves a wrong body, so a mixed ring is pushed as without them.
    if ring.is_empty() || ring.iter().any(|b| b.made != ring[0].made) {
        return None;
    }
    let sharp = remove(part, &ring.iter().map(|b| b.face.clone()).collect::<Vec<_>>())?;
    let top = face_at(&sharp, inside, n)?;
    let mut sized = Vec::with_capacity(ring.len());
    let mut used: Vec<Shape> = Vec::new();
    for b in &ring {
        let (edge, reach) = sharp_edge(&top, b.seam.mid, &b.seam)?;
        if used.iter().any(|u| u.is_same(&edge)) {
            return None;
        }
        sized.push((b.seam.mid + n * d, &b.seam, size_of(&sharp, &top, &edge, b, reach)?));
        used.push(edge);
    }
    let pushed = push(&sharp, &top)?;
    let moved = inside + n * d;
    let (out, rounds) = put_back(&pushed, moved, n, &sized, Made::Round)?;
    let (out, bevels) = put_back(&out, moved, n, &sized, Made::Bevel)?;
    if !out.is_valid().unwrap_or(false) || kernel::count(&out, Kind::Solid) != 1 {
        return None;
    }
    let made = rounds.iter().map(|p| (*p, Made::Round)).chain(bevels.iter().map(|p| (*p, Made::Bevel)));
    for (p, m) in made {
        if let Some(k) = made_face(&out, p, m).and_then(|f| face_key(&f)) {
            owned.note(k, m);
        }
    }
    Some(out)
}
