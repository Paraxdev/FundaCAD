//! Split a body by a plane and Divide a face by sketch curves, `_do_split` of booleans.py and `_imprint` of
//! solid_ops.py with their builder.py handlers.

use std::collections::HashMap;

use fundacad_core::schema::{Imprint, Separate, Split};
use glam::DVec3;
use opencascade::boolean_op::{BooleanKind, BooleanOp, BooleanOptions};
use opencascade::primitives::{Shape, ShapeType};
use serde_json::{json, Value};

use super::sketch::require;
use super::split_cutters;
use crate::builder::plane::{plane_of, PlaneRef};
use crate::builder::{Ctx, FResult, Fail};
use crate::kernel::{self, Frame, Kind};
use crate::select::Resolver;

fn leaves(shape: &Shape, out: &mut Vec<Shape>) {
    if shape.shape_type() == ShapeType::Compound {
        for c in kernel::children(shape) {
            leaves(&c, out);
        }
    } else {
        out.push(shape.clone());
    }
}

/// The pieces of `shape` the tool's surface parts it into, uncleaned, so two pieces share the face between them.
pub(crate) fn split_by(shape: &Shape, tool: &Shape) -> FResult<Vec<Shape>> {
    raw_boolean(BooleanKind::Split, shape, tool)
}

/// `split_by` with every tool at once, so one may end on another.
pub(super) fn split_by_all<'a>(shape: &'a Shape, tools: impl IntoIterator<Item = &'a Shape>) -> FResult<Vec<Shape>> {
    boolean_parts(BooleanKind::Split, shape, tools)
}

/// What `kind` leaves of `shape`, with no clean and no check of the volume, so an edge can be the shape.
pub(crate) fn raw_boolean(kind: BooleanKind, shape: &Shape, tool: &Shape) -> FResult<Vec<Shape>> {
    boolean_parts(kind, shape, [tool])
}

fn boolean_parts<'a>(
    kind: BooleanKind,
    shape: &'a Shape,
    tools: impl IntoIterator<Item = &'a Shape>,
) -> FResult<Vec<Shape>> {
    let internal = |e: opencascade::Error| Fail::Internal(super::solid_ops::occt_class(&e));
    let op = BooleanOp::run(kind, [shape], tools, BooleanOptions::default(), &crate::cancel::progress().start())
        .map_err(internal)?;
    let mut parts = Vec::new();
    leaves(&op.shape().map_err(internal)?, &mut parts);
    Ok(parts)
}

/// build123d `Shape.split(Plane)`: the pieces on the plane's normal side, and the rest.
pub(crate) fn split_by_plane(
    shape: &Shape,
    origin: DVec3,
    normal: DVec3,
    xdir: DVec3,
) -> FResult<(Vec<Shape>, Vec<Shape>)> {
    let tool = Shape::plane_face(origin, normal, xdir).map_err(|e| Fail::Internal(super::solid_ops::occt_class(&e)))?;
    let parts = split_by(shape, &tool)?;
    let (mut tops, mut bottoms) = (Vec::new(), Vec::new());
    for p in parts {
        let c = kernel::center_of_mass(&p).map_or(DVec3::ZERO, DVec3::from);
        if (c - origin).dot(normal) >= 0.0 {
            tops.push(p);
        } else {
            bottoms.push(p);
        }
    }
    Ok((tops, bottoms))
}

fn v(a: [f64; 3]) -> DVec3 {
    DVec3::from(a)
}

/// `_vertex_components`: solids grouped by shared (rounded) vertices.
pub(super) fn vertex_components(solids: &[Shape]) -> Vec<Vec<Shape>> {
    let n = solids.len();
    if n <= 1 {
        return if n == 1 { vec![solids.to_vec()] } else { Vec::new() };
    }
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    let round3 = |x: f64| (x * 1000.0).round() as i64;
    let mut vmap: Vec<((i64, i64, i64), Vec<usize>)> = Vec::new();
    let mut index: HashMap<(i64, i64, i64), usize> = HashMap::new();
    for (i, s) in solids.iter().enumerate() {
        for vtx in kernel::subshapes(s, Kind::Vertex) {
            let Some(b) = kernel::bbox(&vtx) else {
                continue;
            };
            let key = (round3(b[0]), round3(b[1]), round3(b[2]));
            let slot = *index.entry(key).or_insert_with(|| {
                vmap.push((key, Vec::new()));
                vmap.len() - 1
            });
            vmap[slot].1.push(i);
        }
    }
    for (_, idxs) in &vmap {
        for &j in &idxs[1..] {
            let a = find(&mut parent, idxs[0]);
            let b = find(&mut parent, j);
            parent[a] = b;
        }
    }
    let mut order: Vec<usize> = Vec::new();
    let mut groups: HashMap<usize, Vec<Shape>> = HashMap::new();
    for (i, s) in solids.iter().enumerate() {
        let root = find(&mut parent, i);
        if !groups.contains_key(&root) {
            order.push(root);
        }
        groups.entry(root).or_default().push(s.clone());
    }
    order.into_iter().filter_map(|r| groups.remove(&r)).collect()
}

