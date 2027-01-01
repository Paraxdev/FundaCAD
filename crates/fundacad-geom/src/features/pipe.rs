//! A round pipe, solid or with a wall, along a sketch's curves or a chain of model edges.

use std::collections::HashMap;
use std::f64::consts::PI;

use fundacad_core::schema::Pipe;
use glam::DVec3;
use opencascade::primitives::{Edge, Shape};
use opencascade::select_access as sa;

use super::path::{self, mm, Path};
use super::primitives::require_positive;
use super::{combine, sweep_turn};
use crate::builder::{Ctx, FResult, Fail};
use crate::kernel::{self, Frame, Kind};

/// The angle from which the kernel's sweep takes two edges for a corner.
const CORNER: f64 = 1e-2;
/// How far past touching the pipe has to stay clear of itself, as a share of its radius.
const CLEAR: f64 = 1e-3;
/// Steps along the middle line per radius when the pipe is held against itself.
const STEPS: f64 = 8.0;

fn at(p: DVec3) -> String {
    let r = |v: f64| (v * 100.0).round() / 100.0 + 0.0;
    format!("({}, {}, {})", r(p.x), r(p.y), r(p.z))
}

/// Where two legs meet at an angle, and which leg follows.
struct Corner {
    next: usize,
    at: DVec3,
    into: DVec3,
    out: DVec3,
    angle: f64,
}

impl Corner {
    /// How much of a straight leg a round of radius 1 takes, and a miter of a pipe of radius 1 as well.
    fn setback(&self) -> f64 {
        (self.angle / 2.0).tan()
    }
}

fn lost() -> Fail {
    Fail::msg("Pipe: the path has a point without a direction, redraw its curves.")
}

/// The corners of the path, on the last of an open path none.
fn corners_of(path: &Path) -> FResult<Vec<Corner>> {
    let n = path.legs.len();
    let mut out = Vec::new();
    for i in 0..if path.closed { n } else { n - 1 } {
        let next = (i + 1) % n;
        let (p, into) = path.legs[i].at(1.0).ok_or_else(lost)?;
        let (_, leaves) = path.legs[next].at(0.0).ok_or_else(lost)?;
        let angle = into.angle_between(leaves);
        if angle > PI - CORNER {
            return Err(Fail::msg(format!("Pipe: the path turns straight back on itself at {}.", at(p))));
        }
        if angle > CORNER {
            out.push(Corner { next, at: p, into, out: leaves, angle });
        }
    }
    Ok(out)
}

fn before(path: &Path, c: &Corner) -> usize {
    (c.next + path.legs.len() - 1) % path.legs.len()
}

/// The corners a leg starts and ends at, their inward side as long as their setback, in the order of travel.
fn held(path: &Path, corners: &[Corner], leg: usize) -> Vec<DVec3> {
    let side = |c: &Corner| (c.out - c.into).normalize_or_zero();
    let k = |c: &Corner, along: DVec3| (side(c) - along * side(c).dot(along)).normalize_or_zero() * c.setback();
    let mut out = Vec::new();
    out.extend(corners.iter().filter(|c| c.next == leg).map(|c| k(c, c.out)));
    out.extend(corners.iter().filter(|c| before(path, c) == leg).map(|c| k(c, c.into)));
    out
}

/// Edges as the path travels them.
fn travelled(path: &Path) -> Vec<Shape> {
    path.legs.iter().map(|l| if l.reversed { kernel::reversed(&l.edge) } else { l.edge.clone() }).collect()
}

