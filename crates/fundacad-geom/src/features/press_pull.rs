//! Moving faces: press/pull and offset face, `_press_pull` and friends of solid_ops.py. The BRepOffset pass
//! runs in process, unlike offset_child.py: the engine is a supervised worker, faces measured to crash are refused
//! first (`guard_offsetable`), and OCCT 7.8.1 refuses the chamfered cylinder rather than crashing. The child's
//! BREP round trip is kept, since it changes which offsets the kernel accepts.

use fundacad_core::schema::{OffsetFace, Operation, PressPull, Selector};
use glam::{dvec3, DVec3};
use opencascade::modify::{OffsetJoin, OffsetOptions};
use opencascade::primitives::{Shape, ShapeType, SurfaceType};
use opencascade::query::PointState;
use opencascade::shape_io::BrepWriteOptions;
use opencascade_sys as ffi;
use serde_json::Value;

use super::axis_push;
use super::blend::ops as blend_ops;
use super::boolean::combine;
use super::extent;
use super::extrude::prisms;
use super::keep_blends;
use super::lift_blends;
use super::regrow;
use super::resize::{self, Bad, Resize};
use super::solid_ops::{faces_of, guard_offsetable, offsettable_curved, resolve_field, surface_type};
use crate::builder::{py_g, Ctx, FResult, Fail};
use crate::kernel::{self, BoolKind, Kind};
use crate::mesh::edges::SMOOTH_EDGE_DEG;
use crate::select::entity::FaceEnt;
use crate::select::Resolver;

const CANT_OFFSET: &str = "can't offset this face by that amount";
const RAN_PAST: &str = "that offset ran past what this surface can hold, try a smaller amount";
const SWEEP_REFUSAL: &str = "can't press/pull this face, it is freeform and wraps around, so there is no one direction to push it in. Try a neighboring face instead.";
const SWEEP_INVALID: &str = "can't press/pull this face, pushed straight out along its normal it leaves no valid solid. Try a smaller distance or a neighboring face instead.";

fn v3(a: [f64; 3]) -> DVec3 {
    dvec3(a[0], a[1], a[2])
}

/// build123d `face.normal_at()`, zero where it raises.
fn normal(face: &Shape) -> DVec3 {
    kernel::face_normal_mid(face).map_or(DVec3::ZERO, v3)
}

/// build123d `face.center()`.
fn centre(face: &Shape) -> DVec3 {
    FaceEnt::new(face.clone()).map_or(DVec3::ZERO, |f| f.centroid())
}

fn valid(s: &Shape) -> bool {
    s.is_valid().unwrap_or(false)
}

fn fused(part: &Shape, tool: &Shape, grow: bool) -> FResult<Shape> {
    let kind = if grow { BoolKind::Fuse } else { BoolKind::Cut };
    Ok(kernel::boolean_op(part, &[tool], kind)?)
}

fn vertices(shape: &Shape) -> Vec<DVec3> {
    kernel::subshapes(shape, Kind::Vertex).iter().filter_map(kernel::bbox).map(|b| dvec3(b[0], b[1], b[2])).collect()
}

/// `_clamp_planar`: an inward push stops at 90% of the body's extent along the normal.
fn clamp_planar(part: &Shape, face: &Shape, d: f64) -> f64 {
    if d >= 0.0 {
        return d;
    }
    let n = normal(face);
    let proj: Vec<f64> = vertices(part).iter().map(|v| v.dot(n)).collect();
    let (Some(hi), Some(lo)) = (proj.iter().copied().reduce(f64::max), proj.iter().copied().reduce(f64::min)) else {
        return d;
    };
    let thickness = hi - lo;
    if thickness > 1e-6 {
        d.max(-0.9 * thickness)
    } else {
        d
    }
}

pub(super) fn solid_from_shell(shell: &Shape) -> Option<Shape> {
    let mut make = ffi::b_rep_builder_api::BRepBuilderAPI_MakeSolid_new(ffi::topo_ds::Shell(shell.raw()));
    make.IsDone().then(|| Shape::from_raw_ref(make.pin_mut().Shape()))
}

enum Refusal {
    Refused,
    Invalid,
}

/// offset_child.py `run`: every face offset in one BRepOffset pass.
fn offset_pass(part: &Shape, faces: &[Shape], dists: &[f64]) -> Result<Shape, Refusal> {
    let progress = crate::cancel::progress();
    let mut bundle = vec![part.clone()];
    bundle.extend(faces.iter().cloned());
    let text = kernel::compound(&bundle)
        .to_brep_text(BrepWriteOptions::default(), &progress.start())
        .map_err(|_| Refusal::Refused)?;
    let read = Shape::from_brep_text(&text, &progress.start()).map_err(|_| Refusal::Refused)?;
    let kids = kernel::children(&read);
    if kids.len() != dists.len() + 1 {
        return Err(Refusal::Refused);
    }
    let (part, faces) = (&kids[0], &kids[1..]);
    let owned = faces_of(part);
    let mut pairs = Vec::with_capacity(faces.len());
    for (f, d) in faces.iter().zip(dists) {
        if !owned.iter().any(|o| o.is_same(f)) {
            return Err(Refusal::Refused);
        }
        pairs.push((f.as_face().ok_or(Refusal::Refused)?, *d));
    }
    let pairs: Vec<_> = pairs.iter().map(|(f, d)| (f, *d)).collect();
    let options = OffsetOptions { tolerance: 1e-4, join: OffsetJoin::Intersection, ..Default::default() };
    let mut out = part.offset_shape(0.0, &pairs, options, &progress.start()).map_err(|_| Refusal::Refused)?;
    if out.shape_type() == ShapeType::Shell {
        out = solid_from_shell(&out).ok_or(Refusal::Refused)?;
    }
    if !valid(&out) {
        return Err(Refusal::Invalid);
    }
    let text = out.to_brep_text(BrepWriteOptions::default(), &progress.start()).map_err(|_| Refusal::Refused)?;
    Shape::from_brep_text(&text, &progress.start()).map_err(|_| Refusal::Refused)
}

