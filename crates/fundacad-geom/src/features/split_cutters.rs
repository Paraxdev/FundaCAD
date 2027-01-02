//! A split by several cutters at once: planes, the whole surfaces of faces, the skins of other bodies and the curves
//! of sketches run along their normal, and the side of each one a piece lies on.

use fundacad_core::schema::{Split, SplitCutter};
use glam::DVec3;
use opencascade::primitives::{FaceOrientation, Shape};
use opencascade::select_access as sa;

use super::extent::{corners, datum_plane, face, missing, reach};
use super::resize::surface::{inner_point, inner_points, surf, Surf};
use super::resize::whole_surface;
use super::sketch::require;
use super::split::{one_or_compound, split_by_all, vertex_components};
use crate::builder::{Ctx, FResult, Fail};
use crate::kernel::{self, Kind};

const STITCH: f64 = 1e-5;

/// What tells the front of a cutter from its back.
enum Front {
    Plane {
        at: DVec3,
        normal: DVec3,
    },
    /// The way its faces look, or the other way when `flipped`.
    Skin {
        faces: Vec<Shape>,
        flipped: bool,
    },
    /// The outside of the body.
    Around(Shape),
}

struct Tool {
    shape: Shape,
    front: Front,
}

impl Front {
    fn holds(&self, p: DVec3) -> bool {
        match self {
            Front::Plane { at, normal } => (p - *at).dot(*normal) >= 0.0,
            Front::Skin { faces, flipped } => (facing(faces, p) >= 0.0) != *flipped,
            Front::Around(body) => !within(body, p),
        }
    }
}

/// How far `p` lies in front of the nearest faces of a skin, together where they meet in a corner.
fn facing(skin: &[Shape], p: DVec3) -> f64 {
    let near: Vec<(f64, DVec3, &Shape)> = skin
        .iter()
        .filter_map(|f| sa::distance_to_point(f, p.to_array()).map(|(d, q)| (d, DVec3::from(q), f)))
        .collect();
    let least = near.iter().map(|n| n.0).fold(f64::INFINITY, f64::min);
    near.iter()
        .filter(|n| n.0 <= least + STITCH)
        .filter_map(|(_, q, f)| Some((p - *q).dot(f.as_face()?.normal_at(*q).normalize_or_zero())))
        .sum()
}

fn within(body: &Shape, p: DVec3) -> bool {
    kernel::subshapes(body, Kind::Solid).iter().any(|s| kernel::point_inside(s, p.to_array(), 1e-7))
}

fn faces_of(s: &Shape) -> Vec<Shape> {
    kernel::subshapes(s, Kind::Face)
}

/// The farthest corner of the box around `body` from `p`, with some to spare.
fn wide(body: &Shape, p: DVec3) -> f64 {
    corners(body).map(|c| c.distance(p)).fold(0.0, f64::max) * 1.1 + 1.0
}

/// A square of the plane that `body` cannot reach past.
pub(super) fn plane_across(at: DVec3, normal: DVec3, body: &Shape) -> FResult<Shape> {
    let all: Vec<DVec3> = corners(body).collect();
    let mid = all.iter().sum::<DVec3>() / all.len().max(1) as f64;
    let on = mid - normal * (mid - at).dot(normal);
    let (x, half) = (normal.any_orthonormal_vector(), wide(body, on));
    let y = normal.cross(x);
    let corner = |a: f64, b: f64| (on + (x * a + y * b) * half).to_array();
    Ok(kernel::polygon_face(&[corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)])?)
}

fn plane(at: DVec3, normal: DVec3, body: &Shape) -> FResult<Tool> {
    Ok(Tool { shape: plane_across(at, normal, body)?, front: Front::Plane { at, normal } })
}

fn whole_face(f: &Shape, body: &Shape) -> FResult<Tool> {
    let refused = || Fail::msg("Split: the surface of the picked face cannot be used to cut");
    let (p, n) = inner_point(f).ok_or_else(refused)?;
    let size = wide(body, p);
    let shape = match surf(f) {
        Surf::Plane { .. } => return plane(p, n.normalize_or_zero(), body),
        Surf::Other => sa::untrimmed(f, size),
        _ => whole_surface(f, size),
    }
    .ok_or_else(refused)?;
    let faces = faces_of(&shape);
    let flipped = facing(&faces, p + n.normalize_or_zero() * 1e-3) < 0.0;
    Ok(Tool { shape, front: Front::Skin { faces, flipped } })
}

