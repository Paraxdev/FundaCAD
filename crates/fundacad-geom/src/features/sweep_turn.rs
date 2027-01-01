//! A sweep whose profile turns about the path or grows towards its end.

use fundacad_core::schema::Sweep;
use glam::{DMat3, DQuat, DVec3};
use opencascade::primitives::Shape;
use opencascade_sys::face_query as fq;

use super::path::{mm, Path};
use crate::builder::{Ctx, FResult, Fail};
use crate::kernel::{self, BoolKind, Frame, Kind};

/// The most a row of the skin turns against the one before it, 6 degrees.
const STEP: f64 = std::f64::consts::PI / 30.0;
const MAX_TURNS: f64 = 100.0;
/// How far off the end of the path the profile's plane may lie.
const AT_END: f64 = 0.01;
const CORNER: f64 = 1e-2;

/// Twist in radians and the size at the end, `None` for the plain sweep of either left out.
pub(super) fn turn_of(ctx: &Ctx, f: &Sweep) -> FResult<Option<(f64, f64)>> {
    let twist = ctx.val_or(f.twist.as_ref(), 0.0)?;
    let scale = ctx.val_or(f.end_scale.as_ref(), 1.0)?;
    if !(twist.abs() <= MAX_TURNS * 360.0) {
        return Err(Fail::msg(format!("Sweep: twist must be at most {} degrees (got {twist})", MAX_TURNS * 360.0)));
    }
    if !(scale > 0.0) {
        return Err(Fail::msg(format!("Sweep: endScale must be greater than 0 (got {scale})")));
    }
    Ok((twist != 0.0 || scale != 1.0).then_some((twist.to_radians(), scale)))
}

fn at(p: DVec3) -> String {
    let r = |v: f64| (v * 100.0).round() / 100.0 + 0.0;
    format!("({}, {}, {})", r(p.x), r(p.y), r(p.z))
}

/// The path, starting at the end the profile stands at.
fn from_profile(wire: &Shape, profile: &Shape, plane: &Frame) -> FResult<Path> {
    let path = Path::new(wire).ok_or_else(|| Fail::msg("Sweep: the curves of the path branch, draw one line."))?;
    if path.closed {
        return Err(Fail::msg("Sweep: a closed path has no end to twist or scale towards, open it first."));
    }
    let lost = || Fail::msg("Sweep: the path has a point without a direction, redraw its curves.");
    for legs in path.legs.windows(2) {
        let ((p, a), (_, b)) = (legs[0].at(1.0).ok_or_else(lost)?, legs[1].at(0.0).ok_or_else(lost)?);
        if a.angle_between(b) > CORNER {
            return Err(Fail::msg(format!(
                "Sweep: the path has a sharp corner at {}. Round it to twist or scale the sweep.",
                at(p)
            )));
        }
    }
    let ends = [path.at(0.0).ok_or_else(lost)?, path.at(path.length).ok_or_else(lost)?];
    let away = |p: DVec3| kernel::distance_to_point(profile, p.into()).unwrap_or(f64::INFINITY);
    let last = away(ends[1].0) < away(ends[0].0);
    let (start, along) = ends[usize::from(last)];
    let normal = DVec3::from(plane.z).normalize_or_zero();
    let off = (start - DVec3::from(plane.origin)).dot(normal).abs();
    if off > AT_END {
        return Err(Fail::msg(format!(
            "Sweep: the profile has to stand at an end of the path to twist or scale it, it is {} away.",
            mm(off)
        )));
    }
    if along.dot(normal).abs() < CORNER {
        return Err(Fail::msg("Sweep: the path starts within the plane of the profile, it has to leave it."));
    }
    Ok(if last { path.reversed() } else { path })
}

/// Where one row of the skin puts the profile: turned, sized and carried from `from`.
struct Place {
    turn: DMat3,
    from: DVec3,
    to: DVec3,
}

impl Place {
    fn at(&self, p: DVec3) -> DVec3 {
        self.to + self.turn * (p - self.from)
    }

    fn rows(&self) -> [f64; 12] {
        let (m, d) = (self.turn.transpose(), self.at(DVec3::ZERO));
        let row = |v: DVec3, d: f64| [v.x, v.y, v.z, d];
        let all = [row(m.x_axis, d.x), row(m.y_axis, d.y), row(m.z_axis, d.z)];
        std::array::from_fn(|i| all[i / 4][i % 4])
    }
}

/// Points close together on every curve of the profile.
pub(super) fn outline(profile: &Shape) -> Vec<DVec3> {
    const N: usize = 17;
    let ts: Vec<f64> = (0..N).map(|i| i as f64 / (N - 1) as f64).collect();
    let mut out = Vec::new();
    for edge in kernel::subshapes(profile, Kind::Edge) {
        let mut p = [0.0; 3 * N];
        if fq::FQ_edge_positions(edge.raw(), &ts, &mut p).is_ok() {
            out.extend(p.chunks_exact(3).map(DVec3::from_slice));
        }
    }
    out
}