/// `_offset_faces`.
fn offset_faces(part: &Shape, pairs: &[(Shape, f64)]) -> FResult<Shape> {
    let pairs: Vec<&(Shape, f64)> = pairs.iter().filter(|(_, d)| d.abs() > 1e-9).collect();
    if pairs.is_empty() {
        return Ok(part.clone());
    }
    let faces: Vec<Shape> = pairs.iter().map(|(f, _)| f.clone()).collect();
    let dists: Vec<f64> = pairs.iter().map(|(_, d)| *d).collect();
    // solid_ops.py waits on its offset child for _OFFSET_TIMEOUT, beating meanwhile.
    crate::heartbeat::while_running(std::time::Duration::from_secs(180), || offset_pass(part, &faces, &dists)).map_err(
        |r| match r {
            Refusal::Invalid => Fail::msg(RAN_PAST),
            Refusal::Refused => Fail::msg(CANT_OFFSET),
        },
    )
}

const CLOSED_IN: &str = "the faces beside this one meet before it gets that far, try a smaller distance";

/// How far a side may lean off a right angle and still be a straight wall, in degrees.
const SQUARE_DEG: f64 = 0.01;

/// The first step of a push, short enough not to reach any other part of the body.
const FIRST_STEP: f64 = 0.05;

fn right_way(part: &Shape, out: &Shape, d: f64) -> bool {
    let (before, after) = (kernel::volume(part), kernel::volume(out));
    valid(out) && after > 0.0 && (after > before) == (d > 0.0)
}

/// The face of `slab` lying `along` from `face`'s plane and facing `dir`.
fn slab_face(slab: &Shape, face: &Shape, dir: DVec3, along: f64) -> Option<Shape> {
    let origin = centre(face);
    faces_of(slab)
        .into_iter()
        .find(|f| normal(f).dot(dir) > 0.999 && ((centre(f) - origin).dot(dir) - along).abs() < 0.5 * along)
}

/// How far around a pushed face the first step keeps the body.
const NEAR_FACE: f64 = 2.0;

/// Offsetting a whole body with this many freeform faces takes half a minute, as long when it fails.
const MANY_FREEFORM: usize = 8;

fn many_freeform(part: &Shape) -> bool {
    let free = |f: &Shape| matches!(surface_type(f), Some(SurfaceType::BezierSurface | SurfaceType::BSplineSurface));
    faces_of(part).into_iter().filter(free).count() >= MANY_FREEFORM
}

/// The body around `face`, and `face` on it. Cutting a body down can change what the kernel makes of the faces
/// beside `face`, so this is only for the bodies too slow to offset whole.
fn near_face(part: &Shape, face: &Shape) -> Option<(Shape, Shape)> {
    let b = kernel::bbox(face)?;
    let around = Shape::box_from_corners(dvec3(b[0], b[1], b[2]) - NEAR_FACE, dvec3(b[3], b[4], b[5]) + NEAR_FACE);
    let piece = kernel::unwrap_compound(&kernel::boolean_op(part, &[&around], BoolKind::Common).ok()?);
    if kernel::count(&piece, Kind::Solid) != 1 || !valid(&piece) {
        return None;
    }
    // Note: by identity only, the face around a narrow groove has the same centre and normal as the pad inside it.
    let same = faces_of(&piece).into_iter().find(|f| f.is_same(face))?;
    Some((piece, same))
}

/// A flat face moved along its normal with each neighbour carried along its own surface to meet it, so a slope
/// stays a slope. Offsetting in the body fails once it hits another part, so only a short first step is offset
/// near the face and its slab is pushed on alone, then merged. None when the face cannot follow its neighbours at all.
fn follow_neighbours(part: &Shape, face: &Shape, d: f64) -> FResult<Option<Shape>> {
    // A round running into the face tangentially has no slope to carry on, so
    // the face sinks or rises inside it as a straight recess or boss.
    let smooth = kernel::subshapes(face, Kind::Edge)
        .iter()
        .any(|e| blend_ops::dihedral_deg(part, e).is_some_and(|a| a < SMOOTH_EDGE_DEG));
    if smooth {
        return Ok(None);
    }
    if let Some((piece, on_piece)) = many_freeform(part).then(|| near_face(part, face)).flatten() {
        // The whole body has the last word on whether a push closes in.
        if let Ok(out) = follow_from(part, face, &piece, &on_piece, d) {
            return Ok(out);
        }
    }
    follow_from(part, face, part, face, d)
}

/// `follow_neighbours` with the first step taken on `base`, which holds `on_base`, the same face as `face`.
fn follow_from(part: &Shape, face: &Shape, base: &Shape, on_base: &Shape, d: f64) -> FResult<Option<Shape>> {
    let step = FIRST_STEP.min(0.5 * d.abs());
    let Ok(stepped) = offset_faces(base, &[(on_base.clone(), step.copysign(d))]) else {
        return Ok(None);
    };
    let slab = if d > 0.0 {
        kernel::boolean_op(&stepped, &[base], BoolKind::Cut)
    } else {
        kernel::boolean_op(base, &[&stepped], BoolKind::Cut)
    };
    let Ok(slab) = slab.map(|s| kernel::unwrap_compound(&s)) else {
        return Ok(None);
    };
    let dir = normal(face) * d.signum();
    let lone = kernel::count(&slab, Kind::Solid) == 1;
    let Some(front) = lone.then(|| slab_face(&slab, face, dir, step)).flatten() else {
        return Ok(None);
    };
    let grown = offset_faces(&slab, &[(front.clone(), d.abs() - step)])
        .ok()
        .filter(|g| kernel::volume(g) > kernel::volume(&slab));
    let grown = match grown.or_else(|| collapsed(&slab, &front, face, dir, d.abs())) {
        Some(g) => g,
        // The kernel cannot carry some sides on, a freeform one say, but sides square to the face never close in.
        None if square_sides(part, face) => return Ok(None),
        None => return Err(Fail::msg(CLOSED_IN)),
    };
    Ok(fused(part, &grown, d > 0.0).ok().filter(|out| right_way(part, out, d)))
}

