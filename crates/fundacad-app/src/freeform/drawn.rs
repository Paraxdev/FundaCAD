//! Freeform bodies that start from a finished sketch: an area raised or turned, or a pipe along its lines.

use std::collections::HashMap;

use fundacad_client::Doc;
use fundacad_core::freeform::{within_limit, MAX_FACES};
use fundacad_freeform::profile::{self, Loop, Need, P2};
use fundacad_freeform::{tube, Cage, P3};
use fundacad_sketch::geom::coinc_key;
use glam::{DVec2, DVec3};

use super::start::{Form, Start};
use crate::sketch::areas::{self, Area};
use crate::sketch::plane::Plane;
use crate::sketch::{regions, Editor};

pub const NO_AREA: &str = "freeform.refused.noArea";
pub const NO_LINE: &str = "freeform.refused.noLine";
pub const NO_AXIS: &str = "freeform.refused.noAxis";
pub const TOO_LARGE: &str = "freeform.refused.tooLarge";
pub const TOO_FEW: &str = "freeform.refused.tooFew";
const PINCHED: &str = "freeform.refused.pinchedPoint";

/// More sides of one area than anybody would look through for an axis.
const MOST_SIDES: usize = 24;
/// What a drawn arc never turns by from one step to the next, so both ends of a straight side turn further.
const SIDE_TURN: f64 = 0.11;

/// What one sketch has to start from, its largest areas and longest lines first.
pub struct Drawn {
    pub id: String,
    pub name: String,
    plane: Plane,
    pub areas: Vec<Area>,
    /// Lines joined where their ends meet, a closed one repeats its first point.
    pub paths: Vec<Vec<DVec2>>,
    construction: Vec<[DVec2; 2]>,
}

/// Which sketch, which of its areas or lines and which axis, each counted from zero.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct From {
    pub sketch: usize,
    pub piece: usize,
    pub axis: usize,
}

/// An axis and what it is called: a kind of `sketch.mirror.axis` and a number where there may be several.
#[derive(Clone, Debug, PartialEq)]
pub struct Axis {
    pub kind: &'static str,
    pub number: usize,
    from: DVec2,
    along: DVec2,
    /// Square to it, to the side the area is on.
    out: DVec2,
}

/// What the card offers beside the shape that is chosen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offer {
    pub sketches: Vec<(usize, String)>,
    pub pieces: usize,
    pub axes: Vec<(&'static str, usize)>,
}

fn length(line: &[DVec2]) -> f64 {
    line.windows(2).map(|w| w[0].distance(w[1])).sum()
}

fn flat(line: &[DVec2]) -> Vec<P2> {
    line.iter().map(|p| p.to_array()).collect()
}

