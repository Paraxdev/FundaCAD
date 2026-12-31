//! A chain of sketch curves or model edges as one path measured by its length, for the features that follow one.

use fundacad_core::schema::{OneOrMany, Selector};
use glam::{DQuat, DVec3};
use opencascade::primitives::Shape;
use opencascade::select_access as sa;
use opencascade_sys::face_query as fq;

use super::sketch::{self, PATH_STITCH_TOL};
use crate::builder::{missing_reference, Ctx, FResult, Fail};
use crate::kernel::{self, Kind};
use crate::select::Resolver;

/// How far apart two ends still join, twice what the wire builder bridges as it moves neither end.
pub(super) const JOIN_TOL: f64 = 2.0 * PATH_STITCH_TOL;
/// A station this near a corner sits on it.
const ON_CORNER: f64 = 1e-7;
const FRAMES_PER_EDGE: usize = 256;

pub(super) struct Leg {
    pub edge: Shape,
    pub reversed: bool,
    pub from: f64,
    pub length: f64,
}

impl Leg {
    /// Position and unit tangent at `t` in 0..1 of the leg as it is travelled.
    pub fn at(&self, t: f64) -> Option<(DVec3, DVec3)> {
        let own = |t: f64| if self.reversed { 1.0 - t } else { t };
        let mut p = [0.0; 3];
        fq::FQ_edge_positions(self.edge.raw(), &[own(t)], &mut p).ok()?;
        // A spline whose end point is doubled has no direction there.
        let inward = if t < 0.5 { t + 1e-4 } else { t - 1e-4 };
        let d = sa::edge_tangent(&self.edge, own(t)).or_else(|| sa::edge_tangent(&self.edge, own(inward)))?;
        let d = DVec3::from_array(d);
        Some((DVec3::from_array(p), if self.reversed { -d } else { d }))
    }

    pub fn is_line(&self) -> bool {
        sa::edge_probe(&self.edge).is_some_and(|p| p.curve == sa::CurveType::Line)
    }

    /// How far the leg turns from end to end, read at `n` steps.
    pub fn turned(&self, n: usize) -> f64 {
        let along: Vec<DVec3> = (0..=n).filter_map(|k| Some(self.at(k as f64 / n as f64)?.1)).collect();
        along.windows(2).map(|w| w[0].angle_between(w[1])).sum()
    }
}

pub(super) struct Path {
    pub legs: Vec<Leg>,
    pub length: f64,
    pub closed: bool,
}

impl Path {
    /// The edges of one chain in the order they are travelled, none when they branch or leave a gap.
    pub fn new(chain: &Shape) -> Option<Path> {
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

    pub fn reversed(mut self) -> Path {
        self.legs.reverse();
        for leg in &mut self.legs {
            leg.reversed = !leg.reversed;
            leg.from = self.length - leg.from - leg.length;
        }
        self
    }

    /// A station on a corner looks along the leg it starts, the last end of an open path along the one it ends.
    pub fn at(&self, s: f64) -> Option<(DVec3, DVec3)> {
        let mut s = if self.closed { s.rem_euclid(self.length) } else { s };
        if self.closed && self.length - s < ON_CORNER {
            s = 0.0;
        }
        let i = self.legs.iter().rposition(|l| l.from <= s + ON_CORNER).unwrap_or(0);
        let leg = &self.legs[i];
        leg.at(((s - leg.from) / leg.length).clamp(0.0, 1.0))
    }

    /// The arc length of a closed path nearest `p`, the earliest of equal ones.
    pub fn nearest(&self, p: DVec3) -> f64 {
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
                let n = if leg.is_line() { per_line } else { FRAMES_PER_EDGE };
                let base = round as f64 * self.length + leg.from;
                out.extend((0..n).map(|k| base + leg.length * k as f64 / n as f64).filter(|s| *s > from && *s < to));
            }
        }
        out.push(to);
        out
    }

    /// The path's position at each station and how far it has turned since the first, carried along without twist so
    /// the turn never jumps and a flat path stays in its plane.
    pub fn stations(&self, at: &[f64], follow: bool) -> Option<Vec<(DVec3, DQuat)>> {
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

/// The path a feature follows: the curves of the sketch `path` or the model edges `edges`. `word` names the feature in
/// what it refuses.
pub(super) fn path_of(
    ctx: &mut Ctx,
    id: &str,
    word: &str,
    path: Option<&str>,
    edges: Option<&OneOrMany<Selector>>,
) -> FResult<Path> {
    let edges = edges.filter(|e| !e.as_slice().is_empty());
    match (path.filter(|p| !p.is_empty()), edges) {
        (Some(_), Some(_)) => {
            Err(Fail::msg(format!("{word}: give the path as a sketch (path) or as model edges (edges), not both.")))
        }
        (Some(sid), None) => {
            let chains = sketch::path_chains(&sketch::require(ctx, sid, &word.to_lowercase())?.edges)?;
            let Some(longest) = chains.first() else {
                return Err(Fail::msg(format!(
                    "{word}: the path sketch has no curve to follow. Construction lines do not count."
                )));
            };
            let path = Path::new(longest).ok_or_else(|| {
                Fail::msg(format!("{word}: the curves of the path sketch branch, draw one line of curves."))
            })?;
            if chains.len() > 1 {
                ctx.advise(
                    id,
                    "pathChains",
                    format!("the path sketch has {} separate lines of curves, the longest is followed", chains.len()),
                );
            }
            Ok(path)
        }
        (None, Some(sel)) => {
            let sel = sel.as_slice();
            if let Some(gone) = sel.iter().filter_map(|s| s.body()).find(|b| ctx.find_body(b).is_none()) {
                return Err(missing_reference(format!("{word}: the body {gone} its path edges are on is not there.")));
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
                    let found = Resolver::new(Some(&mut notes), Some(id))
                        .edge_selectors(ctx.bodies[i].shape(), &OneOrMany::Many(own));
                    ctx.diagnostics.append(&mut notes);
                    edges.extend(found?);
                }
            }
            let chains = sketch::path_chains(&edges)?;
            match chains.as_slice() {
                [] => Err(Fail::msg(format!("{word}: no edge was found for the path, pick its edges again."))),
                [one] => Path::new(one).ok_or_else(|| {
                    Fail::msg(format!("{word}: the path edges branch, pick edges that follow one another."))
                }),
                more => Err(Fail::msg(format!(
                    "{word}: the path edges form {} separate chains, pick edges that follow one another.",
                    more.len()
                ))),
            }
        }
        (None, None) => Err(Fail::msg(format!("{word}: pick a path to follow, a sketch's curves or edges of a body."))),
    }
}

pub(super) fn mm(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0 + 0.0;
    format!("{r} mm")
}
