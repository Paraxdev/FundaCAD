//! A curve in space, through points, where two parts cross or between two others. It is no body: other features take
//! it as their path, the way they take the curves of a sketch, and the view draws it from its mark.

use std::collections::HashMap;

use base64::{engine::general_purpose::STANDARD, Engine};
use fundacad_core::schema::Curve;
use glam::DVec3;
use opencascade::primitives::{Edge, Shape};
use opencascade::shape_io::BrepWriteOptions;
use serde_json::{json, Map, Value};

use super::datum_refs::{lost, Look};
use super::path::Path;
use super::sketch::path_chains;
use super::{curve_bridge, curve_cross};
use crate::builder::{Ctx, FResult, Fail, SketchEntry, Snapshot};
use crate::kernel::{self, Frame};

const NAME: &str = "3D Curve";
/// Two points of a curve closer than this are one.
const SAME: f64 = 1e-6;
/// How far a drawn piece turns on average, in radians, and none more than twice that.
const DRAWN: f64 = 0.06;

pub fn handle(ctx: &mut Ctx, f: &Curve) -> FResult {
    let (edges, points) = match f.kind.as_deref().unwrap_or("points") {
        "points" => through_points(ctx, f)?,
        "cross" => (curve_cross::edges(ctx, f)?, Vec::new()),
        "bridge" => curve_bridge::edge(ctx, f)?,
        other => {
            return Err(Fail::msg(format!("{NAME}: \"{other}\" is not a kind of curve. Use points, cross or bridge.")))
        }
    };
    ctx.datum_marks.insert(f.id.clone(), json!({"kind": "curve", "lines": drawn(&edges)?, "points": points}));
    ctx.sketches.insert(f.id.clone(), entry(edges)?);
    Ok(())
}

fn entry(edges: Vec<Shape>) -> FResult<SketchEntry> {
    Ok(SketchEntry {
        sketch: None,
        faces: Vec::new(),
        points: Vec::new(),
        wire: path_chains(&edges)?.into_iter().next(),
        plane: Frame::new([0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        edges,
        face: None,
        curves: Vec::new(),
        edge_of: Vec::new(),
        spots: HashMap::new(),
    })
}

/// Each line of curves as the points it is drawn through.
fn drawn(edges: &[Shape]) -> FResult<Vec<Vec<[f64; 3]>>> {
    let chains = path_chains(edges)?;
    Ok(chains
        .iter()
        .filter_map(Path::new)
        .map(|path| {
            let mut out = Vec::new();
            for leg in &path.legs {
                let mut n = if leg.is_line() { 1 } else { (leg.turned(256) / DRAWN).ceil().clamp(8.0, 512.0) as usize };
                let way = |k: usize, n: usize| leg.at(k as f64 / n as f64).map_or(DVec3::X, |(_, d)| d);
                while n < 512 && (0..n).any(|k| way(k, n).angle_between(way(k + 1, n)) > 2.0 * DRAWN) {
                    n *= 2;
                }
                let from = usize::from(!out.is_empty());
                out.extend((from..=n).filter_map(|k| Some(leg.at(k as f64 / n as f64)?.0.to_array())));
            }
            out
        })
        .collect())
}

/// The curve and the places of its points, which stand elsewhere than typed when they follow the model.
fn through_points(ctx: &mut Ctx, f: &Curve) -> FResult<(Vec<Shape>, Vec<[f64; 3]>)> {
    let mut at = Vec::with_capacity(f.points.len());
    for p in &f.points {
        let typed = DVec3::new(ctx.val(&p.x)?, ctx.val(&p.y)?, ctx.val(&p.z)?);
        let Some(on) = &p.on else {
            at.push(typed);
            continue;
        };
        let mut look = Look::new(&*ctx, &f.id);
        match look.point(on)? {
            Some(p) => at.push(p),
            None => {
                let gone = look.done();
                lost(ctx, &f.id, gone, NAME);
                at.push(typed);
            }
        }
    }
    let closed = f.closed.unwrap_or(false);
    let least = if closed { 3 } else { 2 };
    if at.len() < least {
        return Err(Fail::msg(format!(
            "{NAME}: {} needs at least {least} points, it has {}.",
            if closed { "a closed curve" } else { "a curve" },
            at.len()
        )));
    }
    if let Some(i) = at.windows(2).position(|w| w[0].distance(w[1]) < SAME) {
        return Err(Fail::msg(format!(
            "{NAME}: points {} and {} are at the same place, move or remove one of them.",
            i + 1,
            i + 2
        )));
    }
    if closed && at[0].distance(at[at.len() - 1]) < SAME {
        return Err(Fail::msg(format!(
            "{NAME}: the last point is at the same place as the first. Remove it, a closed curve returns by itself."
        )));
    }
    let places: Vec<[f64; 3]> = at.iter().map(DVec3::to_array).collect();
    // Two points have one line between them, which stays a line for what follows it.
    if f.smooth.unwrap_or(false) && at.len() > 2 {
        return Ok((vec![kernel::curve_through(&places, closed)?], places));
    }
    let next = at.iter().skip(1).chain(closed.then_some(&at[0]));
    Ok((at.iter().zip(next).map(|(a, b)| Edge::segment(*a, *b).into()).collect(), places))
}

/// The curves of a snapshot for a checkpoint on disk. A sketch is drawn again from the document, a curve stands on the
/// bodies as they were at its step.
pub(crate) fn saved(snap: &Snapshot) -> Option<Map<String, Value>> {
    let progress = crate::cancel::progress();
    let is_curve = |id: &str| snap.datum_marks.get(id).is_some_and(|m| m["kind"] == "curve");
    snap.sketches
        .iter()
        .filter(|(id, _)| is_curve(id))
        .map(|(id, e)| {
            let bytes =
                kernel::compound(&e.edges).to_brep_bytes(BrepWriteOptions::default(), &progress.start()).ok()?;
            Some((id.clone(), STANDARD.encode(bytes).into()))
        })
        .collect()
}

/// None when a curve cannot be read back, which makes the whole checkpoint a miss.
pub(crate) fn restored(saved: Option<&Value>) -> Option<HashMap<String, SketchEntry>> {
    let progress = crate::cancel::progress();
    saved
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .map(|(id, text)| {
            let bytes = STANDARD.decode(text.as_str()?).ok()?;
            let shape = Shape::from_brep_bytes(&bytes, &progress.start()).ok()?;
            Some((id.clone(), entry(kernel::children(&shape)).ok()?))
        })
        .collect()
}