fn extent(line: &[DVec2]) -> DVec2 {
    let (lo, hi) = line.iter().fold((DVec2::MAX, DVec2::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    hi - lo
}

/// Joins open lines wherever two ends meet and no third one does.
fn joined(lines: Vec<Vec<DVec2>>) -> Vec<Vec<DVec2>> {
    let place = |p: DVec2| coinc_key(p.x, p.y);
    let shut = |l: &[DVec2]| place(l[0]) == place(l[l.len() - 1]);
    let mut at: HashMap<_, Vec<usize>> = HashMap::new();
    for (i, l) in lines.iter().enumerate().filter(|(_, l)| !shut(l)) {
        at.entry(place(l[0])).or_default().push(i);
        at.entry(place(l[l.len() - 1])).or_default().push(i);
    }
    let mut used = vec![false; lines.len()];
    let mut out = Vec::new();
    for i in 0..lines.len() {
        if std::mem::replace(&mut used[i], true) {
            continue;
        }
        let mut line = lines[i].clone();
        for _ in 0..2 {
            while !shut(&line) {
                let end = place(line[line.len() - 1]);
                let Some(&next) = at[&end].iter().find(|&&j| at[&end].len() == 2 && !used[j]) else { break };
                used[next] = true;
                let mut more = lines[next].clone();
                if place(more[0]) != end {
                    more.reverse();
                }
                line.extend(more.into_iter().skip(1));
            }
            line.reverse();
        }
        if shut(&line) {
            line.pop();
            line.push(line[0]);
        }
        out.push(line);
    }
    out
}

fn read(doc: &Doc, e: &Editor) -> Drawn {
    let mut areas = areas::of_outlines(&e.feature, e.plane, &e.regions());
    areas.sort_by(|a, b| size(b).total_cmp(&size(a)));
    let found = e.arrangement();
    let copies = &found.copies;
    let mut skip = e.construction_ids();
    skip.extend(copies.construction.iter().cloned());
    let shapes: Vec<_> = e.solved.entities.iter().chain(&copies.entities).cloned().collect();
    let mut lines: Vec<Vec<DVec2>> = regions::curves(&shapes, &skip).into_iter().map(|(l, _)| l).collect();
    let polygons = e.polygons().into_iter().chain(copies.polygons.iter().cloned());
    lines.extend(polygons.filter(|(id, _)| !skip.contains(id)).map(|(_, mut p)| {
        p.extend(p.first().copied());
        p
    }));
    lines.retain(|l| length(l) > 1e-6);
    let mut paths = joined(lines);
    for p in paths.iter_mut().filter(|p| p.len() == 3 && p[0] == p[2]) {
        // The same line drawn twice.
        p.pop();
    }
    // One that only runs there and back leads nowhere.
    paths.retain(|p| profile::need(&flat(p), shut(p), &|_, _| false).usual > 0);
    paths.sort_by(|a, b| length(b).total_cmp(&length(a)));
    let construction = e.solved.entities.iter().filter(|x| e.is_construction(x.id()));
    let construction = construction.filter_map(|x| x.as_line_seg());
    let construction = construction.map(|(a, b)| [DVec2::new(a.x, a.y), DVec2::new(b.x, b.y)]);
    let construction = construction.filter(|[a, b]| a.distance(*b) > 1e-9).collect();
    let name = crate::timeline::labels::name_of(doc, &e.feature);
    Drawn { id: e.feature.clone(), name, plane: e.plane, areas, paths, construction }
}

fn size(a: &Area) -> f64 {
    let ring = |l: &[DVec2]| profile::area(&flat(l)).abs();
    ring(&a.outline) - a.holes.iter().map(|h| ring(h)).sum::<f64>()
}

/// Every sketch of the document that has anything to start from, the hidden ones too.
pub fn all(doc: &Doc) -> Vec<Drawn> {
    let sketches = areas::shown_editors(doc, true, None).map(|e| read(doc, &e));
    sketches.filter(|d| !d.areas.is_empty() || !d.paths.is_empty()).collect()
}

impl Drawn {
    /// The axes that leave the whole area on one side.
    fn axes(&self, piece: usize) -> Vec<Axis> {
        let Some(area) = self.areas.get(piece) else { return Vec::new() };
        let line = |kind, number, [a, b]: [DVec2; 2]| axis(kind, number, a, b, &area.outline);
        let drawn = self.construction.iter().enumerate().map(|(i, l)| line("construction", i + 1, *l));
        let own = [line("y", 0, [DVec2::ZERO, DVec2::Y]), line("x", 0, [DVec2::ZERO, DVec2::X])];
        let sides = sides(&area.outline).into_iter().enumerate().map(|(i, l)| line("line", i + 1, l));
        drawn.chain(own).chain(sides).flatten().collect()
    }
}

fn axis(kind: &'static str, number: usize, a: DVec2, b: DVec2, outline: &[DVec2]) -> Option<Axis> {
    let along = (b - a).normalize();
    let off = outline.iter().map(|p| (*p - a).dot(along.perp()));
    let (lo, hi) = off.fold((f64::MAX, f64::MIN), |(lo, hi), d| (lo.min(d), hi.max(d)));
    let slack = extent(outline).length() * 1e-6;
    let out = if lo >= -slack {
        along.perp()
    } else if hi <= slack {
        -along.perp()
    } else {
        return None;
    };
    Some(Axis { kind, number, from: a, along, out })
}

/// The straight sides of an outline, without the steps of its arcs.
fn sides(outline: &[DVec2]) -> Vec<[DVec2; 2]> {
    let n = outline.len();
    let turn = |i: usize| {
        let (a, b, c) = (outline[(i + n - 1) % n], outline[i], outline[(i + 1) % n]);
        (b - a).angle_to(c - b).abs()
    };
    let bends: Vec<usize> = (0..n).filter(|&i| turn(i) > 1e-6).collect();
    let ends = (0..bends.len()).map(|k| (bends[k], bends[(k + 1) % bends.len()]));
    let straight = ends.filter(|&(a, b)| a != b && turn(a) > SIDE_TURN && turn(b) > SIDE_TURN);
    straight.map(|(a, b)| [outline[a], outline[b]]).take(MOST_SIDES).collect()
}

/// The area as a turned body sees it, how far each point is from the axis and where along it.
fn seen(a: &Axis, line: &[DVec2]) -> Vec<P2> {
    let slack = extent(line).length() * 1e-6;
    let off = |p: DVec2| (p - a.from).dot(a.out);
    line.iter().map(|p| [if off(*p) <= slack { 0.0 } else { off(*p) }, (*p - a.from).dot(a.along)]).collect()
}

/// Whether `form` cannot be made there, by what is missing.
fn missing(form: Form, d: &Drawn, piece: usize) -> Option<&'static str> {
    match form {
        Form::Extrusion if d.areas.len() <= piece => Some(NO_AREA),
        Form::Revolution if d.areas.len() <= piece => Some(NO_AREA),
        Form::Revolution if d.axes(piece).is_empty() => Some(NO_AXIS),
        Form::Pipe if d.paths.len() <= piece => Some(NO_LINE),
        _ => None,
    }
}

/// `form` from the sketch wished for, else from the last one it can be made of.
pub fn start(form: Form, wish: Option<From>, all: &[Drawn]) -> Result<Start, &'static str> {
    let mut why = if form == Form::Pipe { NO_LINE } else { NO_AREA };
    let own = |from: From| wish.is_some_and(|w| w.sketch == from.sketch);
    let wished = wish.into_iter().chain(wish.map(|w| From { sketch: w.sketch, ..From::default() }));
    let others = (0..all.len()).rev().map(|sketch| From { sketch, ..From::default() });
    for from in wished.chain(others) {
        // Another sketch is no help where the one wished for only lacks an axis.
        if why == NO_AXIS && wish.is_some() && !own(from) {
            break;
        }
        let Some(d) = all.get(from.sketch) else { continue };
        // The largest area may lie across every axis while a smaller one does not.
        let pieces = (from.piece..d.areas.len().max(d.paths.len())).take(if wish == Some(from) { 1 } else { 50 });
        for piece in pieces {
            match missing(form, d, piece) {
                None => return with(Start::new(form), From { piece, ..from }, all),
                Some(NO_AXIS) => why = NO_AXIS,
                Some(_) => {}
            }
        }
    }
    Err(why)
}