/// A wall for each run of curves of the sketch. A closed one has its front outside, an open one on the side its curves
/// turn to.
fn walls(edges: &[Shape], origin: DVec3, normal: DVec3, body: &Shape) -> FResult<Vec<Tool>> {
    let high = reach(std::iter::once(body), origin, normal);
    let low = -reach(std::iter::once(body), origin, -normal);
    let spare = (high - low) * 0.1 + 1.0;
    let (from, along) = (normal * (low - spare), normal * (high - low + 2.0 * spare));
    let mut out = Vec::new();
    for wire in kernel::wires_from_edges(edges, STITCH)? {
        let shape = kernel::prism(&kernel::translated(&wire, from.to_array())?, along.to_array())?;
        let faces = faces_of(&shape);
        let flipped = kernel::wire_closed(&wire) && {
            let mid = from + along / 2.0;
            let side = normal.any_orthonormal_vector();
            let all: Vec<DVec3> = corners(&wire).collect();
            let away = all[0] + side * all[0].distance(all[7]) * 2.0;
            facing(&faces, away + mid) < 0.0
        };
        out.push(Tool { shape, front: Front::Skin { faces, flipped } });
    }
    Ok(out)
}

fn tools(ctx: &mut Ctx, fid: &str, cutter: &SplitCutter, target: usize) -> FResult<Vec<Tool>> {
    let body = ctx.bodies[target].shape().clone();
    match cutter {
        SplitCutter::Plane { plane: name } => {
            let (at, normal) = datum_plane(ctx, name)?;
            Ok(vec![plane(at, normal.normalize_or_zero(), &body)?])
        }
        SplitCutter::Face { face: sel } => {
            let f = face(ctx, fid, "Split", sel, Some(target))?;
            Ok(vec![whole_face(&f, &body)?])
        }
        SplitCutter::Body { body: id } => {
            let at = ctx.find_body(id).ok_or_else(|| missing("Split: a body it cuts with no longer exists"))?;
            if at == target {
                return Err(Fail::msg("Split: a body cannot be cut by itself, pick another body to cut with"));
            }
            let by = kernel::copy_topology(ctx.bodies[at].shape())?;
            if kernel::count(&by, Kind::Solid) == 0 {
                return Err(Fail::msg("Split: a body it cuts with is not solid"));
            }
            Ok(vec![Tool { shape: kernel::compound(&faces_of(&by)), front: Front::Around(by) }])
        }
        SplitCutter::Sketch { sketch } => {
            let entry = require(ctx, sketch, "split")?;
            if entry.edges.is_empty() {
                return Err(Fail::msg("Split: a sketch it cuts with has no curves"));
            }
            walls(&entry.edges, entry.plane.origin.into(), DVec3::from(entry.plane.z).normalize_or_zero(), &body)
        }
    }
}

pub(super) fn names(cutters: &[SplitCutter], body: &str) -> bool {
    cutters.iter().any(|c| matches!(c, SplitCutter::Body { body: b } if b == body))
}

/// A point in the material of `piece`.
fn inside(piece: &Shape) -> Option<DVec3> {
    let middle = kernel::center_of_mass(piece).map(DVec3::from).filter(|c| within(piece, *c));
    middle.or_else(|| {
        let step = kernel::extent(piece).unwrap_or(1.0) * 1e-2;
        [1.0, 0.1, 0.01].iter().find_map(|k| {
            faces_of(piece).iter().find_map(|f| {
                let normal_at = |p: DVec3| f.as_face().map(|f| f.normal_at(p).normalize_or_zero());
                inner_points(f, 3).into_iter().find_map(|p| {
                    let p = p - normal_at(p)? * step * *k;
                    within(piece, p).then_some(p)
                })
            })
        })
    })
}