/// Every neighbour meets the face at a right angle, so a push leaves them as straight walls.
fn square_sides(part: &Shape, face: &Shape) -> bool {
    kernel::subshapes(face, Kind::Edge).iter().all(|e| {
        e.as_edge().is_some_and(|edge| {
            [0.25, 0.5, 0.75].into_iter().all(|t| {
                blend_ops::dihedral_at(part, e, edge.position_at(t)).is_some_and(|a| (a - 90.0).abs() < SQUARE_DEG)
            })
        })
    })
}

/// The slab with its front face gone and its sides carried on until they meet in a ridge or a point: a push past
/// where the sides close in, which goes no further however far it is asked.
fn collapsed(slab: &Shape, front: &Shape, face: &Shape, dir: DVec3, reach: f64) -> Option<Shape> {
    let front = front.as_face()?;
    let out = slab.remove_features(&[&front], true, &crate::cancel::progress().start()).ok()?.shape;
    let closed = kernel::count(&out, Kind::Face) < kernel::count(slab, Kind::Face)
        && valid(&out)
        && kernel::volume(&out) > kernel::volume(slab);
    let (_, far) = kernel::axial_extent(&out, centre(face).to_array(), dir.to_array())?;
    (closed && far <= reach + 1e-6).then_some(out)
}

/// `_thicken_press_pull`: one face grown into a slab and booleaned in.
fn thicken_press_pull(part: &Shape, face: &Shape, d: f64) -> FResult<Shape> {
    let options =
        OffsetOptions { tolerance: 1e-4, join: OffsetJoin::Intersection, thickening: true, ..Default::default() };
    let slab = face
        .offset_thick_solid(d, &[], options, &crate::cancel::progress().start())
        .map_err(|_| Fail::msg(CANT_OFFSET))?;
    // OCCT hands the slab back inside out for one sign, and fusing that erases the body.
    let slab = if kernel::volume(&slab) < 0.0 { slab.reversed() } else { slab };
    let out = fused(part, &slab, d > 0.0)?;
    let (before, after) = (kernel::volume(part), kernel::volume(&out));
    if !valid(&out) || after <= 0.0 || (after > before) != (d > 0.0) {
        return Err(Fail::msg(RAN_PAST));
    }
    Ok(out)
}

/// `_sweep_press_pull`: the face extruded along its centre normal and booleaned.
fn sweep_press_pull(part: &Shape, face: &Shape, d: f64) -> FResult<Shape> {
    let n = normal(face);
    let dir = if d > 0.0 { n } else { -n } * d.abs();
    let prism = kernel::clean(&kernel::prism(face, dir.to_array())?)?;
    let out = fused(part, &prism, d > 0.0)?;
    let refusal = || {
        let wraps = face.as_face().is_some_and(|f| f.wraps());
        Fail::msg(if wraps { SWEEP_REFUSAL } else { SWEEP_INVALID })
    };
    if !valid(&out) {
        return Err(refusal());
    }
    let (before, after) = (kernel::volume(part), kernel::volume(&out));
    if after <= 0.0 || (after > before) != (d > 0.0) {
        return Err(refusal());
    }
    Ok(out)
}

fn built(r: Resize) -> FResult<Shape> {
    match r {
        Resize::Built(out) => Ok(out),
        Resize::Refused(f) => Err(f),
        Resize::Failed => Err(resize::resize_invalid()),
    }
}

fn apart(a: &Shape, b: &Shape) -> bool {
    let (Some(a), Some(b)) = (kernel::coarse_bbox(a), kernel::coarse_bbox(b)) else { return false };
    (0..3).any(|i| a[i + 3] + 1e-6 < b[i] || b[i + 3] + 1e-6 < a[i])
}

/// `resize` run on the one piece of `part` that holds `faces`, since a resize counts solids to tell whether it cut
/// the body apart. A piece that grows into others joins them.
fn in_piece(
    part: &Shape,
    faces: &[Shape],
    grow: bool,
    resize: impl FnOnce(&Shape) -> FResult<Shape>,
) -> FResult<Shape> {
    let mut pieces = kernel::subshapes(part, Kind::Solid);
    let holds = |s: &Shape| {
        let own = faces_of(s);
        faces.iter().all(|f| own.iter().any(|o| o.is_same(f)))
    };
    // Loose faces beside the solids would be lost, such a body is resized whole.
    let whole = pieces.len() < 2 || kernel::count(&kernel::compound(&pieces), Kind::Face) != faces_of(part).len();
    let Some(at) = (!whole).then(|| pieces.iter().position(holds)).flatten() else { return resize(part) };
    let mut out = resize(&pieces[at])?;
    if grow {
        pieces.remove(at);
        let (rest, met): (Vec<_>, Vec<_>) = pieces.into_iter().partition(|p| apart(&out, p));
        pieces = rest;
        if !met.is_empty() {
            out = kernel::boolean_op(&out, &met.iter().collect::<Vec<_>>(), BoolKind::Fuse)?;
            if !valid(&out) {
                return Err(resize::resize_invalid());
            }
        }
        pieces.insert(at.min(pieces.len()), out);
    } else {
        pieces[at] = out;
    }
    Ok(kernel::compound(&pieces.iter().flat_map(|p| kernel::subshapes(p, Kind::Solid)).collect::<Vec<_>>()))
}