/// The path with every corner rounded.
fn bent(path: Path, corners: &[Corner], radius: f64) -> FResult<Path> {
    let straight = |c: &Corner| path.legs[before(&path, c)].is_line() && path.legs[c.next].is_line();
    for (i, leg) in path.legs.iter().enumerate() {
        let ends = corners.iter().filter(|c| (c.next == i || before(&path, c) == i) && straight(c));
        let need: f64 = ends.map(Corner::setback).sum();
        if need * radius > leg.length + 1e-9 {
            return Err(Fail::msg(format!(
                "Pipe: a bend radius of {} does not fit, the line of {} at {} has room for {}.",
                mm(radius),
                mm(leg.length),
                at(leg.at(0.5).ok_or_else(lost)?.0),
                mm((leg.length / need * 100.0 + 1e-6).floor() / 100.0),
            )));
        }
    }
    let closed = path.closed;
    let mut edges: Vec<Option<Shape>> = travelled(&path).into_iter().map(Some).collect();
    let mut arcs: Vec<Option<Shape>> = edges.iter().map(|_| None).collect();
    for c in corners {
        let first = before(&path, c);
        let tight = || Fail::msg(format!("Pipe: a bend radius of {} does not fit at {}.", mm(radius), at(c.at)));
        if straight(c) {
            let set = c.setback() * radius;
            let mut cut = |leg: usize, end: bool| -> FResult {
                let edge = edges[leg].take().ok_or_else(tight)?;
                let left = 1.0 - set / kernel::length(&edge);
                if left * path.legs[leg].length > 1e-6 {
                    let (from, to) = if end { (0.0, left) } else { (1.0 - left, 1.0) };
                    edges[leg] = Some(kernel::edge_part(&edge, from, to)?);
                }
                Ok(())
            };
            cut(first, true)?;
            cut(c.next, false)?;
            let towards = (c.out - c.into).normalize();
            let middle = c.at + towards * (radius / (c.angle / 2.0).cos() - radius);
            arcs[c.next] = Some(Edge::arc(c.at - c.into * set, middle, c.at + c.out * set).into());
            continue;
        }
        let normal = c.into.cross(c.out).normalize();
        let flat = [first, c.next].iter().all(|&l| {
            (0..=16).all(|k| path.legs[l].at(k as f64 / 16.0).is_some_and(|(p, _)| (p - c.at).dot(normal).abs() < 1e-4))
        });
        if !flat {
            return Err(Fail::msg(format!(
                "Pipe: the corner at {} joins curves that do not lie in one plane and cannot be bent. Round it in the path or set the bend radius to 0.",
                at(c.at)
            )));
        }
        let (Some(a), Some(b)) = (&edges[first], &edges[c.next]) else { return Err(tight()) };
        let made = kernel::corner_arc(a, b, c.at.into(), normal.into(), radius).map_err(|_| tight())?;
        let [a, arc, b] = <[Shape; 3]>::try_from(made).map_err(|_| tight())?;
        edges[first] = Some(a);
        edges[c.next] = Some(b);
        arcs[c.next] = Some(arc);
    }
    let all: Vec<Shape> = arcs.into_iter().zip(edges).flat_map(|(arc, edge)| [arc, edge]).flatten().collect();
    let path = Path::new(&kernel::compound(&all)).filter(|p| p.closed == closed);
    let path = path.filter(|p| corners_of(p).is_ok_and(|c| c.is_empty()));
    path.ok_or_else(|| Fail::msg(format!("Pipe: a bend radius of {} does not fit this path.", mm(radius))))
}

/// Refuses a pipe of `radius` that its own path is too tight for.
fn fits(path: &Path, corners: &[Corner], radius: f64) -> FResult {
    let tight = |found: f64| {
        Fail::msg(format!(
            "Pipe: the path bends with a radius of {}, a pipe {} wide needs more than {}.",
            mm(found),
            mm(2.0 * radius),
            mm(radius)
        ))
    };
    for (i, leg) in path.legs.iter().enumerate() {
        let probe = sa::edge_probe(&leg.edge);
        if let Some((r, _)) = probe.and_then(|p| p.circle) {
            if r <= radius * (1.0 + 1e-6) {
                return Err(tight(r));
            }
        }
        // A miter on either end takes its side of the pipe's skin, the two may not meet.
        let miters: DVec3 = held(path, corners, i).into_iter().sum();
        if leg.is_line() && miters.length() * radius > leg.length * (1.0 + 1e-9) {
            return Err(Fail::msg(format!(
                "Pipe: the line of {} at {} is too short for the corners on its ends at this diameter.",
                mm(leg.length),
                at(leg.at(0.5).ok_or_else(lost)?.0)
            )));
        }
    }
    let line = Line::new(path, radius)?;
    if let Some(r) = line.tightest(path).filter(|r| *r <= radius) {
        return Err(tight(r));
    }
    match line.meets_itself(radius) {
        Some(p) => Err(Fail::msg(format!(
            "Pipe: the pipe runs into itself at {}. Make it thinner or move the path apart.",
            at(p)
        ))),
        None => Ok(()),
    }
}