pub(super) fn one_or_compound(g: &[Shape]) -> Shape {
    if g.len() == 1 {
        g[0].clone()
    } else {
        kernel::compound(g)
    }
}

pub fn split(ctx: &mut Ctx, f: &Split) -> FResult {
    let more = f.cutters.as_deref().unwrap_or_default();
    let plane: Option<Frame> = match f.plane_id.as_deref().filter(|p| !p.is_empty()) {
        Some(id) => Some(plane_of(PlaneRef::Name(id), &ctx.datums)?),
        None => match &f.plane {
            Some(spec) => Some(plane_of(PlaneRef::from(spec), &ctx.datums)?),
            None if f.cutters.is_none() => return Err(Fail::Missing("plane".into())),
            None if more.is_empty() => return Err(Fail::msg("Split needs a plane, face, sketch or body to cut with")),
            None => None,
        },
    };
    let keep = f.keep.as_str().to_owned();
    if !["top", "bottom", "both"].contains(&keep.as_str()) {
        return Err(Fail::msg(format!("unknown split keep mode: {keep}")));
    }
    let targets: Vec<usize> = match f.bodies.as_ref().filter(|b| !b.is_empty()) {
        Some(ids) => ids.iter().filter_map(|b| ctx.find_body(b)).collect(),
        None => match f.body.as_deref().filter(|b| !b.is_empty()) {
            Some(id) => ctx.find_body(id).into_iter().collect(),
            None => ctx.bodies.iter().rposition(|b| !split_cutters::names(more, &b.id)).into_iter().collect(),
        },
    };
    if targets.is_empty() {
        return Err(Fail::msg("Split needs an existing body"));
    }
    for &t in &targets {
        ctx.editable(t, "Split")?;
    }
    let offset = ctx.val_or(f.offset.as_ref(), 0.0)?;
    let plane = plane.map(|p| {
        let normal = v(p.z).normalize_or_zero();
        (v(p.origin) + normal * offset, normal, v(p.x))
    });
    let (origin, normal, xdir) = match plane {
        Some(p) if more.is_empty() => p,
        _ => return split_cutters::split(ctx, f, plane.map(|(o, n, _)| (o, n)), &targets),
    };
    let single = targets.len() == 1;
    let mut missed: Vec<String> = Vec::new();
    for target in targets {
        let (tops, bottoms) = split_by_plane(ctx.bodies[target].shape(), origin, normal, xdir)?;
        if tops.is_empty() || bottoms.is_empty() {
            missed.push(ctx.bodies[target].id.clone());
        }
        let kept: Vec<Shape> = match keep.as_str() {
            "top" => tops,
            "bottom" => bottoms,
            _ => tops.into_iter().chain(bottoms).collect(),
        };
        let res = kernel::compound(&kept);
        let pieces = kernel::subshapes(&res, Kind::Solid);
        if keep == "both" && pieces.len() > 1 {
            if f.group_sides.unwrap_or(false) {
                let side = |p: &Shape| {
                    let c = kernel::center_of_mass(p).map_or(DVec3::ZERO, DVec3::from);
                    (c - origin).dot(normal) >= 0.0
                };
                let top: Vec<Shape> = pieces.iter().filter(|p| side(p)).cloned().collect();
                let bottom: Vec<Shape> = pieces.iter().filter(|p| !side(p)).cloned().collect();
                let mut groups = vertex_components(&top);
                groups.extend(vertex_components(&bottom));
                if groups.is_empty() {
                    ctx.set_shape(target, res);
                } else {
                    ctx.set_shape(target, one_or_compound(&groups[0]));
                    for g in &groups[1..] {
                        ctx.new_part(one_or_compound(g), "Split".into(), target, false);
                    }
                }
            } else {
                ctx.set_shape(target, pieces[0].clone());
                for p in &pieces[1..] {
                    ctx.new_part(p.clone(), "Split".into(), target, false);
                }
            }
        } else if pieces.is_empty() {
            if single {
                return Err(Fail::msg("the plane does not intersect the body"));
            }
        } else {
            ctx.set_shape(target, res);
        }
    }
    if !missed.is_empty() {
        let bodies = missed.join(", ");
        ctx.advise(&f.id, "splitMissed", format!("the plane does not reach {bodies}, move the plane to split there"));
    }
    Ok(())
}