/// A cylinder, cone, sphere or torus face resized about its own axis or centre. Where that cannot be built, a face
/// nothing runs smoothly into is offset by the kernel instead, checked the same way.
fn resize_round(part: &Shape, face: &Shape, d: f64, follow: bool) -> FResult<Shape> {
    let r = match resize::resize(part, std::slice::from_ref(face), d, follow) {
        // Adding material never cuts a body apart. A sphere fused with the
        // shell around it comes back as two solids, which is the kernel's doing.
        Resize::Refused(Fail::Value { code: Some("cutsApart"), .. }) if d > 0.0 => Resize::Failed,
        r => r,
    };
    match r {
        Resize::Failed if !resize::has_tangent_neighbour(part, face) => {
            let out = offset_faces(part, &[(face.clone(), d)]).map_err(|_| resize::resize_invalid())?;
            match resize::checked_solid(part, &out, d < 0.0) {
                Ok(out) => Ok(out),
                Err(Bad::Refused(f)) => Err(f),
                Err(Bad::Failed) => Err(resize::resize_invalid()),
            }
        }
        r => built(r),
    }
}

/// The selected faces that make up a whole closed tangent run, such as a slot's four, each run to be resized
/// once, and which of `faces` that leaves nothing to do for: the run's faces, and the faces on the surface of a
/// round face picked before them, which move with it.
fn whole_runs(part: &Shape, faces: &[Shape]) -> (Vec<Vec<Shape>>, Vec<bool>) {
    let n = faces.len();
    let mut taken = vec![false; n];
    let mut runs = Vec::new();
    if n < 2 {
        return (runs, taken);
    }
    for i in 0..n {
        if taken[i] || !offsettable_curved(surface_type(&faces[i])) {
            continue;
        }
        let Some(info) = resize::describe(part, &faces[i]) else { continue };
        let on =
            |p: &DVec3| (0..n).find(|&j| kernel::distance_to_point(&faces[j], p.to_array()).is_some_and(|d| d < 1e-6));
        let hits: Vec<Option<usize>> = info.tangent.run.iter().map(on).collect();
        if info.tangent.faces == 0 {
            hits.into_iter().flatten().filter(|&j| j != i).for_each(|j| taken[j] = true);
            continue;
        }
        let Some(hits) = hits.into_iter().collect::<Option<Vec<usize>>>() else { continue };
        if !info.tangent.closed {
            continue;
        }
        let mut run: Vec<Shape> = Vec::new();
        for j in hits {
            if !run.iter().any(|f| f.is_same(&faces[j])) {
                run.push(faces[j].clone());
            }
        }
        for (k, f) in faces.iter().enumerate() {
            taken[k] |= run.iter().any(|r| r.is_same(f));
        }
        runs.push(run);
    }
    (runs, taken)
}

/// The identity of body `act` while `shape` is still its shape, for what is kept across a drag's rebuilds.
fn identity_of(ctx: &Ctx, act: usize, shape: &Shape) -> Option<(u64, u64)> {
    let b = &ctx.bodies[act];
    b.shape().is_same(shape).then(|| b.identity())
}

/// `_press_pull`. `body` is the identity of the body whose shape `part` is, when it is one.
fn press_pull_shape(
    part: &Shape,
    face: &Shape,
    d: f64,
    clamp: bool,
    taper: f64,
    follow: bool,
    body: Option<(u64, u64)>,
    blends: Option<(&mut keep_blends::Owned, bool)>,
    allow_facets: bool,
) -> FResult<Shape> {
    if d.abs() < 1e-9 {
        return Ok(part.clone());
    }
    let t = surface_type(face);
    if t == Some(SurfaceType::Plane) {
        if faces_of(part).len() > 300 && kernel::area(face) < 1.0 {
            if allow_facets && taper == 0.0 {
                // Extending the planes of the neighboring facets can move the rest of the mesh.
                return in_piece(part, std::slice::from_ref(face), d > 0.0, |piece| {
                    if kernel::count(piece, Kind::Solid) != 1 {
                        return Err(Fail::msg(SWEEP_INVALID));
                    }
                    let out = sweep_press_pull(piece, face, d)?;
                    if kernel::count(&out, Kind::Solid) != 1 {
                        return Err(Fail::msg(SWEEP_INVALID));
                    }
                    Ok(out)
                });
            }
            return Err(Fail::msg(
                "can't press/pull this region, it's a single mesh facet, not a clean face (the imported body is faceted, not prismatic)",
            ));
        }
        let dd = if clamp { clamp_planar(part, face, d) } else { d };
        if dd.abs() < 1e-9 {
            return Ok(part.clone());
        }
        if let (true, Some((owned, lift)), Some(inside)) = (taper == 0.0, blends, inner_point(face)) {
            owned.read_rounds(part, face);
            let sharp = |s: &Shape, f: &Shape| press_pull_shape(s, f, dd, false, 0.0, follow, None, None, false).ok();
            if let Some(out) = keep_blends::push(part, face, normal(face), inside, dd, owned, sharp) {
                return Ok(out);
            }
            if let Some(out) = lift.then(|| lift_blends::lift(part, face, normal(face), inside, dd, owned)).flatten() {
                return Ok(out);
            }
        }
        if taper == 0.0 {
            if let Some(out) = follow_neighbours(part, face, dd)? {
                return Ok(out);
            }
        }
        let prism = prisms(face, dd, false, taper)?;
        return fused(part, &prism, dd > 0.0);
    }
    if offsettable_curved(t) {
        return in_piece(part, std::slice::from_ref(face), d > 0.0, |p| resize_round(p, face, d, follow));
    }
    if let Some(out) = regrow::regrow(part, face, d, body) {
        return out;
    }
    // A wrapping surface of revolution thickens both ways and a BSpline only
    // outward; the inward BSpline case is where OCCT was measured to crash.
    let thickenable = match t {
        Some(SurfaceType::SurfaceOfRevolution) => true,
        Some(SurfaceType::BSplineSurface) => d > 0.0,
        _ => false,
    };
    if thickenable && face.as_face().is_some_and(|f| f.wraps()) {
        if let Ok(out) = thicken_press_pull(part, face, d) {
            return Ok(out);
        }
    }
    sweep_press_pull(part, face, d)
}

