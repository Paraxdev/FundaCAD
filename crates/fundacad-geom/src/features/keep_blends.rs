//! A flat face ringed by fillets or chamfers pushed as a direct edit: the blends come off, the face moves on the
//! sharp body and each blend goes back on at the size it had, so it follows the face undistorted.

use glam::{dvec3, DVec3};
use opencascade::primitives::{Shape, ShapeType, SurfaceType};
use opencascade::progress::ProgressRange;

use super::blend::ops::{self as blend_ops, Built};
use super::solid_ops::{faces_of, surface_type};
use crate::builder::FResult;
use crate::kernel::{self, Kind};
use crate::mesh::edges::SMOOTH_EDGE_DEG;
use crate::select::entity::EdgeEnt;

const ON: f64 = 1e-6;
/// How far apart a chamfer's corners may sit from its sharp edge and still be one distance.
const EVEN: f64 = 1e-5;

#[derive(Clone, Copy, PartialEq)]
enum Size {
    Round(f64),
    Bevel(f64),
}

struct Blend {
    face: Shape,
    /// The middle of the edge it shares with the pushed face.
    at: DVec3,
}

fn point(v: &Shape) -> Option<DVec3> {
    kernel::bbox(v).map(|b| dvec3(b[0], b[1], b[2]))
}

fn dist(s: &Shape, p: DVec3) -> f64 {
    kernel::distance_to_point(s, p.to_array()).unwrap_or(f64::INFINITY)
}

/// The neighbours of `face` that blend it: curved ones it runs smoothly into, and flat ones `bevel` names.
fn ring(part: &Shape, face: &Shape, bevel: &dyn Fn(&Shape) -> bool) -> Vec<Blend> {
    let edges = part.ancestor_map(ShapeType::Edge, ShapeType::Face);
    let mut out: Vec<Blend> = Vec::new();
    for edge in kernel::subshapes(face, Kind::Edge) {
        for other in edges.ancestors(&edge) {
            if other.is_same(face) || out.iter().any(|b| b.face.is_same(&other)) {
                continue;
            }
            // dihedral_deg ignores face orientation, so a smooth edge reads 0 or 180.
            let blends = match surface_type(&other) {
                Some(SurfaceType::Plane) => bevel(&other),
                Some(_) => blend_ops::dihedral_deg(part, &edge).is_some_and(|a| a.min(180.0 - a) < SMOOTH_EDGE_DEG),
                None => false,
            };
            let Some(at) = EdgeEnt::new(edge.clone()).ok().map(|e| e.mid) else { continue };
            if blends {
                out.push(Blend { face: other, at });
            }
        }
    }
    out
}

/// The flat face of `shape` through `p` facing `n`.
fn face_at(shape: &Shape, p: DVec3, n: DVec3) -> Option<Shape> {
    faces_of(shape).into_iter().find(|f| {
        surface_type(f) == Some(SurfaceType::Plane)
            && dist(f, p) < ON
            && kernel::face_normal_mid(f).is_some_and(|m| DVec3::from_array(m).dot(n) > 0.999)
    })
}

fn nearest_edge(face: &Shape, p: DVec3) -> Option<Shape> {
    kernel::subshapes(face, Kind::Edge).into_iter().min_by(|a, b| dist(a, p).total_cmp(&dist(b, p)))
}

/// A blend's size, read off the sharp edge `edge` of `sharp` it rounded: the fillet radius that leaves its tangent
/// line where it was, or a chamfer's distance when it is the same on both walls.
fn size_of(sharp: &Shape, edge: &Shape, b: &Blend, bevel: bool) -> Option<Size> {
    let reach = dist(edge, b.at);
    if !(reach > ON) {
        return None;
    }
    if bevel {
        let corners: Vec<f64> =
            kernel::subshapes(&b.face, Kind::Vertex).iter().filter_map(point).map(|p| dist(edge, p)).collect();
        return corners.iter().all(|c| (c - reach).abs() < EVEN).then_some(Size::Bevel(reach));
    }
    let turn = blend_ops::dihedral_deg(sharp, edge)?.to_radians();
    (turn > 1e-3).then(|| Size::Round(reach / (turn / 2.0).tan()))
}

/// The fillets (`round`) or chamfers of `blends` put back on the edges nearest their points, on the face through
/// `inside` facing `n`.
fn put_back(shape: &Shape, inside: DVec3, n: DVec3, blends: &[(DVec3, Size)], round: bool) -> Option<Shape> {
    let mine: Vec<&(DVec3, Size)> = blends.iter().filter(|(_, s)| matches!(s, Size::Round(_)) == round).collect();
    if mine.is_empty() {
        return Some(shape.clone());
    }
    let top = face_at(shape, inside, n)?;
    let edges: Vec<Shape> = mine.iter().map(|(p, _)| nearest_edge(&top, *p)).collect::<Option<_>>()?;
    let sizes: Vec<f64> = mine
        .iter()
        .map(|(_, s)| match s {
            Size::Round(r) | Size::Bevel(r) => *r,
        })
        .collect();
    let built = if round {
        blend_ops::fillet(shape, &edges, &sizes)
    } else {
        blend_ops::chamfer(shape, &edges, &sizes, &sizes)
    };
    match built.ok()? {
        (out, Built::Done) => Some(out),
        _ => None,
    }
}

/// `part` with the flat `face` pushed `d` along its normal by `push`, the fillets and chamfers around it carried
/// along at their size. None when nothing blends the face, or the blends cannot be taken off or put back.
pub fn push(
    part: &Shape,
    face: &Shape,
    n: DVec3,
    inside: DVec3,
    d: f64,
    bevel: &dyn Fn(&Shape) -> bool,
    push: impl Fn(&Shape, &Shape) -> FResult<Shape>,
) -> Option<FResult<Shape>> {
    let ring = ring(part, face, bevel);
    if ring.is_empty() {
        return None;
    }
    let faces: Vec<_> = ring.iter().filter_map(|b| b.face.as_face()).collect();
    let refs: Vec<_> = faces.iter().collect();
    let sharp = part.remove_features(&refs, true, &ProgressRange::detached()).ok()?.shape;
    if !sharp.is_valid().unwrap_or(false) || kernel::count(&sharp, Kind::Solid) != 1 {
        return None;
    }
    let top = face_at(&sharp, inside, n)?;
    let mut sized = Vec::with_capacity(ring.len());
    for b in &ring {
        let edge = nearest_edge(&top, b.at)?;
        let bevel = surface_type(&b.face) == Some(SurfaceType::Plane);
        sized.push((b.at + n * d, size_of(&sharp, &edge, b, bevel)?));
    }
    let pushed = match push(&sharp, &top) {
        Ok(s) => s,
        Err(e) => return Some(Err(e)),
    };
    let moved = inside + n * d;
    let out = put_back(&pushed, moved, n, &sized, true)?;
    let out = put_back(&out, moved, n, &sized, false)?;
    (out.is_valid().unwrap_or(false) && kernel::count(&out, Kind::Solid) == 1).then_some(Ok(out))
}