fn dangling(s: &Shape) -> bool {
    faces_of(s).iter().any(|f| f.as_face().is_some_and(|f| f.orientation() == FaceOrientation::Internal))
}

struct Piece {
    shape: Shape,
    front: Vec<bool>,
}

fn cut(body: &Shape, tools: &[Tool]) -> FResult<Vec<Piece>> {
    let lost = || Fail::msg("Split: the kernel could not cut the body this way");
    let parts: Vec<Shape> = split_by_all(body, tools.iter().map(|t| &t.shape))?
        .iter()
        .flat_map(|p| kernel::subshapes(p, Kind::Solid))
        .collect();
    if !dangling(body) && parts.iter().any(dangling) {
        return Err(Fail::msg(
            "Split: a cutter ends inside the body, extend it past the body's sides or to another cutter",
        ));
    }
    let whole = kernel::volume_precise(body).abs();
    let sum: f64 = parts.iter().map(|p| kernel::volume_precise(p).abs()).sum();
    if (sum - whole).abs() > whole * 1e-4 {
        return Err(lost());
    }
    let mut out: Vec<Piece> = Vec::new();
    for part in parts {
        let p = inside(&part).ok_or_else(lost)?;
        // A cutter that ends on another leaves its mark on the far side of it.
        let shape = if tools.len() > 1 { kernel::clean(&part).unwrap_or(part) } else { part };
        out.push(Piece { shape, front: tools.iter().map(|t| t.front.holds(p)).collect() });
    }
    out.sort_by(|a, b| b.front.cmp(&a.front));
    Ok(out)
}

pub(super) fn split(ctx: &mut Ctx, f: &Split, first: Option<(DVec3, DVec3)>, targets: &[usize]) -> FResult {
    let cutters = f.cutters.as_deref().unwrap_or_default();
    let keep = f.keep.as_str();
    let mut missed: Vec<String> = Vec::new();
    let mut done: Vec<(usize, Vec<Shape>)> = Vec::new();
    for &target in targets {
        let body = ctx.bodies[target].shape().clone();
        let mut by: Vec<Tool> = Vec::new();
        if let Some((at, normal)) = first {
            by.push(plane(at, normal, &body)?);
        }
        for c in cutters {
            by.extend(tools(ctx, &f.id, c, target)?);
        }
        let pieces = cut(&body, &by)?;
        // A body of loose parts comes back in as many pieces when nothing cut it.
        if pieces.len() <= kernel::count(&body, Kind::Solid) {
            missed.push(ctx.bodies[target].id.clone());
        }
        if pieces.len() < 2 {
            continue;
        }
        let kept: Vec<&Piece> = pieces
            .iter()
            .filter(|p| match keep {
                "top" => p.front.iter().all(|s| *s),
                "bottom" => p.front.iter().any(|s| !*s),
                _ => true,
            })
            .collect();
        let shapes: Vec<Shape> = kept.iter().map(|p| p.shape.clone()).collect();
        let bodies = if kept.is_empty() {
            return Err(Fail::msg(
                "Split: no piece lies in front of every cutter, keep the pieces behind or all of them",
            ));
        } else if keep != "both" {
            vec![one_or_compound(&shapes)]
        } else if f.group_sides.unwrap_or(false) {
            kept.chunk_by(|a, b| a.front == b.front)
                .flat_map(|side| vertex_components(&side.iter().map(|p| p.shape.clone()).collect::<Vec<_>>()))
                .map(|g| one_or_compound(&g))
                .collect()
        } else {
            shapes
        };
        done.push((target, bodies));
    }
    if done.is_empty() {
        return Err(Fail::msg("Split: the cutters do not go through the body"));
    }
    for (target, bodies) in done {
        let mut bodies = bodies.into_iter();
        if let Some(own) = bodies.next() {
            ctx.set_shape(target, own);
        }
        for b in bodies {
            ctx.new_part(b, "Split".into(), target, false);
        }
    }
    if !missed.is_empty() {
        let bodies = missed.join(", ");
        ctx.advise(&f.id, "splitMissed", format!("the cutters do not go through {bodies}, move them to split there"));
    }
    Ok(())
}