/// `_face_prism`: a tapered extrude for a flat face, a straight prism otherwise.
fn face_prism(face: &Shape, d: f64, taper: f64) -> FResult<Shape> {
    if surface_type(face) == Some(SurfaceType::Plane) {
        return prisms(face, d, false, taper);
    }
    let n = centre_normal(face);
    let refuse = || Fail::msg("Press/Pull: this face does not extrude into a valid solid");
    let prism = kernel::prism(face, (n * d).to_array()).map_err(|_| refuse())?;
    if !valid(&prism) {
        return Err(refuse());
    }
    Ok(prism)
}

/// build123d `face.normal_at(face.center())`.
fn centre_normal(face: &Shape) -> DVec3 {
    let c = centre(face);
    face.as_face()
        .and_then(|f| {
            let p = f.project_point(c).ok()??;
            f.point_and_normal(p.u, p.v).ok().map(|(_, n)| n)
        })
        .unwrap_or_else(|| normal(face))
}

fn selector_list(sel: &fundacad_core::schema::OneOrMany<Selector>) -> Vec<Selector> {
    sel.as_slice().to_vec()
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Object(m) => !m.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::String(s) => !s.is_empty(),
        Value::Number(n) => n.as_f64() != Some(0.0),
    }
}

/// The point an up to target passes through, and its normal; a point target
/// has none and is measured along the push.
fn up_to_target(
    ctx: &mut Ctx,
    f: &PressPull,
    act: usize,
    up: Option<&Value>,
) -> FResult<Option<(DVec3, Option<DVec3>)>> {
    if up.is_some() {
        if let Some(sel) = &f.up_to {
            let face = extent::face(ctx, &f.id, "Press/Pull", sel, Some(act))
                .map_err(|_| Fail::msg("Press/Pull: the 'up to' target surface wasn't found"))?;
            let (c, n) = extent::face_plane(&face);
            return Ok(Some((c, Some(n))));
        }
    }
    if let Some(name) = f.up_to_plane.as_deref().filter(|p| !p.is_empty()) {
        let (c, n) = extent::datum_plane(ctx, name)?;
        return Ok(Some((c, Some(n))));
    }
    if let Some(p) = &f.up_to_point {
        return Ok(Some((extent::point(ctx, "Press/Pull", p)?, None)));
    }
    Ok(None)
}

/// `_distance_to_target`, travelling along `dir` from `c`.
fn distance_to_target(c: DVec3, dir: DVec3, point: DVec3, n: Option<DVec3>) -> FResult<f64> {
    let n = n.unwrap_or(dir);
    let denom = dir.dot(n);
    if denom.abs() < 1e-6 {
        return Err(Fail::msg("Press/Pull: the face is parallel to the 'up to' surface, can't reach it"));
    }
    Ok((point - c).dot(n) / denom)
}

