//! A flat face moved with every blend around it where the blends do not come off, such as fillets and chamfers
//! together or a body rounded all over: the end of the body they are on is cut off below them and moved whole, and
//! the straight walls under it grow or shrink to meet it.

use glam::DVec3;
use opencascade::primitives::{Shape, ShapeType, SurfaceType};

use super::keep_blends::Owned;
use super::press_pull::inner_point;
use super::solid_ops::{faces_of, surface_type};
use super::split::split_by_plane;
use crate::builder::owners::face_key;
use crate::kernel::{self, BoolKind, Kind};

const ON: f64 = 1e-6;
const SQUARE: f64 = 1e-7;
/// How far below the blends the end is cut off, clear of the lines where they run out.
const BELOW: f64 = 0.02;
const VOLUME: f64 = 1e-6;

/// Points inside the bounds of `f` with their normals.
fn samples(f: &Shape) -> Option<Vec<(DVec3, DVec3)>> {
    let face = f.as_face()?;
    let b = face.uv_bounds().ok()?;
    let steps = [0.1, 0.5, 0.9];
    steps
        .iter()
        .flat_map(|s| steps.map(|t| (b.u_min + s * (b.u_max - b.u_min), b.v_min + t * (b.v_max - b.v_min))))
        .map(|(u, v)| face.point_and_normal(u, v).ok())
        .collect()
}

/// Whether `f` runs straight along `n`, so a longer one is still the same wall.
fn straight(f: &Shape, n: DVec3) -> bool {
    samples(f).is_some_and(|s| s.iter().all(|(_, m)| m.normalize_or_zero().dot(n).abs() < SQUARE))
}

/// `face` and the blends that run on from it, up to the straight walls.
fn run(part: &Shape, face: &Shape, n: DVec3, owned: &Owned) -> Vec<Shape> {
    let faces = part.ancestor_map(ShapeType::Edge, ShapeType::Face);
    let mut run = vec![face.clone()];
    let mut at = 0;
    while let Some(f) = run.get(at).cloned() {
        for other in kernel::subshapes(&f, Kind::Edge).iter().flat_map(|e| faces.ancestors(e)) {
            if owned.made(&other).is_some() && !run.iter().any(|r| r.is_same(&other)) && !straight(&other, n) {
                run.push(other);
            }
        }
        at += 1;
    }
    run
}

fn whole(s: &Shape) -> bool {
    s.is_valid().unwrap_or(false) && kernel::count(s, Kind::Solid) == 1
}

/// `part` with the flat `face`, facing `n` with `inside` on it, moved `d` along `n` together with the end of the body
/// its blends are on. None when no blend rings it, or something else than straight walls would have to follow.
pub fn lift(part: &Shape, face: &Shape, n: DVec3, inside: DVec3, d: f64, owned: &mut Owned) -> Option<Shape> {
    let run = run(part, face, n, owned);
    let reach = |f: &Shape| kernel::axial_extent(f, inside.to_array(), n.to_array());
    let (low, high) = run[1..]
        .iter()
        .map(reach)
        .collect::<Option<Vec<_>>>()?
        .into_iter()
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
    if low > -ON || high > ON {
        return None;
    }
    let cut = inside + n * (low - BELOW);
    let (tops, mut rest) = split_by_plane(part, cut, n, n.any_orthonormal_vector()).ok()?;
    let holds =
        |s: &Shape| faces_of(s).iter().any(|f| kernel::distance_to_point(f, inside.to_array()).is_some_and(|d| d < ON));
    let (end, beside): (Vec<_>, Vec<_>) = tops.into_iter().partition(holds);
    let [end] = end.as_slice() else { return None };
    let is_foot = |f: &Shape| {
        surface_type(f) == Some(SurfaceType::Plane)
            && kernel::face_normal_mid(f).is_some_and(|m| DVec3::from(m).dot(n) < -1.0 + SQUARE)
            && kernel::axial_extent(f, cut.to_array(), n.to_array()).is_some_and(|(lo, hi)| lo.abs().max(hi.abs()) < ON)
    };
    let (feet, sides): (Vec<_>, Vec<_>) = faces_of(end).into_iter().partition(is_foot);
    if feet.is_empty() || rest.is_empty() || sides.iter().filter(|f| !straight(f, n)).count() != run.len() {
        return None;
    }
    rest.extend(beside);
    let filled = feet.iter().map(|f| kernel::prism(f, (n * d).to_array()).ok()).collect::<Option<Vec<_>>>()?;
    let mut body = kernel::compound(&rest);
    if d < 0.0 {
        let walls = kernel::compound(&faces_of(part));
        let bounds = |p: DVec3| kernel::distance_to_point(&walls, p.to_array()).is_some_and(|d| d < ON);
        let mut around = filled.iter().flat_map(faces_of).filter(|f| straight(f, n));
        if !around.all(|f| samples(&f).is_some_and(|s| s.iter().all(|(p, _)| bounds(*p)))) {
            return None;
        }
        body = kernel::boolean_op(&body, &filled.iter().collect::<Vec<_>>(), BoolKind::Cut).ok()?;
    }
    let mut tools = if d > 0.0 { filled } else { Vec::new() };
    tools.push(kernel::translated(end, (n * d).to_array()).ok()?);
    let out =
        kernel::unwrap_compound(&kernel::boolean_op(&body, &tools.iter().collect::<Vec<_>>(), BoolKind::Fuse).ok()?);
    let (before, after) = (kernel::volume(part), kernel::volume(&out));
    let moved = feet.iter().map(kernel::area).sum::<f64>() * d;
    // Growing, it may run into another part of the body and add less than its own section.
    let fits = if d > 0.0 { after > before } else { (after - before - moved).abs() < VOLUME * before };
    if !whole(&out) || !fits {
        return None;
    }
    let faces = faces_of(&out);
    for f in &faces_of(part) {
        let (Some(made), Some(p)) = (owned.made(f), inner_point(f)) else { continue };
        let same = |o: &&Shape| {
            surface_type(o) == surface_type(f)
                && [p, p + n * d].iter().any(|p| kernel::distance_to_point(o, p.to_array()).is_some_and(|d| d < ON))
        };
        if let Some(key) = faces.iter().find(same).and_then(face_key) {
            owned.note(key, made);
        }
    }
    Some(out)
}