/// The middle line as points close enough together that a pipe of the given radius cannot slip between them.
struct Line {
    points: Vec<DVec3>,
    tangents: Vec<DVec3>,
    /// How far the line has turned up to each point.
    turned: Vec<f64>,
    legs: Vec<usize>,
    closed: bool,
}

impl Line {
    fn new(path: &Path, radius: f64) -> FResult<Line> {
        let mut out = Line {
            points: Vec::new(),
            tangents: Vec::new(),
            turned: Vec::new(),
            legs: Vec::new(),
            closed: path.closed,
        };
        for (i, leg) in path.legs.iter().enumerate() {
            let floor = if leg.is_line() { 1.0 } else { 64.0 };
            let n = (leg.length / radius * STEPS).ceil().clamp(floor, 20_000.0) as usize;
            for k in 0..=n {
                let (p, t) = leg.at(k as f64 / n as f64).ok_or_else(lost)?;
                let before = out.tangents.last().map_or(0.0, |b| b.angle_between(t));
                out.turned.push(out.turned.last().unwrap_or(&0.0) + before);
                out.points.push(p);
                out.tangents.push(t);
                out.legs.push(i);
            }
        }
        Ok(out)
    }

    /// The smallest radius the curves other than lines and arcs bend with.
    fn tightest(&self, path: &Path) -> Option<f64> {
        let free = |i: usize| {
            sa::edge_probe(&path.legs[i].edge)
                .is_none_or(|p| !matches!(p.curve, sa::CurveType::Line | sa::CurveType::Circle))
        };
        let free: Vec<bool> = (0..path.legs.len()).map(free).collect();
        (1..self.points.len())
            .filter(|&i| self.legs[i] == self.legs[i - 1] && free[self.legs[i]])
            .filter_map(|i| {
                let turn = self.turned[i] - self.turned[i - 1];
                (turn > 1e-9).then(|| self.points[i].distance(self.points[i - 1]) / turn)
            })
            .min_by(f64::total_cmp)
    }

    /// Where a round slice of the pipe reaches into the pipe elsewhere.
    fn meets_itself(&self, radius: f64) -> Option<DVec3> {
        let step = self.points.windows(2).map(|w| w[0].distance(w[1])).fold(0.0, f64::max);
        let reach = 2.0 * radius + step;
        let cell = |p: DVec3| (p / reach).floor().as_i64vec3();
        let mut near: HashMap<_, Vec<usize>> = HashMap::new();
        for (i, p) in self.points.iter().enumerate() {
            near.entry(cell(*p)).or_default().push(i);
        }
        let round = self.turned.last().copied().unwrap_or(0.0)
            + if self.closed { self.tangents[self.tangents.len() - 1].angle_between(self.tangents[0]) } else { 0.0 };
        // The pipe beside a slice is the same stretch of pipe until the line has turned half way round.
        let apart = |i: usize, j: usize| {
            let t = (self.turned[i] - self.turned[j]).abs();
            let t = if self.closed { t.min(round - t) } else { t };
            t > 0.95 * PI
        };
        for (i, p) in self.points.iter().enumerate() {
            let c = cell(*p);
            for d in (0..27).map(|k| glam::i64vec3(k % 3 - 1, k / 3 % 3 - 1, k / 9 - 1)) {
                for &j in near.get(&(c + d)).into_iter().flatten() {
                    if apart(i, j) && p.distance(self.points[j]) < reach && self.slice_meets(i, j, radius) {
                        return Some((*p + self.points[j]) / 2.0);
                    }
                }
            }
        }
        None
    }

