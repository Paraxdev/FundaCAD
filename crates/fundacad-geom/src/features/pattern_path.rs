//! A pattern along a sketch's curves or a chain of model edges. The source is copy one, every other copy takes the
//! motion from the path's first station to its own.

use fundacad_core::schema::{PathOrientation, PathSpread, PatternPath};
use glam::{DMat3, DQuat, DVec3};
use opencascade::primitives::Shape;
use opencascade::select_access as sa;
use opencascade_sys::face_query as fq;

use super::pattern::{
    checked_count, copies, exclusive, fuse_cells, listed, pattern_features, recorded, targets, Place,
};
use super::sketch::{self, PATH_STITCH_TOL};
use crate::builder::{missing_reference, Ctx, FResult, Fail};
use crate::kernel::{self, Kind};
use crate::select::Resolver;

/// How far apart two ends still join, twice what the wire builder bridges as it moves neither end.
const JOIN_TOL: f64 = 2.0 * PATH_STITCH_TOL;
/// A station this near a corner sits on it.
const ON_CORNER: f64 = 1e-7;
const FRAMES_PER_EDGE: usize = 256;

struct Leg {
    edge: Shape,
    reversed: bool,
    from: f64,
    length: f64,
}

impl Leg {
    /// Position and unit tangent at `t` in 0..1 of the leg as it is travelled.
    fn at(&self, t: f64) -> Option<(DVec3, DVec3)> {
        let own = |t: f64| if self.reversed { 1.0 - t } else { t };
        let mut p = [0.0; 3];
        fq::FQ_edge_positions(self.edge.raw(), &[own(t)], &mut p).ok()?;
        // A spline whose end point is doubled has no direction there.
        let inward = if t < 0.5 { t + 1e-4 } else { t - 1e-4 };
        let d = sa::edge_tangent(&self.edge, own(t)).or_else(|| sa::edge_tangent(&self.edge, own(inward)))?;
        let d = DVec3::from_array(d);
        Some((DVec3::from_array(p), if self.reversed { -d } else { d }))
    }
}

struct Path {
    legs: Vec<Leg>,
    length: f64,
    closed: bool,
}

impl Path {
    /// The edges of one chain in the order they are travelled, none when they branch or leave a gap.
    fn new(chain: &Shape) -> Option<Path> {
        let mut rest: Vec<(Shape, DVec3, DVec3, f64)> = Vec::new();
        for edge in kernel::subshapes(chain, Kind::Edge) {
            let length = fq::FQ_edge_length(edge.raw()).ok()?;
            if length < 1e-9 {
                continue;
            }
            let mut p = [0.0; 6];
            fq::FQ_edge_positions(edge.raw(), &[0.0, 1.0], &mut p).ok()?;
            rest.push((edge, DVec3::new(p[0], p[1], p[2]), DVec3::new(p[3], p[4], p[5]), length));
        }
        let free = |i: usize, p: DVec3| {
            rest.iter().enumerate().all(|(j, e)| j == i || (e.1.distance(p) > JOIN_TOL && e.2.distance(p) > JOIN_TOL))
        };
        let open_end = (0..rest.len()).find_map(|i| match (free(i, rest[i].1), free(i, rest[i].2)) {
            (true, _) => Some((i, false)),
            (_, true) => Some((i, true)),
            _ => None,
        });
        let (first, first_reversed) = open_end.unwrap_or((0, false));
        let mut legs: Vec<Leg> = Vec::new();
        let mut length = 0.0;
        let mut next = (!rest.is_empty()).then_some((first, first_reversed));
        let (mut start, mut end) = (DVec3::ZERO, DVec3::ZERO);
        while let Some((i, reversed)) = next {
            let (edge, a, b, len) = rest.swap_remove(i);
            let (a, b) = if reversed { (b, a) } else { (a, b) };
            if legs.is_empty() {
                start = a;
            }
            end = b;
            legs.push(Leg { edge, reversed, from: length, length: len });
            length += len;
            next = rest.iter().enumerate().find_map(|(i, e)| {
                let near = |p: DVec3| p.distance(end) <= JOIN_TOL;
                near(e.1).then_some((i, false)).or_else(|| near(e.2).then_some((i, true)))
            });
        }
        (!legs.is_empty() && rest.is_empty()).then(|| Path { closed: start.distance(end) <= JOIN_TOL, legs, length })
    }