/// The first of a sketch's areas or lines the form can be made of.
pub fn piece(form: Form, d: &Drawn) -> usize {
    (0..d.areas.len().min(50)).find(|&k| missing(form, d, k).is_none()).unwrap_or(0)
}

/// The height or thickness that suits an area or a line, zero where the form takes neither.
fn suits(form: Form, d: &Drawn, piece: usize) -> f64 {
    let size = match (form, d.paths.get(piece), d.areas.get(piece)) {
        (Form::Pipe, Some(line), _) => {
            let (all, size) = (length(line), extent(line));
            (all / 12.0).min(size.max_element() / 6.0).min(room(line) * 0.8).max(all / 200.0)
        }
        (Form::Extrusion, _, Some(a)) => {
            let size = extent(&a.outline);
            (size.x * size.y).sqrt() / 2.0
        }
        _ => return 0.0,
    };
    crate::sketch::grid::nice_step(size)
}

/// How near a line comes to another stretch of itself, leaving out what lies near because it is on the way.
fn room(line: &[DVec2]) -> f64 {
    const STEPS: usize = 96;
    let all = length(line);
    let way = profile::walk(&flat(line), STEPS, shut(line));
    let mut run = 0.0;
    let mut last = way.first().copied();
    let at: Vec<(DVec2, f64)> = way
        .iter()
        .map(|p| {
            run += last.replace(*p).map_or(0.0, |q| DVec2::from(q).distance(DVec2::from(*p)));
            (DVec2::from(*p), run)
        })
        .collect();
    let mut least = f64::MAX;
    for (i, (p, s)) in at.iter().enumerate() {
        for (q, t) in &at[i + 1..] {
            let between = if shut(line) { (t - s).min(all - (t - s)) } else { t - s };
            let gap = p.distance(*q);
            if between > 4.0 * gap {
                least = least.min(gap);
            }
        }
    }
    least
}

