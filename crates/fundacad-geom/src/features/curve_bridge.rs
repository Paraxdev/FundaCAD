//! A curve that joins the ends of two others.

use fundacad_core::schema::{BridgeEnd, Curve, Num, PointAt};
use glam::DVec3;
use opencascade::primitives::{Edge, Shape};

use super::datum_refs::Look;
use super::extent::missing;
use super::path::{Leg, Path, JOIN_TOL};
use crate::builder::{Ctx, FResult, Fail};
use crate::kernel;

const NAME: &str = "Bridge Curve";
/// How far along a curve its bend is read, as a share of its length.
const STEP: f64 = 1e-4;
const STRONGEST: f64 = 10.0;

/// The end of a curve and how it would run on past it, `bend` the way it curves there per mm.
struct End {
    at: DVec3,
    along: DVec3,
    bend: DVec3,
}

pub fn edge(ctx: &mut Ctx, f: &Curve) -> FResult<(Vec<Shape>, Vec<[f64; 3]>)> {
    let (Some(a), Some(b)) = (&f.from, &f.to) else {
        return Err(Fail::msg(format!("{NAME}: pick two edges or curves, each near the end to join.")));
    };
    let (a, b) = (end(ctx, &f.id, a, "first")?, end(ctx, &f.id, b, "second")?);
    let reach = a.at.distance(b.at);
    if reach < JOIN_TOL {
        return Err(Fail::msg(format!("{NAME}: the two ends already touch, there is nothing to bridge.")));
    }
    let strength = [strength(ctx, &f.start_strength, "start")?, strength(ctx, &f.end_strength, "end")?];
    let asked = [reaches(f.start.as_ref())?, reaches(f.end.as_ref())?];
    let points = vec![a.at.to_array(), b.at.to_array()];
    let degree = f64::from(asked[0] + asked[1] - 1);
    if degree < 2.0 {
        return Ok((vec![Edge::segment(a.at, b.at).into()], points));
    }
    let side = |e: &End, asked: i32, strength: f64| {
        let speed = reach * strength;
        let first = e.at + e.along * speed / degree;
        let second = 2.0 * first - e.at + e.bend * speed * speed / (degree * (degree - 1.0));
        [e.at, first, second].into_iter().take(asked as usize).map(|p| p.to_array()).collect::<Vec<_>>()
    };
    let mut poles = side(&a, asked[0], strength[0]);
    poles.extend(side(&b, asked[1], strength[1]).into_iter().rev());
    Ok((vec![kernel::bezier(&poles)?], points))
}

/// How many poles a side takes.
fn reaches(how: Option<&BridgeEnd>) -> FResult<i32> {
    match how {
        Some(BridgeEnd::Touch) => Ok(1),
        None | Some(BridgeEnd::Tangent) => Ok(2),
        Some(BridgeEnd::Curvature) => Ok(3),
        Some(other) => Err(Fail::msg(format!(
            "{NAME}: \"{}\" is no way to meet a curve. Use touch, tangent or curvature.",
            other.as_str()
        ))),
    }
}

fn strength(ctx: &Ctx, n: &Option<Num>, word: &str) -> FResult<f64> {
    let s = ctx.val_or(n.as_ref(), 1.0)?;
    if s > 0.0 && s <= STRONGEST {
        return Ok(s);
    }
    Err(Fail::msg(format!("{NAME}: the {word} strength must be more than 0 and at most {STRONGEST}, it is {s}.")))
}

fn end(ctx: &mut Ctx, id: &str, at: &PointAt, word: &str) -> FResult<End> {
    let gone = || missing(format!("{NAME}: the {word} curve it joins is not there any more, pick it again."));
    let mut look = Look::new(&*ctx, id);
    let p = look.point(at)?.ok_or_else(gone)?;
    let mut own = Vec::new();
    let mut spline = false;
    let edges = match at {
        PointAt::Edge { edge, .. } => look.edge(edge).into_iter().collect(),
        PointAt::Sketch { sketch: from, entity, .. } => {
            let Some(s) = ctx.sketches.get(from) else { return Err(gone()) };
            if let Some(curve) = s.curves.iter().find(|c| c.id.as_ref() == Some(entity)) {
                if curve.construction {
                    return Err(Fail::msg(format!(
                        "{NAME}: the {word} curve is a construction curve, pick a normal one."
                    )));
                }
                spline = matches!(curve.pieces, Err("spline"));
            }
            own = s.edge_of.iter().map(|of| of.as_ref() == Some(entity)).collect();
            s.edges.clone()
        }
        PointAt::Curve { curve: from, .. } => ctx.sketches.get(from).map(|s| s.edges.clone()).unwrap_or_default(),
        _ => return Err(Fail::msg(format!("{NAME}: the {word} side is a single point, pick an edge or a curve."))),
    };
    let mut ends = Vec::new();
    for (k, e) in edges.iter().enumerate() {
        let Some(path) = Path::new(e) else { continue };
        let [leg] = path.legs.as_slice() else { continue };
        if path.closed {
            continue;
        }
        ends.extend(
            [0.0, 1.0]
                .into_iter()
                .filter(|t| leg.at(*t).is_some_and(|(q, _)| q.distance(p) <= JOIN_TOL))
                .filter_map(|t| run_on(leg, t))
                .map(|end| (own.get(k) == Some(&true), end)),
        );
    }
    // A point or a center has no curve of its own, whatever ends there is meant.
    if spline || ends.iter().any(|(own, _)| *own) {
        ends.retain(|(own, _)| *own);
    }
    let mut ends = ends.into_iter().map(|(_, end)| end);
    match (ends.next(), ends.next()) {
        (Some(end), None) => Ok(end),
        (None, _) => Err(Fail::msg(format!("{NAME}: the {word} curve has no free end there, a closed loop has none."))),
        _ => Err(Fail::msg(format!("{NAME}: two curves meet at the {word} end, pick an end that is free."))),
    }
}

fn run_on(leg: &Leg, t: f64) -> Option<End> {
    let (at, d) = leg.at(t)?;
    let out = if t > 0.5 { 1.0 } else { -1.0 };
    let back = |k: f64| Some(leg.at(t - out * STEP * k)?.1);
    let bend = if leg.is_line() {
        DVec3::ZERO
    } else {
        (3.0 * d - 4.0 * back(1.0)? + back(2.0)?) * out / (2.0 * STEP * leg.length)
    };
    Some(End { at, along: d * out, bend })
}