pub fn press_pull(ctx: &mut Ctx, f: &PressPull) -> FResult {
    let named = f.body.as_deref().filter(|b| !b.is_empty());
    let act = match named {
        Some(id) => ctx.find_body(id),
        None => Some(ctx.require_active("Press/Pull")?),
    };
    let Some(mut act) = act else {
        return Err(Fail::msg("Press/Pull: the target body no longer exists"));
    };
    ctx.editable(act, "Press/Pull")?;
    let sels = selector_list(&f.face);
    let up = f
        .up_to
        .as_ref()
        .map(serde_json::to_value)
        .transpose()
        .map_err(|_| Fail::Internal("TypeError".into()))?
        .filter(truthy);
    let target = up_to_target(ctx, f, act, up.as_ref())?;
    let reach_offset = ctx.val_or(f.up_to_offset.as_ref(), 0.0)?;
    let dist = ctx.val(&f.distance)?;
    let taper = ctx.val_or(f.taper.as_ref(), 0.0)?;
    if taper != 0.0 && !(-89.0 < taper && taper < 89.0) {
        return Err(Fail::msg(format!("Press/Pull: taper must be between -89 and 89 degrees (got {})", py_g(taper))));
    }
    let taper = if target.is_some() { 0.0 } else { taper };
    let mode = f.mode.as_ref().map(|m| m.as_str()).filter(|m| !m.is_empty()).unwrap_or("auto").to_owned();
    let along_axis = f.direction.as_ref().is_some_and(|d| d.as_str() == "axis");
    let targets: Option<Vec<String>> = f.targets.clone();
    let follow = f.follow_tangent.unwrap_or(true);
    let keep = f.keep_blends.unwrap_or(false);
    let lift = f.lift_blends.unwrap_or(false);
    let mut act_shape = ctx.bodies[act].shape().clone();
    let mut warned = false;
    let mut skip = vec![false; sels.len()];
    if mode == "auto" && target.is_none() && !along_axis && sels.len() > 1 {
        let mut quiet = Resolver::new(None, Some(&f.id));
        let start: Option<Vec<Shape>> = sels
            .iter()
            .map(|sel| {
                quiet
                    .face_selectors(&act_shape, &fundacad_core::schema::OneOrMany::One(sel.clone()))
                    .ok()?
                    .into_iter()
                    .next()
            })
            .collect();
        let (runs, taken) = start.map(|s| whole_runs(&act_shape, &s)).unwrap_or_default();
        if taken.len() == sels.len() {
            skip = taken;
        }
        for run in runs {
            let out = in_piece(&act_shape, &run, dist > 0.0, |p| built(resize::resize(p, &run, dist, follow)))?;
            if !warned && dist < 0.0 && broke_through(&act_shape, &out, &kernel::compound(&run)) {
                warned = true;
                let name = ctx.bodies[act].name.clone();
                ctx.advise(&f.id, "brokeThrough", format!("the offset broke through the outside of {name}"));
            }
            act_shape = out;
            ctx.set_shape(act, act_shape.clone());
        }
    }
    if mode == "auto" && target.is_none() && !along_axis && taper == 0.0 && sels.len() > 1 {
        let mut quiet = Resolver::new(None, Some(&f.id));
        let faces: Vec<Option<Shape>> = sels
            .iter()
            .map(|sel| {
                let one = fundacad_core::schema::OneOrMany::One(sel.clone());
                quiet.face_selectors(&act_shape, &one).ok()?.into_iter().next()
            })
            .collect();
        let body = identity_of(ctx, act, &act_shape);
        if let Some((out, done)) = carry_blend(&act_shape, &faces, &skip, dist, follow, body) {
            act_shape = out?;
            ctx.set_shape(act, act_shape.clone());
            done.into_iter().for_each(|i| skip[i] = true);
        }
    }
    let mut order: Vec<usize> = (0..sels.len()).filter(|&i| !skip[i]).collect();
    if mode == "auto" && order.len() > 1 {
        order = fixed_order(&f.id, &act_shape, &sels, order);
    }
    let kinds: std::collections::HashMap<&str, &str> =
        ctx.timeline.iter().map(|s| (s.id.as_str(), s.kind.as_str())).collect();
    let owners = || ctx.bodies[act].owners.iter().filter_map(|(k, o)| Some((k.clone(), *kinds.get(o.as_str())?)));
    let made = |(k, kind)| match kind {
        "fillet" => Some((k, keep_blends::Made::Round)),
        "chamfer" => Some((k, keep_blends::Made::Bevel)),
        _ => None,
    };
    let imported = owners().any(|(_, kind)| kind == "import");
    let read = f.read_blends.unwrap_or(false) && imported;
    let modeled = |(k, kind)| (!matches!(kind, "import" | "press-pull" | "offset-face" | "joint")).then_some(k);
    let mut owned = keep_blends::Owned::new(
        owners().filter_map(made).collect(),
        read.then(|| owners().filter_map(modeled).collect()),
    );
    let mut moved = false;
    let mut act_id = ctx.bodies[act].id.clone();
    for sel in order.iter().map(|&i| &sels[i]) {
        if mode != "auto" {
            // The face before may have joined the body into another, which is then the last one.
            act = ctx.find_body(&act_id).unwrap_or(ctx.bodies.len() - 1);
            act_id = ctx.bodies[act].id.clone();
            if named.is_some() {
                act_shape = ctx.bodies[act].shape().clone();
            }
        }
        let found = resolve_field(ctx, &f.id, &act_shape, &fundacad_core::schema::OneOrMany::One(sel.clone()))?;
        let Some(src) = found.into_iter().next() else {
            return Err(Fail::msg("no face found to press/pull"));
        };
        let d = match target {
            Some((p, n)) if along_axis => {
                let axis = axis_push::axis_of(&act_shape, &src)?;
                distance_to_target(centre(&src), axis.dir, p, n)?
            }
            Some((p, n)) => distance_to_target(centre(&src), normal(&src), p, n)?,
            None => dist,
        };
        let d = if target.is_some() && reach_offset != 0.0 {
            let toward = if d.abs() >= 1e-9 {
                d.signum()
            } else if dist < 0.0 {
                -1.0
            } else {
                1.0
            };
            let pushed = d + toward * reach_offset;
            if pushed * toward < 1e-9 {
                return Err(Fail::msg("Press/Pull: the 'up to' offset reaches back past the face"));
            }
            pushed
        } else {
            d
        };
        moved |= d.abs() >= 1e-9;
        if mode != "auto" {
            if d.abs() < 1e-9 {
                continue;
            }
            let prism =
                if along_axis { axis_push::axis_prism(&act_shape, &src, d)? } else { face_prism(&src, d, taper)? };
            let op = Operation::from(mode.as_str());
            // The body pushed from is named by the feature, so its eye does not
            // keep the prism off it.
            let mut hidden = ctx.hidden_bodies.clone();
            hidden.remove(&ctx.bodies[act].id);
            combine(ctx, &f.id, prism, Some(&op), targets.as_deref(), Some(hidden), None)?;
            continue;
        }
        let out = if along_axis {
            axis_push::push_along_axis(&act_shape, &src, d)?
        } else {
            press_pull_shape(
                &act_shape,
                &src,
                d,
                false,
                taper,
                follow,
                identity_of(ctx, act, &act_shape),
                keep.then_some((&mut owned, lift)),
                imported && f.allow_facets.unwrap_or(false),
            )?
        };
        let may_break_out = along_axis || surface_type(&src) != Some(SurfaceType::Plane);
        if !warned && d < 0.0 && may_break_out && broke_through(&act_shape, &out, &src) {
            warned = true;
            let name = ctx.bodies[act].name.clone();
            ctx.advise(&f.id, "brokeThrough", format!("the offset broke through the outside of {name}"));
        }
        if target.is_some() && kernel::subshapes(&out, Kind::Solid).is_empty() {
            return Err(Fail::msg(format!("Press/Pull: the push leaves nothing of {}", ctx.bodies[act].name)));
        }
        act_shape = out;
        ctx.set_shape(act, act_shape.clone());
    }
    if target.is_some() && !moved {
        ctx.advise(
            &f.id,
            "upToReached",
            "the face already lies on its 'up to' target, so the push moves nothing".into(),
        );
    }
    Ok(())
}