    /// Whether the slice at point `i` reaches into the pipe around the stretch from point `j` to the next.
    fn slice_meets(&self, i: usize, j: usize, radius: f64) -> bool {
        let last = self.points.len() - 1;
        if j == last {
            return false;
        }
        let (a, b) = (self.points[j], self.points[j + 1]);
        let along = b - a;
        let length = along.length();
        if length < 1e-9 {
            return false;
        }
        let (mid, normal) = (self.points[i], self.tangents[i]);
        let mut q = mid;
        let mut u = 0.0;
        for _ in 0..12 {
            u = (q - a).dot(along) / (length * length);
            let foot = a + along * u.clamp(0.0, 1.0);
            let flat = foot - mid - normal * (foot - mid).dot(normal);
            q = mid + flat.clamp_length_max(radius);
        }
        // Past the end of a piece the next one is nearer, but the outside of a bend lies between both.
        let slack = 0.5;
        let lo = if j == 0 && !self.closed { 0.0 } else { -slack };
        let hi = if j + 1 == last && !self.closed { 1.0 } else { 1.0 + slack };
        (lo..=hi).contains(&u) && q.distance(a + along * u.clamp(0.0, 1.0)) < radius * (1.0 + CLEAR)
    }
}

/// The path's edges as it travels them. A closed one starts within its longest leg, the kernel closes a pipe on a
/// straight piece only.
fn round_trip(path: &Path) -> FResult<Vec<Shape>> {
    let mut edges = travelled(path);
    if path.closed {
        let longest =
            (0..edges.len()).max_by(|a, b| path.legs[*a].length.total_cmp(&path.legs[*b].length)).unwrap_or(0);
        edges.rotate_left(longest);
        let whole = edges.remove(0);
        edges.insert(0, kernel::edge_part(&whole, 0.5, 1.0)?);
        edges.push(kernel::edge_part(&whole, 0.0, 0.5)?);
    }
    Ok(edges)
}

fn wire(edges: &[Shape]) -> FResult<Shape> {
    let mut wires = kernel::wires_from_edges(edges, path::JOIN_TOL)?;
    match (wires.pop(), wires.is_empty()) {
        (Some(w), true) => Ok(w),
        _ => Err(Fail::msg("Pipe: the path falls into pieces, draw one line of curves.")),
    }
}

/// The slice the pipe starts with, a ring when it has a wall.
fn slice(start: DVec3, seam: DVec3, along: DVec3, radius: f64) -> FResult<Shape> {
    let frame = Frame::new(start.into(), seam.into(), along.into());
    let ring = frame.locate(&kernel::edge_circle([0.0, 0.0], radius)?)?;
    Ok(kernel::face_from_wire(&kernel::wire_from_edge(&ring)?)?)
}

/// Where the slice may put its seam. The kernel miters a line with a curve only when the seam runs along the normal of
/// the plane both lie in, away from the edge of the miter.
fn seams(path: &Path, corners: &[Corner], along: DVec3) -> Vec<DVec3> {
    let straight = |c: &&Corner| path.legs[before(path, c)].is_line() && path.legs[c.next].is_line();
    let (lines, curves): (Vec<&Corner>, Vec<&Corner>) = corners.iter().partition(straight);
    let mut out: Vec<DVec3> = Vec::new();
    for c in curves.into_iter().chain(lines) {
        let seam = c.into.cross(c.out).reject_from(along).normalize_or_zero();
        if seam != DVec3::ZERO && out.iter().all(|o| o.dot(seam).abs() < 0.999) {
            out.push(seam);
        }
    }
    out.truncate(3);
    out.push(along.any_orthonormal_vector());
    out
}

/// A pipe along these edges of the path, the first seam that fills the length it should.
fn swept(path: &Path, corners: &[Corner], edges: &[Shape], radius: f64) -> FResult<Option<Shape>> {
    let spine = wire(edges)?;
    let (start, along) = Path::new(&spine).and_then(|p| p.at(0.0)).ok_or_else(lost)?;
    let length = edges.iter().map(kernel::length).sum();
    for seam in seams(path, corners, along) {
        let Ok(made) = kernel::sweep(&slice(start, seam, along, radius)?, &spine) else { continue };
        let made = whole(path, kernel::turned_outward(&made)?, length, radius);
        if made.is_some() {
            return Ok(made);
        }
    }
    Ok(None)
}

/// The middle line carries the slice's middle, so a pipe that nowhere folds is as big as a straight one.
fn whole(path: &Path, made: Shape, length: f64, radius: f64) -> Option<Shape> {
    let want = PI * radius * radius * length;
    let slack = if path.legs.iter().all(|l| l.is_line()) { 1e-4 } else { 2e-2 };
    match kernel::subshapes(&made, Kind::Solid).as_slice() {
        [one] if path.closed && kernel::open_edge_count(one) > 0 => None,
        [one] if (kernel::volume_precise(one) - want).abs() < want * slack => Some(one.clone()),
        _ => None,
    }
}

