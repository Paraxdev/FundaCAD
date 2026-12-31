//! A pattern along a sketch's curves or a chain of model edges. The source is copy one, every other copy takes the
//! motion from the path's first station to its own.

use fundacad_core::schema::{PathOrientation, PathSpread, PatternPath};
use glam::{DMat3, DVec3};
use opencascade::primitives::Shape;

use super::path::{self, mm, Path};
use super::pattern::{
    checked_count, copies, exclusive, fuse_cells, listed, pattern_features, recorded, targets, Place,
};
use crate::builder::{Ctx, FResult, Fail};
use crate::kernel;

/// The middle of everything the pattern repeats.
fn middle(shapes: &[&Shape]) -> Option<DVec3> {
    let (mut lo, mut hi) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    for b in shapes.iter().filter_map(|s| kernel::bbox(s)) {
        lo = lo.min(DVec3::new(b[0], b[1], b[2]));
        hi = hi.max(DVec3::new(b[3], b[4], b[5]));
    }
    (lo.x <= hi.x).then_some((lo + hi) / 2.0)
}

/// Arc lengths of the copies, the source first.
fn spread(ctx: &Ctx, f: &PatternPath, path: &Path, n: usize, nearest: f64) -> FResult<Vec<f64>> {
    let (before, after) = (ctx.val_or(f.start_offset.as_ref(), 0.0)?, ctx.val_or(f.end_offset.as_ref(), 0.0)?);
    for (name, v) in [("startOffset", before), ("endOffset", after)] {
        if !(v >= 0.0) {
            return Err(Fail::msg(format!("Pattern: {name} must be 0 or more (got {v})")));
        }
    }
    // Round a loop the start offset only moves the first copy, nothing is lost before it.
    let start = if path.closed { nearest + before } else { before };
    let room = path.length - after - if path.closed { 0.0 } else { before };
    if !(room > 1e-6) && (n > 1 || room < -1e-6) {
        return Err(Fail::msg(format!(
            "Pattern: the offsets leave nothing of the path, which is {} long. Make them smaller.",
            mm(path.length)
        )));
    }
    let loops = path.closed && after == 0.0;
    let by_distance = match &f.spread {
        Some(PathSpread::Distance) => true,
        Some(PathSpread::Even) => false,
        None => f.spacing.is_some(),
        Some(PathSpread::Other(o)) => {
            return Err(Fail::msg(format!("Pattern: spread \"{o}\" is not even or distance.")));
        }
    };
    let step = if by_distance {
        let Some(spacing) = &f.spacing else {
            return Err(Fail::msg("Pattern: set the distance between the copies (spacing)."));
        };
        let d = ctx.val(spacing)?;
        super::primitives::require_positive("Pattern", &[("spacing", d)])?;
        let gaps = ((room + 1e-6) / d).floor();
        let fit = if loops && (gaps * d - room).abs() <= 1e-6 { gaps } else { gaps + 1.0 };
        if n as f64 > fit {
            return Err(Fail::msg(format!(
                "Pattern: {n} copies {} apart do not fit, the path has room for {fit} over {}. Lower the count or the distance.",
                mm(d),
                mm(room)
            )));
        }
        d
    } else if loops {
        room / n as f64
    } else {
        room / (n.max(2) - 1) as f64
    };
    Ok((0..n).map(|k| start + k as f64 * step).collect())
}

pub fn pattern_path(ctx: &mut Ctx, f: &PatternPath) -> FResult {
    let n = copies(checked_count(ctx, "count", &f.count)?);
    let follow = match &f.orientation {
        None | Some(PathOrientation::Follow) => true,
        Some(PathOrientation::Keep) => false,
        Some(PathOrientation::Other(o)) => {
            return Err(Fail::msg(format!("Pattern: orientation \"{o}\" is not follow or keep.")));
        }
    };
    let sources = listed(f.features.as_ref());
    let mut ids = Vec::new();
    let centre = if let Some(sources) = sources {
        exclusive(f.bodies.as_ref())?;
        let mut tools = Vec::new();
        for src in sources {
            tools.extend(recorded(ctx, &f.id, src)?.into_iter().map(|r| r.tool));
        }
        middle(&tools.iter().collect::<Vec<_>>())
    } else {
        ids = targets(ctx, &f.id, "patternPath", f.bodies.as_ref())?;
        middle(&ids.iter().map(|i| ctx.bodies[*i].shape()).collect::<Vec<_>>())
    };
    let mut path = path::path_of(ctx, &f.id, "Pattern", f.path.as_deref(), f.edges.as_ref())?;
    let ends = path.at(0.0).zip(path.at(path.length)).filter(|_| !path.closed);
    let from_far_end = ends.zip(centre).is_some_and(|((a, b), c)| b.0.distance(c) < a.0.distance(c) - 1e-6);
    if from_far_end != (f.reverse == Some(true)) {
        path = path.reversed();
    }
    let nearest = centre.filter(|_| path.closed).map_or(0.0, |c| path.nearest(c));
    let at = spread(ctx, f, &path, n, nearest)?;
    let lost = || Fail::msg("Pattern: the path has a point without a direction, redraw its curves.");
    let stations = path.stations(&at, follow).ok_or_else(lost)?;
    let first = stations[0].0;
    let places: Vec<Place> = stations[1..]
        .iter()
        .map(|(p, turn)| {
            if turn.xyz().length() < 1e-12 {
                return Place::Shift((*p - first).to_array());
            }
            let m = DMat3::from_quat(*turn);
            Place::Rigid { x: m.x_axis.to_array(), z: m.z_axis.to_array(), shift: (*p - m * first).to_array() }
        })
        .collect();
    if let Some(sources) = sources {
        if let Some(note) = pattern_features(ctx, &f.id, "patternPath", sources, &places)? {
            ctx.advise(&f.id, "copiesMissed", format!("{note}, check the path and the spacing"));
        }
        return Ok(());
    }
    for i in ids {
        let shape = ctx.bodies[i].shape();
        let mut cells = vec![shape.clone()];
        for p in &places {
            cells.push(p.apply(shape)?);
        }
        let out = fuse_cells(cells)?;
        ctx.set_shape(i, out);
    }
    Ok(())
}