/// Fillet blends picked with flat walls they meet keep their radii: the sharp corners come back, those walls are
/// pushed once on them, and each corner where its seam walls now meet is rounded again. With it, the picks covered.
fn carry_blend(
    part: &Shape,
    faces: &[Option<Shape>],
    skip: &[bool],
    d: f64,
    follow: bool,
    body: Option<(u64, u64)>,
) -> Option<(FResult<Shape>, Vec<usize>)> {
    let picked = |i: usize| faces[i].as_ref().filter(|_| !skip[i]);
    let mut blends: Vec<(regrow::Blend, Vec<Shape>)> = Vec::new();
    let (mut done, mut walls): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
    for i in 0..faces.len() {
        let Some(face) = picked(i) else { continue };
        if blends.iter().any(|(_, group)| group.iter().any(|g| g.is_same(face))) {
            done.push(i);
            continue;
        }
        let Some(b) = regrow::blend_of(part, face, body) else { continue };
        let met = regrow::walls_met(part, face);
        let mine: Vec<usize> = (0..faces.len())
            .filter(|&j| j != i && picked(j).is_some_and(|w| met.iter().any(|m| m.is_same(w))))
            .collect();
        if mine.is_empty() {
            continue;
        }
        done.push(i);
        walls.extend(mine.into_iter().filter(|j| !walls.contains(j)).collect::<Vec<_>>());
        blends.push((b, regrow::group(part, face)));
    }
    if blends.is_empty() {
        return None;
    }
    let planes: Vec<regrow::Plane> = walls.iter().map(|&j| regrow::plane_of(picked(j)?)).collect::<Option<_>>()?;
    let seams: Vec<[regrow::Plane; 2]> = blends.iter().map(|(b, _)| b.seams()).collect::<Option<_>>()?;
    let pushed = || -> FResult<Shape> {
        let mut out = match &blends[..] {
            [(b, _)] => b.sharp()?,
            _ => regrow::sharp_all(part, &blends.iter().flat_map(|(_, g)| g.iter().cloned()).collect::<Vec<_>>())?,
        };
        let mut seams = seams;
        for &(p, n) in &planes {
            let wall = faces_of(&out)
                .into_iter()
                .filter(|f| regrow::on_plane(f, (p, n)))
                .min_by(|a, b| centre(a).distance(p).total_cmp(&centre(b).distance(p)))
                .ok_or_else(|| Fail::msg("can't find the wall again on the sharp corner"))?;
            out = press_pull_shape(&out, &wall, d, false, 0.0, follow, None, None, false)?;
            for s in seams.iter_mut().flatten().filter(|s| regrow::on_plane(&wall, **s)) {
                s.0 += n * d;
            }
        }
        let carried: Vec<_> = blends.iter().map(|(b, _)| b).zip(seams).collect();
        regrow::carry_all(&out, &carried)
    };
    done.extend(walls);
    Some((pushed(), done))
}

/// The selected faces are pushed one after another and each push changes what the next meets, so the result
/// would follow the pick order. Flat faces go first, then the rest, each in the body's face order.
fn fixed_order(id: &str, part: &Shape, sels: &[Selector], order: Vec<usize>) -> Vec<usize> {
    let mut quiet = Resolver::new(None, Some(id));
    let faces = part.shape_map(ShapeType::Face);
    let mut keyed: Vec<((u8, usize), usize)> = order
        .into_iter()
        .map(|i| {
            let one = fundacad_core::schema::OneOrMany::One(sels[i].clone());
            let face = quiet.face_selectors(part, &one).ok().and_then(|f| f.into_iter().next());
            let key = match face {
                Some(fc) => (u8::from(surface_type(&fc) != Some(SurfaceType::Plane)), faces.index_of(&fc)),
                None => (2, 0),
            };
            (key, i)
        })
        .collect();
    keyed.sort();
    keyed.into_iter().map(|(_, i)| i).collect()
}

/// A point inside the face's trimmed boundary.
pub(super) fn inner_point(face: &Shape) -> Option<DVec3> {
    let f = face.as_face()?;
    let b = f.uv_bounds().ok()?;
    let at = |s: f64, t: f64| (b.u_min + s * (b.u_max - b.u_min), b.v_min + t * (b.v_max - b.v_min));
    let grid = (0..5).flat_map(|i| (0..5).map(move |j| ((f64::from(i) + 0.5) / 5.0, (f64::from(j) + 0.5) / 5.0)));
    std::iter::once((0.5, 0.5)).chain(grid).find_map(|(s, t)| {
        let (u, v) = at(s, t);
        (f.classify_uv(u, v, 1e-7).ok()? == PointState::In)
            .then(|| f.point_and_normal(u, v).ok().map(|(p, _)| p))
            .flatten()
    })
}