/// `_imprint_target`: the named body, else the one the sketch's face lies on,
/// else the active body.
fn imprint_target(ctx: &Ctx, f: &Imprint) -> FResult<Option<usize>> {
    if let Some(id) = f.body.as_deref().filter(|b| !b.is_empty()) {
        return Ok(ctx.find_body(id));
    }
    if let Some(sel) = ctx.sketches.get(&f.sketch).and_then(|e| e.face.clone()) {
        let v = serde_json::to_value(&sel).map_err(|_| Fail::Internal("TypeError".into()))?;
        let bodies = ctx.reference_bodies(sel.body());
        let part = kernel::compound(bodies.map(|(_, b)| b.shape()));
        let faces = Resolver::new(None, Some(&f.id)).faces(&part, &v)?;
        let [face] = faces.as_slice() else { return Ok(None) };
        let mut found = ctx
            .reference_bodies(sel.body())
            .filter(|(_, b)| kernel::subshapes(b.shape(), Kind::Face).iter().any(|f| kernel::is_equal(f, face)));
        let first = found.next().map(|(i, _)| i);
        return Ok(first.filter(|_| found.next().is_none()));
    }
    ctx.require_active("Divide").map(Some)
}

pub fn imprint(ctx: &mut Ctx, f: &Imprint) -> FResult {
    let edges = require(ctx, &f.sketch, "divide")?.edges.clone();
    if edges.is_empty() {
        ctx.skip_feature(&f.id, "imprint", "this sketch has no curves to divide a face with");
        return Ok(());
    }
    let Some(act) = imprint_target(ctx, f)? else {
        return Err(Fail::msg("Divide: the face to split is no longer in the model"));
    };
    ctx.editable(act, "Divide")?;
    let shape = ctx.bodies[act].shape().clone();
    let before = kernel::count(&shape, Kind::Face);
    let options = BooleanOptions {
        non_destructive: true,
        fuzzy: kernel::sketch_fuzz(kernel::extent(&shape)),
        ..Default::default()
    };
    let op = BooleanOp::run(BooleanKind::Split, [&shape], edges.iter(), options, &crate::cancel::progress().start())
        .map_err(|_| Fail::msg("Divide: the sketch curves could not be imprinted onto the face"))?;
    let out = op.shape().ok().filter(|s| !kernel::is_null(s)).unwrap_or(shape);
    let after = kernel::count(&out, Kind::Face);
    ctx.set_shape(act, out);
    if after <= before {
        ctx.skip_feature(&f.id, "imprint", "these curves don't divide the face, extend them across it to its edges");
    }
    Ok(())
}

/// Face colours of one solid out of its body's, the faces of the solids taken in order.
fn solid_face_colors(body: &Option<serde_json::Value>, solids: &[Shape], at: usize) -> Option<serde_json::Value> {
    let counts: Vec<usize> = solids.iter().map(|s| kernel::count(s, Kind::Face)).collect();
    let all = fundacad_core::face_colors::decode_value(Some(body.as_ref()?), counts.iter().sum());
    let from: usize = counts[..at].iter().sum();
    let mine = &all[from..from + counts[at]];
    serde_json::to_value(fundacad_core::face_colors::encode(mine)?).ok()
}

/// `Name N` from `first` on, the first that no body in the document carries.
fn free_name(ctx: &Ctx, name: &str, first: usize) -> String {
    (first..)
        .map(|n| format!("{name} {n}"))
        .find(|candidate| ctx.bodies.iter().all(|b| &b.name != candidate))
        .expect("an unbounded range")
}