    fn reversed(mut self) -> Path {
        self.legs.reverse();
        for leg in &mut self.legs {
            leg.reversed = !leg.reversed;
            leg.from = self.length - leg.from - leg.length;
        }
        self
    }

    /// A station on a corner looks along the leg it starts, the last end of an open path along the one it ends.
    fn at(&self, s: f64) -> Option<(DVec3, DVec3)> {
        let mut s = if self.closed { s.rem_euclid(self.length) } else { s };
        if self.closed && self.length - s < ON_CORNER {
            s = 0.0;
        }
        let i = self.legs.iter().rposition(|l| l.from <= s + ON_CORNER).unwrap_or(0);
        let leg = &self.legs[i];
        leg.at(((s - leg.from) / leg.length).clamp(0.0, 1.0))
    }

    /// The arc length of a closed path nearest `p`, the earliest of equal ones.
    fn nearest(&self, p: DVec3) -> f64 {
        let off = |s: f64| self.at(s).map_or(f64::INFINITY, |(q, _)| q.distance(p));
        let grid = self.grid(0.0, self.length, 64);
        let mut best = (off(0.0), 0usize);
        for (i, s) in grid.iter().enumerate().skip(1) {
            let d = off(*s);
            if d < best.0 - 1e-6 {
                best = (d, i);
            }
        }
        let at = grid[best.1];
        let mut lo = if best.1 == 0 { grid[grid.len() - 2] - self.length } else { grid[best.1 - 1] };
        let mut hi = grid.get(best.1 + 1).copied().unwrap_or(at);
        for _ in 0..60 {
            let (a, b) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
            if off(a) <= off(b) {
                hi = b;
            } else {
                lo = a;
            }
        }
        let fine = (lo + hi) / 2.0;
        if off(fine) < best.0 - 1e-9 {
            fine
        } else {
            at
        }
    }

    /// Arc lengths from `from` to `to`, dense enough on a curve that a frame carried over them follows every bend.
    fn grid(&self, from: f64, to: f64, per_line: usize) -> Vec<f64> {
        let mut out = vec![from];
        let rounds =
            if self.closed { (from / self.length).floor() as i64..=(to / self.length).floor() as i64 } else { 0..=0 };
        for round in rounds {
            for leg in &self.legs {
                let line = sa::edge_probe(&leg.edge).is_some_and(|p| p.curve == sa::CurveType::Line);
                let n = if line { per_line } else { FRAMES_PER_EDGE };
                let base = round as f64 * self.length + leg.from;
                out.extend((0..n).map(|k| base + leg.length * k as f64 / n as f64).filter(|s| *s > from && *s < to));
            }
        }
        out.push(to);
        out
    }

    /// The path's position at each station and how far it has turned since the first, carried along without twist so
    /// the turn never jumps and a flat path stays in its plane.
    fn stations(&self, at: &[f64], follow: bool) -> Option<Vec<(DVec3, DQuat)>> {
        if !follow {
            return at.iter().map(|s| Some((self.at(*s)?.0, DQuat::IDENTITY))).collect();
        }
        let start = *at.first()?;
        let end = if self.closed { start + self.length } else { *at.last()? };
        let mut marks: Vec<(f64, bool)> = self.grid(start, end, 1).into_iter().map(|s| (s, false)).collect();
        marks.extend(at.iter().map(|s| (*s, true)));
        marks.sort_by(|a, b| a.0.total_cmp(&b.0));
        let first = self.at(start)?.1;
        let (mut tangent, mut axis, mut turn) = (first, None, DQuat::IDENTITY);
        let mut out = Vec::with_capacity(at.len());
        for (s, wanted) in marks {
            let (p, t) = self.at(s)?;
            let cross = tangent.cross(t);
            // Straight back on itself has no axis of its own, the bend before it does.
            let step = if tangent.dot(t) < -1.0 + 1e-9 {
                DQuat::from_axis_angle(axis.unwrap_or_else(|| tangent.any_orthonormal_vector()), std::f64::consts::PI)
            } else {
                DQuat::from_rotation_arc(tangent, t)
            };
            if cross.length() > 1e-9 {
                axis = Some(cross.normalize());
            }
            turn = (step * turn).normalize();
            tangent = t;
            if wanted {
                out.push((s, p, t, turn));
            }
        }
        // Round a loop that leaves its plane the frame comes back turned about the path, spread that over the loop.
        let twist = if self.closed {
            let side = first.any_orthonormal_vector();
            let back = turn * side;
            side.cross(back).dot(first).atan2(side.dot(back))
        } else {
            0.0
        };
        Some(
            out.into_iter()
                .map(|(s, p, t, q)| {
                    let share = -twist * (s - start) / self.length;
                    (p, if twist.abs() > 1e-6 { DQuat::from_axis_angle(t, share) * q } else { q })
                })
                .collect(),
        )
    }
}