/// A straight sweep that only grows, as flat and conical faces.
fn straight(profile: &Shape, from: DVec3, to: DVec3, scale: f64) -> FResult<Shape> {
    let grown = kernel::scaled(profile, [scale; 3], from.into(), true)?;
    let far = kernel::translated(&grown, (to - from).into())?;
    let mut out = Vec::new();
    for (a, b) in kernel::subshapes(profile, Kind::Face).iter().zip(kernel::subshapes(&far, Kind::Face)) {
        let mut skins = Vec::new();
        for (a, b) in kernel::face_wire_list(a)?.iter().zip(kernel::face_wire_list(&b)?) {
            skins.push(kernel::loft(&[kernel::face_from_wire(a)?, kernel::face_from_wire(&b)?])?);
        }
        let holes: Vec<&Shape> = skins[1..].iter().collect();
        out.push(if holes.is_empty() {
            skins[0].clone()
        } else {
            kernel::boolean_op(&skins[0], &holes, BoolKind::Cut)?
        });
    }
    Ok(kernel::compound(&out))
}

/// Where the rows of a skin along `path` stand, and which of them end a leg.
fn rows_along(path: &Path, twist: f64) -> (Vec<f64>, Vec<usize>) {
    let (mut stations, mut joints) = (vec![0.0], vec![0]);
    for leg in &path.legs {
        let bend = if leg.is_line() { 0.0 } else { leg.turned(64) };
        let turn = bend + twist.abs() * leg.length / path.length;
        let n = ((turn / STEP).ceil() as usize).max(if leg.is_line() { 1 } else { 8 });
        stations.extend((1..=n).map(|k| leg.from + leg.length * k as f64 / n as f64));
        joints.push(stations.len() - 1);
    }
    (stations, joints)
}

/// `profile`, standing at the start of a closed `path` without corners, once around and home the way it left. Two
/// halves that share their flat ends, for one skin cannot close on itself.
pub(super) fn around(profile: &Shape, path: &Path) -> FResult<Shape> {
    let lost = || Fail::msg("the path has a point without a direction");
    let (stations, mut joints) = rows_along(path, 0.0);
    let from = path.at(0.0).ok_or_else(lost)?.0;
    let carried = path.stations(&stations, true).ok_or_else(lost)?;
    let rows: Vec<[f64; 12]> =
        carried.into_iter().map(|(to, turn)| Place { turn: DMat3::from_quat(turn), from, to }.rows()).collect();
    let half = if joints.len() > 2 { joints[joints.len() / 2] } else { stations.len() / 2 };
    if !joints.contains(&half) {
        joints.insert(1, half);
    }
    let part = |from: usize, to: usize| {
        let ends: Vec<usize> = joints.iter().filter(|j| (from..=to).contains(*j)).map(|j| j - from).collect();
        kernel::sweep_rows(profile, &rows[from..=to], &stations[from..=to], &ends)
    };
    Ok(kernel::boolean_op(&part(0, half)?, &[&part(half, rows.len() - 1)?], BoolKind::Fuse)?)
}

pub(super) fn sweep(profile: &Shape, plane: &Frame, wire: &Shape, (twist, scale): (f64, f64)) -> FResult<Shape> {
    let path = from_profile(wire, profile, plane)?;
    let failed = || Fail::msg("Sweep: the kernel could not build this sweep. Try less twist or a smoother path.");
    let start = path.at(0.0).ok_or_else(failed)?.0;
    let line = path.legs.iter().all(|l| l.is_line());
    if line && twist == 0.0 {
        return straight(profile, start, path.at(path.length).ok_or_else(failed)?.0, scale);
    }
    let (stations, joints) = rows_along(&path, twist);
    let carried = path.stations(&stations, true).ok_or_else(failed)?;
    let mut places = Vec::with_capacity(stations.len());
    for (s, (to, turn)) in stations.iter().zip(carried) {
        let (along, share) = (path.at(*s).ok_or_else(failed)?.1, s / path.length);
        let turn = DMat3::from_quat(DQuat::from_axis_angle(along, twist * share) * turn);
        places.push(Place { turn: turn * (1.0 + (scale - 1.0) * share), from: start, to });
    }
    let (points, normal) = (outline(profile), DVec3::from(plane.z));
    let forward = path.at(0.0).ok_or_else(failed)?.1.dot(normal).signum();
    for w in places.windows(2) {
        let way = (w[0].turn * normal + w[1].turn * normal) * forward;
        if points.iter().any(|p| (w[1].at(*p) - w[0].at(*p)).dot(way) <= 0.0) {
            return Err(Fail::msg(format!(
                "Sweep: the profile folds over itself where the path bends at {}. Make the profile smaller or the bend wider.",
                at(w[0].to)
            )));
        }
    }
    let rows: Vec<[f64; 12]> = places.iter().map(Place::rows).collect();
    kernel::sweep_rows(profile, &rows, &stations, &joints).map_err(|_| failed())
}
