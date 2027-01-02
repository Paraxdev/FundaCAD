//! A surface over one picked loop: flat where the loop is, bent to meet every edge where it is not. Its source stays
//! in the document unchanged, unless the patch joins the open body it closes.

use fundacad_core::schema::{FillSurface, OneOrMany, Selector};
use glam::DVec3;
use opencascade::primitives::{Shape, ShapeType};
use opencascade::sewing::{Sewing, SewingOptions};
use opencascade::topology::AncestorMap;
use serde_json::json;

use super::press_pull::solid_from_shell;
use crate::builder::{Ctx, FResult, Fail};
use crate::kernel::{self, Kind};
use crate::select::{group_by_body, Resolver};

const PERIMETER: &str = "Surface Patch: select one closed loop without gaps or branches.";
const CROSSES: &str = "Surface Patch: select a loop that does not cross itself.";
const PICKS: &str = "Surface Patch: reselect the boundary edges on one body, picking each edge once.";
const STRAY: &str = "Surface Patch: an edge with its own way to meet the face beside it is not part of the loop.";
const TWICE: &str = "Surface Patch: an edge can meet the face beside it in one way only, it is picked for two.";
const NO_FACE: &str = "Surface Patch: an edge of the loop has no face beside it, set it to touch.";
const NO_FILL: &str =
    "Surface Patch: no surface meets every edge of this loop that way. Try touch or tangent, or fewer edges at once.";
const NOT_OPEN: &str = "Surface Patch: joining needs the rim of an open surface, an edge of this loop already has a face on both sides. Turn off Join.";
const NOT_JOINED: &str = "Surface Patch: the patch could not be joined to the body. Turn off Join to keep it apart.";

/// The furthest a patch may stay off its loop, in mm, and off the slope beside it, in radians.
const GAP: f64 = 0.02;
const SLOPE: f64 = 0.01;
/// The largest miss in bend a curvature edge may have, as a part of the bend it meets.
const BEND: f64 = 0.05;
/// How long the kernel may look for a surface, a dozen curvature edges take most of a minute.
const SLOW: std::time::Duration = std::time::Duration::from_secs(300);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Meet {
    Touch,
    Tangent,
    Curvature,
}

impl Meet {
    fn read(word: Option<&str>) -> FResult<Meet> {
        match word {
            None | Some("touch") => Ok(Meet::Touch),
            Some("tangent") => Ok(Meet::Tangent),
            Some("curvature") => Ok(Meet::Curvature),
            Some(other) => Err(Fail::msg(format!(
                "Surface Patch: \"{other}\" is no way to meet a face, use touch, tangent or curvature."
            ))),
        }
    }
}

pub fn handle(ctx: &mut Ctx, f: &FillSurface) -> FResult {
    let groups = group_by_body(ctx, &f.edges, "Surface Patch")?;
    let [(body, _)] = groups.as_slice() else {
        return Err(Fail::msg(PICKS));
    };
    let body = *body;
    let edges = picked(ctx, &f.id, body, &f.edges)?;
    let every = Meet::read(f.continuity.as_deref())?;
    let mut own: Vec<Option<Meet>> = vec![None; edges.len()];
    let others = [(&f.touch, Meet::Touch), (&f.tangent, Meet::Tangent), (&f.curvature, Meet::Curvature)];
    for (list, meet) in others {
        let Some(list) = list.as_ref().filter(|l| !l.as_slice().is_empty()) else { continue };
        if list.as_slice().iter().any(|s| s.body().is_some_and(|b| b != ctx.bodies[body].id)) {
            return Err(Fail::msg(STRAY));
        }
        for edge in picked(ctx, &f.id, body, list)? {
            let i = edges.iter().position(|e| e.is_same(&edge)).ok_or_else(|| Fail::msg(STRAY))?;
            if own[i].replace(meet).is_some() {
                return Err(Fail::msg(TWICE));
            }
        }
    }
    let meets: Vec<Meet> = own.into_iter().map(|m| m.unwrap_or(every)).collect();

    let shape = ctx.bodies[body].shape().clone();
    let beside = shape.ancestor_map(ShapeType::Edge, ShapeType::Face);
    let join = f.join == Some(true);
    if join && edges.iter().any(|e| beside.ancestors(e).len() != 1) {
        return Err(Fail::msg(NOT_OPEN));
    }
    let boundary = Boundary::new(&edges)?;
    let flat = meets.iter().all(|m| *m == Meet::Touch).then(|| flat(&boundary, edges.len()));
    let (face, name) = match flat {
        Some(Ok(face)) => (face, "Planar Patch"),
        Some(Err(e)) if boundary.in_one_plane() => return Err(e),
        _ => (bent(ctx, &f.id, body, &edges, &meets, &beside)?, "Surface Patch"),
    };
    if !join {
        ctx.new_body(face, Some(name.into()), None);
        return Ok(());
    }
    let whole = joined(&shape, &face)?;
    let open = rim(&whole);
    if open > 0 {
        let left = if open == 1 { "1 edge is".to_owned() } else { format!("{open} edges are") };
        ctx.advise(&f.id, "patchStaysOpen", format!("the body is still an open surface, {left} left to close"));
    }
    ctx.set_shape(body, whole);
    Ok(())
}