fn path_of(ctx: &mut Ctx, f: &PatternPath) -> FResult<Path> {
    let edges = f.edges.as_ref().filter(|e| !e.as_slice().is_empty());
    match (f.path.as_deref().filter(|p| !p.is_empty()), edges) {
        (Some(_), Some(_)) => {
            Err(Fail::msg("Pattern: give the path as a sketch (path) or as model edges (edges), not both."))
        }
        (Some(sid), None) => {
            let chains = sketch::path_chains(&sketch::require(ctx, sid, "pattern")?.edges)?;
            let Some(longest) = chains.first() else {
                return Err(Fail::msg(
                    "Pattern: the path sketch has no curve to follow. Construction lines do not count.",
                ));
            };
            let path = Path::new(longest)
                .ok_or_else(|| Fail::msg("Pattern: the curves of the path sketch branch, draw one line of curves."))?;
            if chains.len() > 1 {
                ctx.advise(
                    &f.id,
                    "pathChains",
                    format!("the path sketch has {} separate lines of curves, the longest is followed", chains.len()),
                );
            }
            Ok(path)
        }
        (None, Some(sel)) => {
            let sel = sel.as_slice();
            if let Some(gone) = sel.iter().filter_map(|s| s.body()).find(|b| ctx.find_body(b).is_none()) {
                return Err(missing_reference(format!("Pattern: the body {gone} its path edges are on is not there.")));
            }
            let mut edges = Vec::new();
            for i in 0..ctx.bodies.len() {
                let own: Vec<_> = sel
                    .iter()
                    .filter(|s| s.body().map_or(i + 1 == ctx.bodies.len(), |b| b == ctx.bodies[i].id))
                    .cloned()
                    .collect();
                if !own.is_empty() {
                    let mut notes = Vec::new();
                    let found = Resolver::new(Some(&mut notes), Some(&f.id))
                        .edge_selectors(ctx.bodies[i].shape(), &fundacad_core::schema::OneOrMany::Many(own));
                    ctx.diagnostics.append(&mut notes);
                    edges.extend(found?);
                }
            }
            let chains = sketch::path_chains(&edges)?;
            match chains.as_slice() {
                [] => Err(Fail::msg("Pattern: no edge was found for the path, pick its edges again.")),
                [one] => Path::new(one)
                    .ok_or_else(|| Fail::msg("Pattern: the path edges branch, pick edges that follow one another.")),
                more => Err(Fail::msg(format!(
                    "Pattern: the path edges form {} separate chains, pick edges that follow one another.",
                    more.len()
                ))),
            }
        }
        (None, None) => Err(Fail::msg("Pattern: pick a path to follow, a sketch's curves or edges of a body.")),
    }
}

/// The middle of everything the pattern repeats.
fn middle(shapes: &[&Shape]) -> Option<DVec3> {
    let (mut lo, mut hi) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    for b in shapes.iter().filter_map(|s| kernel::bbox(s)) {
        lo = lo.min(DVec3::new(b[0], b[1], b[2]));
        hi = hi.max(DVec3::new(b[3], b[4], b[5]));
    }
    (lo.x <= hi.x).then_some((lo + hi) / 2.0)
}

fn mm(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0 + 0.0;
    format!("{r} mm")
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
    let mut path = path_of(ctx, f)?;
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