/// One body per disjoint solid. The largest keeps the body's id, name and
/// look, the rest are numbered after it and take its colours.
pub fn separate(ctx: &mut Ctx, f: &Separate) -> FResult {
    let targets: Vec<usize> = match f.bodies.as_ref().filter(|b| !b.is_empty()) {
        Some(ids) => ids
            .iter()
            .filter_map(|b| {
                let found = ctx.find_body(b);
                if found.is_none() {
                    ctx.skip_feature(&f.id, "separate", &format!("no body {b} to separate"));
                }
                found
            })
            .collect(),
        None => match f.body.as_deref().filter(|b| !b.is_empty()) {
            Some(id) => ctx.find_body(id).into_iter().collect(),
            None => ctx.bodies.len().checked_sub(1).into_iter().collect(),
        },
    };
    if targets.is_empty() {
        return Err(Fail::msg("Separate needs an existing body"));
    }
    for &t in &targets {
        ctx.editable(t, "Separate")?;
    }
    let single = targets.len() == 1;
    let mut parted = false;
    for target in targets {
        let body = &ctx.bodies[target];
        let name = if body.name.is_empty() {
            format!("Body{}", fundacad_core::body_ids::number(&body.id))
        } else {
            body.name.clone()
        };
        let mut solids = kernel::subshapes(body.shape(), Kind::Solid);
        let volumes: Vec<f64> = solids.iter().map(|s| kernel::volume_precise(s).abs()).collect();
        let mut order: Vec<usize> = (0..solids.len()).collect();
        order.sort_by(|&a, &b| volumes[b].total_cmp(&volumes[a]));
        // Debris stays out, counted off the shape the way the build drops it. The
        // colour runs are read from the raw solids so they keep their place.
        let mut gone: Vec<usize> = Vec::new();
        if !body.intact {
            let debris = solids.len() - kernel::subshapes(&kernel::drop_debris(body.shape()), Kind::Solid).len();
            let tiny = |i: &usize| volumes[*i] < 1e-6 * volumes[order[0]];
            gone = order.iter().rev().copied().filter(tiny).take(debris).collect();
            gone.sort_unstable();
            order.retain(|i| gone.binary_search(i).is_err());
        }
        if order.len() < 2 {
            let note = format!("{name} is one solid, there is nothing to separate");
            if single {
                return Err(Fail::msg(note));
            }
            ctx.skip_feature(&f.id, "separate", &note);
            continue;
        }
        let (face_colors, part_color) = (body.face_colors.clone(), body.part_color.clone());
        let colors: Vec<_> = (0..solids.len()).map(|i| solid_face_colors(&face_colors, &solids, i)).collect();
        // Where each piece's faces sat in the body's face list as the build shows it.
        let mut spans = vec![(0, 0); solids.len()];
        let mut shown = 0;
        for (i, s) in solids.iter().enumerate() {
            if gone.binary_search(&i).is_ok() {
                continue;
            }
            spans[i] = (shown, kernel::count(s, Kind::Face));
            shown += spans[i].1;
        }
        let mut pieces: Vec<Value> = Vec::new();
        let mut taken: Vec<Option<Shape>> = solids.drain(..).map(Some).collect();
        for (n, &i) in order.iter().enumerate() {
            let Some(solid) = taken[i].take() else { continue };
            let at = if n == 0 {
                ctx.set_shape(target, solid);
                target
            } else {
                let at = ctx.new_part(solid, free_name(ctx, &name, n + 1), target, single);
                ctx.bodies[at].part_color = part_color.clone();
                at
            };
            ctx.bodies[at].face_colors = colors[i].clone();
            pieces.push(json!({"body": ctx.bodies[at].id, "from": spans[i].0, "count": spans[i].1}));
        }
        ctx.diagnostics.push(json!({
            "feature_id": f.id,
            "kind": "separateFaces",
            "resolved": 1,
            "confidence": 1.0,
            "lossy": false,
            "source": ctx.bodies[target].id,
            "pieces": pieces,
        }));
        parted = true;
    }
    if !parted {
        return Err(Fail::msg("Separate found no body made of several solids"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_solid_takes_the_face_colours_of_its_own_faces() {
        let box_at = |x: f64, l: f64| {
            let b = kernel::make_box(l, l, l).expect("a box");
            kernel::translated(&b, [x, 0.0, 0.0]).expect("moved")
        };
        let solids = vec![box_at(0.0, 10.0), box_at(50.0, 1e-4), box_at(100.0, 10.0)];
        let paint = |c: &str, n: usize| vec![Some(c.to_owned()); n];
        let all: Vec<Option<String>> = [paint("#ff0000", 6), paint("#00ff00", 6), paint("#0000ff", 6)].concat();
        let body = serde_json::to_value(fundacad_core::face_colors::encode(&all)).expect("encodes");
        let body = Some(body);
        for (at, want) in [(0, "#ff0000"), (1, "#00ff00"), (2, "#0000ff")] {
            let runs = solid_face_colors(&body, &solids, at).expect("coloured");
            let got = fundacad_core::face_colors::decode_value(Some(&runs), 6);
            assert!(got.iter().all(|c| c.as_deref() == Some(want)), "solid {at}: {got:?}");
        }
    }
}