/// Whether pushing `pushed` in ate into a face it does not touch: an offset curved face changes size as it moves
/// and can break out through a thin wall. Only the pushed face, its neighbours and new faces may bound the removal.
fn broke_through(before: &Shape, after: &Shape, pushed: &Shape) -> bool {
    const TOL: f64 = 1e-3;
    let Ok(removed) = kernel::boolean_op(before, &[after], BoolKind::Cut) else {
        return false;
    };
    let Some(rb) = kernel::bbox(&removed) else {
        return false;
    };
    let corners = kernel::subshapes(pushed, Kind::Vertex);
    let near = |p: [f64; 3], b: [f64; 6]| (0..3).all(|i| b[i] - TOL <= p[i] && p[i] <= b[i + 3] + TOL);
    let others: Vec<(Shape, [f64; 6])> = faces_of(before)
        .into_iter()
        .filter(|fc| !fc.is_same(pushed))
        .filter(|fc| {
            let vs = kernel::subshapes(fc, Kind::Vertex);
            !vs.iter().any(|v| corners.iter().any(|c| c.is_same(v)))
        })
        .filter_map(|fc| kernel::bbox(&fc).map(|b| (fc, b)))
        .filter(|(_, b)| (0..3).all(|i| b[i] <= rb[i + 3] + TOL && b[i + 3] >= rb[i] - TOL))
        .collect();
    if others.is_empty() {
        return false;
    }
    kernel::subshapes(&removed, Kind::Face).iter().filter_map(inner_point).any(|p| {
        let p = p.to_array();
        others.iter().any(|(fc, b)| near(p, *b) && kernel::distance_to_point(fc, p).is_some_and(|d| d < TOL))
    })
}

pub fn offset_face(ctx: &mut Ctx, f: &OffsetFace) -> FResult {
    let act = super::solid_ops::face_owner(ctx, f.body.as_deref(), Some(&f.faces), "Offset face")?;
    let part = ctx.bodies[act].shape().clone();
    let faces = resolve_field(ctx, &f.id, &part, &f.faces)?;
    if faces.is_empty() {
        return Err(Fail::msg("no face found to offset"));
    }
    guard_offsetable(&part, &faces, "Offset face")?;
    let d = ctx.val(&f.distance)?;
    if d == 0.0 {
        return Err(Fail::msg("Offset face: distance must not be 0"));
    }
    let follow = f.follow_tangent.unwrap_or(true);
    let round = faces.iter().any(|fc| offsettable_curved(surface_type(fc)));
    let sels = f.faces.as_slice();
    let mut skip = vec![false; sels.len()];
    let mut shape = part;
    let mut warned = false;
    if round {
        let mut quiet = Resolver::new(None, Some(&f.id));
        let picked: Vec<Vec<Shape>> = sels
            .iter()
            .map(|sel| {
                quiet.face_selectors(&shape, &fundacad_core::schema::OneOrMany::One(sel.clone())).unwrap_or_default()
            })
            .collect();
        let flat: Vec<Shape> = picked.iter().flatten().cloned().collect();
        let (runs, taken) = whole_runs(&shape, &flat);
        let mut at = 0;
        for (i, p) in picked.iter().enumerate() {
            skip[i] = !p.is_empty() && taken[at..at + p.len()].iter().all(|t| *t);
            at += p.len();
        }
        for run in runs {
            let out = in_piece(&shape, &run, d > 0.0, |p| built(resize::resize(p, &run, d, follow)))?;
            if !warned && d < 0.0 && broke_through(&shape, &out, &kernel::compound(&run)) {
                warned = true;
            }
            shape = out;
        }
    } else {
        let pairs: Vec<(Shape, f64)> = faces.iter().map(|fc| (fc.clone(), clamp_planar(&shape, fc, d))).collect();
        if let Ok(out) = offset_faces(&shape, &pairs) {
            ctx.set_shape(act, out);
            return Ok(());
        }
    }
    // Otherwise face by face, since one BRepOffset pass refuses every face if one fails.
    for (sel, _) in sels.iter().zip(&skip).filter(|(_, s)| !**s) {
        let one = fundacad_core::schema::OneOrMany::One(sel.clone());
        for fc in resolve_field(ctx, &f.id, &shape, &one)? {
            let out = press_pull_shape(&shape, &fc, d, true, 0.0, follow, identity_of(ctx, act, &shape), None, false)?;
            let curved = surface_type(&fc) != Some(SurfaceType::Plane);
            if !warned && d < 0.0 && curved && broke_through(&shape, &out, &fc) {
                warned = true;
            }
            shape = out;
        }
    }
    if warned {
        let name = ctx.bodies[act].name.clone();
        ctx.advise(&f.id, "brokeThrough", format!("the offset broke through the outside of {name}"));
    }
    ctx.set_shape(act, shape);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_step_keeps_only_the_body_around_the_face() {
        let bar = Shape::box_from_corners(dvec3(0.0, 0.0, 0.0), dvec3(100.0, 10.0, 10.0));
        let end = faces_of(&bar).into_iter().find(|f| normal(f).x > 0.9).expect("the far end");
        let (piece, on) = near_face(&bar, &end).expect("a piece around the face");
        assert!((kernel::volume(&piece) - NEAR_FACE * 100.0).abs() < 1e-6);
        assert!(centre(&on).distance(centre(&end)) < 1e-9);
        assert!(!many_freeform(&bar));
    }

    #[test]
    fn a_pad_inside_a_narrow_groove_is_not_taken_for_the_face_around_it() {
        let disc = Shape::cylinder_radius_height(19.0, 10.0);
        let at = dvec3(0.0, 0.0, 9.0);
        let wide = Shape::cylinder(at, 4.0, DVec3::Z, 2.0);
        let narrow = Shape::cylinder(at, 3.0, DVec3::Z, 2.0);
        let ring = kernel::boolean_op(&wide, &[&narrow], BoolKind::Cut).expect("a ring");
        let part = kernel::unwrap_compound(&kernel::boolean_op(&disc, &[&ring], BoolKind::Cut).expect("a groove"));
        let top = |f: &Shape| normal(f).z > 0.9 && (centre(f).z - 10.0).abs() < 1e-6;
        let pad = faces_of(&part)
            .into_iter()
            .filter(top)
            .min_by(|a, b| kernel::bbox(a).map_or(0.0, |x| x[3]).total_cmp(&kernel::bbox(b).map_or(0.0, |x| x[3])))
            .expect("the pad");
        let (_, on) = near_face(&part, &pad).expect("a piece around the pad");
        assert!(on.is_same(&pad));
    }
}