/// The distinct edges `list` names. A lost or ambiguous reference must not quietly turn a different perimeter into
/// a patch.
fn picked(ctx: &mut Ctx, id: &str, body: usize, list: &OneOrMany<Selector>) -> FResult<Vec<Shape>> {
    let asked = list.as_slice().len();
    if list.as_slice().iter().any(|s| s.kind() != Some("edge") || !matches!(s.by(), Some("match" | "nearest"))) {
        return Err(Fail::msg(PICKS));
    }
    let before = ctx.diagnostics.len();
    let edges = Resolver::new(Some(&mut ctx.diagnostics), Some(id)).edge_selectors(ctx.bodies[body].shape(), list)?;
    if edges.len() != asked || ctx.diagnostics[before..].iter().any(|d| d["lossy"] == true) {
        return Err(Fail::msg(PICKS));
    }
    Ok(edges)
}

struct Boundary {
    wire: Shape,
}

impl Boundary {
    fn new(edges: &[Shape]) -> FResult<Boundary> {
        // Connecting edges and building p-curves can change vertex tolerances.
        // Copy together to retain shared vertices, including a full circle's seam.
        let boundary = kernel::copy_topology(&kernel::compound(edges))?;
        let copies = kernel::children(&boundary);
        let mut wires = kernel::wires_from_edges(&copies, 1e-7).map_err(|_| Fail::msg(PERIMETER))?;
        let (Some(wire), true) = (wires.pop(), wires.is_empty()) else {
            return Err(Fail::msg(PERIMETER));
        };
        // A connected closed wire with a repeated junction has fewer vertices
        // than edges. A single closed circle has one of each.
        if !kernel::wire_closed(&wire)
            || kernel::count(&wire, Kind::Edge) != edges.len()
            || kernel::count(&wire, Kind::Vertex) != edges.len()
        {
            return Err(Fail::msg(PERIMETER));
        }
        if crate::cancel::requested() {
            return Err(Fail::msg("cancelled"));
        }
        Ok(Boundary { wire })
    }

    /// Whether a plane holds it, for a loop that crosses itself in its plane is refused, not bent.
    fn in_one_plane(&self) -> bool {
        let points: Vec<[f64; 3]> = kernel::subshapes(&self.wire, Kind::Edge).iter().flat_map(samples).collect();
        let [ox, oy, oz] = points[0];
        let from = |p: &[f64; 3]| DVec3::new(p[0] - ox, p[1] - oy, p[2] - oz);
        let far = |v: Vec<DVec3>| v.into_iter().max_by(|a, b| a.length().total_cmp(&b.length()));
        let Some(u) = far(points.iter().map(from).collect()).and_then(DVec3::try_normalize) else { return true };
        let across = far(points.iter().map(|p| u.cross(from(p))).collect());
        let Some(n) = across.and_then(DVec3::try_normalize) else { return true };
        points.iter().all(|p| from(p).dot(n).abs() < 1e-5)
    }
}