/// A loop that leaves its plane brings the slice home turned about the middle line, which the kernel cannot close. Two
/// halves meet there on a flat cut instead.
fn halves(path: &Path, corners: &[Corner], edges: &[Shape], radius: f64) -> FResult<Option<Shape>> {
    let mut edges = edges.to_vec();
    let mut half = 1;
    if edges.len() > 2 {
        let long = |i: &usize| kernel::length(&edges[*i]);
        let cut = (1..edges.len() - 1).max_by(|a, b| long(a).total_cmp(&long(b))).unwrap_or(1);
        let parts = [kernel::edge_part(&edges[cut], 0.0, 0.5)?, kernel::edge_part(&edges[cut], 0.5, 1.0)?];
        edges.splice(cut..=cut, parts);
        half = cut + 1;
    }
    let (there, back) = edges.split_at(half);
    let Some(there) = swept(path, corners, there, radius)? else { return Ok(None) };
    let Some(back) = swept(path, corners, back, radius)? else { return Ok(None) };
    let made = kernel::boolean_op(&there, &[&back], kernel::BoolKind::Fuse)?;
    Ok(whole(path, made, path.length, radius))
}

fn tube(path: &Path, corners: &[Corner], edges: &[Shape], radius: f64) -> FResult<Shape> {
    let mut made = swept(path, corners, edges, radius).ok().flatten();
    if made.is_none() && path.closed {
        made = if corners.is_empty() {
            let (start, along) = path.at(0.0).ok_or_else(lost)?;
            let ring = slice(start, along.any_orthonormal_vector(), along, radius)?;
            sweep_turn::around(&ring, path).ok().and_then(|m| whole(path, m, path.length, radius))
        } else {
            halves(path, corners, edges, radius).ok().flatten()
        };
    }
    made.ok_or_else(|| Fail::msg("Pipe: the kernel could not build this pipe. Try another diameter or bend radius."))
}

pub fn pipe(ctx: &mut Ctx, f: &Pipe) -> FResult {
    let diameter = ctx.val(&f.diameter)?;
    require_positive("Pipe", &[("diameter", diameter)])?;
    let radius = diameter / 2.0;
    let wall = f.thickness.as_ref().map(|t| ctx.val(t)).transpose()?;
    if let Some(wall) = wall {
        require_positive("Pipe", &[("thickness", wall)])?;
        if wall >= radius * (1.0 - 1e-9) {
            return Err(Fail::msg(format!(
                "Pipe: a wall of {} leaves no hole in a pipe {} wide, it has to be thinner than {}.",
                mm(wall),
                mm(diameter),
                mm(radius)
            )));
        }
    }
    let bend = ctx.val_or(f.bend_radius.as_ref(), 0.0)?;
    if !(bend >= 0.0) {
        return Err(Fail::msg(format!("Pipe: bendRadius must be 0 or more (got {bend})")));
    }
    let mut path = path::path_of(ctx, &f.id, "Pipe", f.path.as_deref(), f.edges.as_ref())?;
    let mut sharp = corners_of(&path)?;
    if bend > 0.0 && !sharp.is_empty() {
        if bend <= radius * (1.0 + 1e-6) {
            return Err(Fail::msg(format!(
                "Pipe: a bend radius of {} is too tight, a pipe {} wide needs more than {}.",
                mm(bend),
                mm(diameter),
                mm(radius)
            )));
        }
        path = bent(path, &sharp, bend)?;
        sharp.clear();
    }
    fits(&path, &sharp, radius)?;
    let spine = round_trip(&path)?;
    let mut solid = tube(&path, &sharp, &spine, radius)?;
    if let Some(wall) = wall {
        let hole = tube(&path, &sharp, &spine, radius - wall)?;
        solid = kernel::boolean_op(&solid, &[&hole], kernel::BoolKind::Cut)?;
    }
    combine(ctx, &f.id, solid, Some(&f.operation), f.targets.as_deref(), None, None)
}
