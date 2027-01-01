//! The curve where two parts of the model cross.

use fundacad_core::schema::{Curve, SplitCutter};
use opencascade::boolean_op::{BooleanKind, BooleanOp, BooleanOptions};
use opencascade::primitives::Shape;
use opencascade_sys::face_query as fq;

use super::extent::{datum_plane, face, missing};
use super::split_cutters::plane_across;
use crate::builder::{Ctx, FResult, Fail};
use crate::kernel::{self, Kind};

const NAME: &str = "Intersection Curve";
/// A piece shorter than this is the kernel's rounding, no curve.
const NOTHING: f64 = 1e-6;

/// Every line where the two parts of `f` meet.
pub fn edges(ctx: &mut Ctx, f: &Curve) -> FResult<Vec<Shape>> {
    let (Some(a), Some(b)) = (&f.first, &f.second) else {
        return Err(Fail::msg(format!("{NAME}: pick two things that cross, bodies, faces or one plane.")));
    };
    if a == b {
        return Err(Fail::msg(format!("{NAME}: both sides are the same, pick another one to cross.")));
    }
    let (a, b) = match (a, b) {
        (SplitCutter::Plane { .. }, SplitCutter::Plane { .. }) => {
            return Err(Fail::msg(format!("{NAME}: two planes cross in an endless line, pick a body or a face.")))
        }
        (SplitCutter::Plane { plane }, other) | (other, SplitCutter::Plane { plane }) => {
            let part = part(ctx, &f.id, other)?;
            let (at, normal) = datum_plane(ctx, plane)?;
            (plane_across(at, normal.normalize_or_zero(), &part)?, part)
        }
        (a, b) => (part(ctx, &f.id, a)?, part(ctx, &f.id, b)?),
    };
    let failed = |e: opencascade::Error| Fail::msg(format!("{NAME}: the kernel could not cross these two: {e}"));
    let options = BooleanOptions { non_destructive: true, ..Default::default() };
    let progress = crate::cancel::progress();
    let mut op = BooleanOp::run(BooleanKind::Section, [&a], [&b], options, &progress.start()).map_err(failed)?;
    let mut found = op.section_edges().map_err(failed)?;
    found.retain(|e| fq::FQ_edge_length(e.raw()).is_ok_and(|l| l > NOTHING));
    if found.is_empty() {
        return Err(Fail::msg(format!("{NAME}: the two do not cross. Move one of them or pick another one.")));
    }
    Ok(found)
}

fn part(ctx: &mut Ctx, id: &str, of: &SplitCutter) -> FResult<Shape> {
    match of {
        SplitCutter::Face { face: sel } => face(ctx, id, NAME, sel, None),
        SplitCutter::Body { body } => {
            let at =
                ctx.find_body(body).ok_or_else(|| missing(format!("{NAME}: a body it runs on no longer exists")))?;
            let shape = ctx.bodies[at].shape().clone();
            if kernel::count(&shape, Kind::Face) == 0 {
                return Err(Fail::msg(format!("{NAME}: a body it runs on has no surface")));
            }
            Ok(shape)
        }
        _ => Err(Fail::msg(format!("{NAME}: a sketch cannot be crossed, pick a body, a face or a plane."))),
    }
}