/// Nine places along an edge, both ends among them.
fn samples(edge: &Shape) -> Vec<[f64; 3]> {
    let Some((_, [a, b])) = kernel::edge_eval(edge, 0.0) else { return Vec::new() };
    (0..=8).filter_map(|k| Some(kernel::edge_eval(edge, a + (b - a) * f64::from(k) / 8.0)?.0)).collect()
}

fn flat(boundary: &Boundary, edges: usize) -> FResult<Shape> {
    let face = kernel::face_from_wire(&boundary.wire).map_err(|_| Fail::msg(CROSSES))?;
    if kernel::shape_type(&face) != Some(kernel::ShapeType::Face)
        || kernel::count(&face, Kind::Wire) != 1
        || kernel::count(&face, Kind::Edge) != edges
        || !face.is_valid().unwrap_or(false)
    {
        return Err(Fail::msg(CROSSES));
    }
    let area = face.surface_area();
    if !area.is_finite() || area <= 1e-14 {
        return Err(Fail::msg(CROSSES));
    }
    Ok(face)
}

/// The smooth surface through every edge of the loop, with a note for each edge it cannot meet as asked.
fn bent(ctx: &mut Ctx, id: &str, body: usize, edges: &[Shape], meets: &[Meet], beside: &AncestorMap) -> FResult<Shape> {
    let around = in_order(edges)?;
    let mut faces = Vec::with_capacity(edges.len());
    for &i in &around {
        let face = outside(&beside.ancestors(&edges[i]), &edges[i], edges);
        if face.is_none() && meets[i] != Meet::Touch {
            return Err(Fail::msg(NO_FACE));
        }
        faces.push(face);
    }
    // The faces come along in one copy, so an edge still lies on the face it borders.
    let ordered: Vec<Shape> = around.iter().map(|i| edges[*i].clone()).collect();
    // An edge without a face holds its own place in the row.
    let held: Vec<Shape> = faces.into_iter().zip(&ordered).map(|(f, e)| f.unwrap_or_else(|| e.clone())).collect();
    let copy = kernel::copy_topology(&kernel::compound([&kernel::compound(&ordered), &kernel::compound(&held)]))?;
    let [loop_, held] = kernel::children(&copy).try_into().map_err(|_| Fail::msg(NO_FILL))?;
    let order: Vec<i32> = around.iter().map(|i| meets[*i] as i32).collect();
    let filled = crate::heartbeat::while_running(SLOW, || kernel::fill_loop(&loop_, &held, &order));
    if crate::cancel::requested() {
        return Err(Fail::msg("cancelled"));
    }
    let (face, off) = filled.map_err(|_| Fail::msg(NO_FILL))?;
    let area = face.surface_area();
    let whole = kernel::shape_type(&face) == Some(kernel::ShapeType::Face) && face.is_valid().unwrap_or(false);
    if !whole || !area.is_finite() || area <= 1e-14 || off.iter().any(|o| o[0] > GAP) {
        return Err(Fail::msg(NO_FILL));
    }
    for (&i, [_, slope, bend]) in around.iter().zip(&off) {
        let what = if *slope > SLOPE {
            format!("is off the slope of the face beside it by up to {:.1} degrees", slope.to_degrees())
        } else if *bend > BEND {
            "meets the slope of the face beside it, but not its curvature".to_owned()
        } else {
            continue;
        };
        let at = samples(&edges[i]).get(4).copied().unwrap_or_default();
        let near = at.map(|v| format!("{v:.2}")).join(", ");
        ctx.advise(id, "patchMisses", format!("the patch {what}, at the edge near ({near})"));
        let edge = json!({"kind": "edge", "body": ctx.bodies[body].id, "by": "nearest", "point": at});
        if let Some(said) = ctx.diagnostics.last_mut() {
            said["edge"] = edge;
            if *slope > SLOPE {
                said["slopeOff"] = json!(slope.to_degrees());
            }
        }
    }
    Ok(face)
}