/// The same start on another area, line or axis. A new one brings the points it needs and the size that suits it,
/// unless another one was typed.
pub fn with(mut s: Start, from: From, all: &[Drawn]) -> Result<Start, &'static str> {
    let same = s.from == from && s.counts[0] != 0;
    let d = all.get(from.sketch).ok_or(NO_AREA)?;
    if let Some(why) = missing(s.form, d, from.piece) {
        return Err(why);
    }
    let suited = all.get(s.from.sketch).map_or(0.0, |was| suits(s.form, was, s.from.piece));
    if s.form != Form::Revolution && (s.sizes[0] == 0.0 || s.sizes[0] == suited) {
        s.sizes[0] = suits(s.form, d, from.piece);
    }
    s.from = from;
    let need = match s.form {
        Form::Pipe => {
            let line = &d.paths[from.piece];
            profile::need(&flat(line), shut(line), &|_, _| false)
        }
        _ => {
            let needs = rings(&s, d).into_iter().map(|r| profile::need(&r, true, &idle(&s)));
            needs.reduce(both).ok_or(NO_AREA)?
        }
    };
    (s.least, s.even) = (need.least, need.even);
    let count = if same { s.counts[0] } else { need.usual.min(s.most(0)) }.max(need.least);
    let paired = |n: usize| n + if need.even { n % 2 } else { 0 };
    s.counts[0] = paired(count);
    while !same && s.form != Form::Pipe && s.counts[0] < s.most(0) && loops(&s, d) == Err(TOO_FEW) {
        s.counts[0] = paired((s.counts[0] * 3 / 2).min(s.most(0)));
    }
    Ok(s)
}

fn both(a: Need, b: Need) -> Need {
    Need { least: a.least.max(b.least), usual: a.usual.max(b.usual), even: a.even || b.even }
}

fn shut(line: &[DVec2]) -> bool {
    line.len() > 3 && line[0].distance(line[line.len() - 1]) < 1e-6
}

/// The outline and the holes of the area, as the form reads them.
fn rings(s: &Start, d: &Drawn) -> Vec<Vec<P2>> {
    let a = &d.areas[s.from.piece];
    let all = std::iter::once(&a.outline).chain(&a.holes);
    match d.axes(s.from.piece).get(s.from.axis).filter(|_| s.form == Form::Revolution) {
        Some(axis) => all.map(|l| seen(axis, l)).collect(),
        None => all.map(|l| flat(l)).collect(),
    }
}

/// The outline and its holes with the points they get. One that is much simpler than the rest gets fewer.
fn loops(s: &Start, d: &Drawn) -> Result<Vec<Loop>, &'static str> {
    let idle = idle(s);
    let rings = rings(s, d);
    let needs: Vec<Need> = rings.iter().map(|r| profile::need(r, true, &idle)).collect();
    let most = needs.iter().map(|n| n.usual).max().unwrap_or(0);
    let count = |n: &Need| {
        if n.usual * 3 >= most {
            s.counts[0]
        } else {
            (n.usual * s.counts[0]).div_ceil(most).max(n.least)
        }
    };
    let steps = s.counts[1].max(1);
    if needs.iter().map(count).sum::<usize>() * steps > MAX_FACES {
        return Err(TOO_LARGE);
    }
    let made = rings.iter().zip(&needs).map(|(r, n)| profile::trace(r, count(n), &idle));
    let made = made.collect::<Option<Vec<_>>>().ok_or(PINCHED)?;
    if profile::clashing(&made) {
        return Err(TOO_FEW);
    }
    Ok(made)
}

/// A side on the axis makes no faces in a whole turn, so it needs no points.
fn idle(s: &Start) -> impl Fn(P2, P2) -> bool {
    let whole = s.form == Form::Revolution && s.sizes[0] >= 360.0;
    move |a, b| whole && a[0] == 0.0 && b[0] == 0.0
}

/// The cage round its own middle, and where that is.
pub fn cage(s: &Start, all: &[Drawn]) -> Result<(Cage, P3), &'static str> {
    let d = all.get(s.from.sketch).ok_or(NO_AREA)?;
    if let Some(why) = missing(s.form, d, s.from.piece) {
        return Err(why);
    }
    let vec = |v: DVec2| d.plane.u * v.x + d.plane.v * v.y;
    let mut cage = match s.form {
        Form::Pipe => {
            let line = &d.paths[s.from.piece];
            if s.counts[0] * s.counts[1] > MAX_FACES {
                return Err(TOO_LARGE);
            }
            let way = profile::walk(&flat(line), s.counts[0], shut(line));
            let way: Vec<P3> = way.iter().map(|p| d.plane.to_3d(DVec2::from(*p)).to_array()).collect();
            tube(&way, s.sizes[0] / 2.0, s.counts[1], true)
        }
        _ => {
            let loops = loops(s, d)?;
            let (made, at, x, z) = if s.form == Form::Extrusion {
                (profile::extrude(&loops, s.sizes[0], s.counts[1]), DVec2::ZERO, d.plane.u, d.plane.n)
            } else {
                let axes = d.axes(s.from.piece);
                let axis = axes.get(s.from.axis).ok_or(NO_AXIS)?;
                (
                    profile::lathe(&loops, s.sizes[0].to_radians(), s.counts[1]),
                    axis.from,
                    vec(axis.out),
                    vec(axis.along),
                )
            };
            let mut made = made.ok_or(PINCHED)?;
            let (o, y) = (d.plane.to_3d(at), z.cross(x));
            made.map_points(|p| (o + x * p[0] + y * p[1] + z * p[2]).to_array());
            made
        }
    };
    if !within_limit(&cage.faces) {
        return Err(TOO_LARGE);
    }
    if cage.check().is_err() {
        return Err(PINCHED);
    }
    let ends = cage.points.iter().map(|p| DVec3::from(*p));
    let (lo, hi) = ends.fold((DVec3::MAX, DVec3::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)));
    let middle = ((lo + hi) / 2.0 * 1e4).round() / 1e4 + 0.0;
    cage.map_points(|p| (DVec3::from(p) - middle).to_array());
    Ok((cage, middle.to_array()))
}

pub fn offer(s: &Start, all: &[Drawn]) -> Offer {
    let Some(d) = all.get(s.from.sketch).filter(|_| s.form.drawn()) else { return Offer::default() };
    let usable = |d: &Drawn| if s.form == Form::Pipe { !d.paths.is_empty() } else { !d.areas.is_empty() };
    let sketches = all.iter().enumerate().filter(|(_, d)| usable(d)).map(|(i, d)| (i, d.name.clone())).collect();
    let axes = if s.form == Form::Revolution { d.axes(s.from.piece) } else { Vec::new() };
    Offer {
        sketches,
        pieces: if s.form == Form::Pipe { d.paths.len() } else { d.areas.len() },
        axes: axes.into_iter().map(|a| (a.kind, a.number)).collect(),
    }
}

#[cfg(test)]
#[path = "drawn_tests.rs"]
mod tests;