/// The numbers of `edges` one after another around the loop.
fn in_order(edges: &[Shape]) -> FResult<Vec<usize>> {
    let ends: Vec<Vec<Shape>> = edges.iter().map(|e| kernel::subshapes(e, Kind::Vertex)).collect();
    let touch = |a: &[Shape], b: &[Shape]| a.iter().any(|v| b.iter().any(|w| meets_at(v, w)));
    let mut out = vec![0];
    while out.len() < edges.len() {
        let last = &ends[*out.last().unwrap_or(&0)];
        let next = (1..edges.len()).find(|i| !out.contains(i) && touch(last, &ends[*i]));
        out.push(next.ok_or_else(|| Fail::msg(PERIMETER))?);
    }
    Ok(out)
}

fn meets_at(a: &Shape, b: &Shape) -> bool {
    a.is_same(b)
        || kernel::bbox(a).zip(kernel::bbox(b)).is_some_and(|(a, b)| (0..6).all(|i| (a[i] - b[i]).abs() < 1e-5))
}

/// Of the faces at `edge`, the one that lies outside the loop: around a hole that is the face with the hole in it, not
/// one the loop runs around.
fn outside(faces: &[Shape], edge: &Shape, edges: &[Shape]) -> Option<Shape> {
    let on = |shape: &Shape| kernel::subshapes(shape, Kind::Edge);
    let of_loop = |e: &Shape| edges.iter().any(|l| l.is_same(e));
    let rank = |face: &Shape| {
        let outer = kernel::outer_wire(face).map(|w| on(&w)).unwrap_or_default();
        let inside = outer.iter().all(of_loop);
        let hole = !outer.iter().any(|e| e.is_same(edge));
        (!inside, hole, on(face).iter().filter(|e| of_loop(e)).count())
    };
    let mut best: Option<(&Shape, (bool, bool, usize))> = None;
    for face in faces {
        let r = rank(face);
        if best.is_none_or(|(_, b)| r > b) {
            best = Some((face, r));
        }
    }
    best.map(|(f, _)| f.clone())
}

/// How many edges of a surface have a face on one side only. The point a pole closes to is an edge without a length.
fn rim(shape: &Shape) -> usize {
    let beside = shape.ancestor_map(ShapeType::Edge, ShapeType::Face);
    let edges = kernel::subshapes(shape, Kind::Edge);
    edges.iter().filter(|e| beside.ancestors(e).len() == 1 && kernel::length(e) > 1e-7).count()
}

/// The open `body` with `face` in its gap, a solid once nothing is open.
fn joined(body: &Shape, face: &Shape) -> FResult<Shape> {
    let progress = crate::cancel::progress();
    let options = SewingOptions { tolerance: GAP * 1.5, ..SewingOptions::default() };
    let parts = kernel::copy_topology(&kernel::compound([body, face]))?;
    let sewn = Sewing::run(kernel::children(&parts).iter(), options, &progress.start())
        .map_err(|_| Fail::msg(NOT_JOINED))?
        .shape();
    if crate::cancel::requested() {
        return Err(Fail::msg("cancelled"));
    }
    let sewn = kernel::unwrap_compound(&sewn);
    let faces = kernel::count(&sewn, Kind::Face);
    if faces != kernel::count(body, Kind::Face) + 1 {
        return Err(Fail::msg(NOT_JOINED));
    }
    let shells = kernel::subshapes(&sewn, Kind::Shell);
    let [shell] = shells.as_slice() else { return Ok(sewn) };
    if rim(shell) > 0 {
        return Ok(shell.clone());
    }
    let mut solid = solid_from_shell(shell).ok_or_else(|| Fail::msg(NOT_JOINED))?;
    if kernel::inward_solids(&solid) > 0 {
        solid = kernel::turned_outward(&solid)?;
    }
    if !solid.is_valid().unwrap_or(false) {
        return Err(Fail::msg(NOT_JOINED));
    }
    Ok(solid)
}
