//! Rib and web: a wall grown from open sketch lines past the part, of which only the room between the lines and the
//! first surface of the part is kept and joined.

use fundacad_core::schema::{Rib, RibKind};
use glam::DVec3;
use opencascade::boolean_op::BooleanKind;
use opencascade::primitives::Shape;

use super::hollow::{self, Hollow, Wall};
use super::sketch::require;
use super::split::raw_boolean;
use super::thin::{self, Chain, El, P};
use super::{boolean, extent};
use crate::builder::{py_g, Ctx, FResult, Fail};
use crate::kernel::{self, Frame, Kind};

/// How far off the sketch plane a line looks for the part, so a sketch lying on a face does not graze it.
const LOOK_IN: f64 = 1e-3;

const NEVER_MEETS: &str = "the line never meets the part, draw it so its ends point at the part";

/// How a refusal of an open room ends, `either_way` adds what to do about it.
const OPEN: &str = "the part is open on the far side";

const FILLS_HOLE: &str = "The wall fills a hole it passes over.";

const LEAVES_OUT: &str = "A line has no floor under it and makes no wall";
const LINE_INSIDE: &str = "A line lies inside the part, there is nothing to fill";
const STOPS_SHORT: &str = "Depth ends above the floor under a line, so that line makes no wall";
const BURIED: &str = "lies inside the part, there is nothing to fill";

/// The wanted wall, read once.
struct Spec<'a> {
    web: bool,
    word: &'static str,
    plane: Frame,
    tol: f64,
    inside: f64,
    outside: f64,
    chains: Vec<Chain<'a>>,
}

fn v(a: [f64; 3]) -> DVec3 {
    DVec3::from(a)
}

impl Spec<'_> {
    fn normal(&self) -> DVec3 {
        v(self.plane.z)
    }

    fn vector(&self, d: P) -> DVec3 {
        v(self.plane.x) * d[0] + v(self.plane.y) * d[1]
    }

    /// The point `lift` off the sketch plane over `p`.
    fn at(&self, p: P, lift: f64) -> DVec3 {
        v(self.plane.origin) + self.vector(p) + self.normal() * lift
    }

    /// The middle of the wall over `p` on element `el` of `chain`.
    fn middle(&self, chain: &Chain, el: &El, p: P) -> DVec3 {
        if !self.web {
            return self.at(p, (self.inside - self.outside) / 2.0);
        }
        let (dl, dr) = thin::sides_of(chain, self.inside, self.outside);
        self.at(thin::add(p, thin::mul(thin::left(el.tangent_at(p)), (dl - dr) / 2.0)), 0.0)
    }

    /// Places along each element of a chain, clear of its ends, in the middle of the wall.
    fn samples(&self, chain: &Chain) -> Vec<DVec3> {
        const PER_ELEMENT: usize = 9;
        let mut out = Vec::new();
        for l in &chain.links {
            for k in 0..PER_ELEMENT {
                let p = l.el.along((k as f64 + 0.5) / PER_ELEMENT as f64);
                out.push(self.middle(chain, &l.el, p));
            }
        }
        out
    }

    /// The way across the wall where it passes `p`, of the line nearest to it.
    fn across(&self, p: DVec3) -> DVec3 {
        if !self.web {
            return self.normal();
        }
        let from = p - v(self.plane.origin);
        let p = [from.dot(v(self.plane.x)), from.dot(v(self.plane.y))];
        let els = self.chains.iter().flat_map(|c| &c.links).map(|l| &l.el);
        let near = els.min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)));
        near.map_or(DVec3::ZERO, |el| self.vector(thin::left(el.tangent_at(p))))
    }

    /// The line down the middle of the wall along each element of `chain`, `LOOK_IN` along `dir`.
    fn mid_lines(&self, chain: &Chain, dir: DVec3) -> FResult<Vec<Shape>> {
        let (dl, dr) = if self.web { thin::sides_of(chain, self.inside, self.outside) } else { (0.0, 0.0) };
        let lift = if self.web { 0.0 } else { (self.inside - self.outside) / 2.0 };
        let shift = (self.normal() * lift + dir * LOOK_IN).to_array();
        let mut out = Vec::new();
        for l in &chain.links {
            let el = thin::offset_el(l, (dl - dr) / 2.0)?;
            out.push(kernel::translated(&self.plane.locate(&el.edge()?)?, shift)?);
        }
        Ok(out)
    }
}

/// The bits of `lines` in `solid`, or with `Cut` out of it.
fn bits(kind: BooleanKind, lines: &[Shape], solid: &Shape) -> FResult<Vec<Shape>> {
    let mut out = Vec::new();
    for l in lines {
        out.extend(raw_boolean(kind, l, solid)?);
    }
    out.retain(|e| kernel::length(e) > LOOK_IN);
    Ok(out)
}

/// Whether one of the lines `mid` has nothing but the hole `h` to fill, which `healed` has closed. `fitted` gives them
/// without what runs on past the part.
fn drawn_in(
    h: &Hollow,
    body: &Shape,
    healed: &Shape,
    mid: &[Vec<Shape>],
    fitted: &dyn Fn() -> FResult<Vec<Vec<Shape>>>,
) -> FResult<bool> {
    let mut short = None;
    for (i, line) in mid.iter().enumerate() {
        if !line.iter().any(|e| h.near(e)) {
            continue;
        }
        let open = bits(BooleanKind::Cut, line, body)?;
        if !bits(BooleanKind::Common, &open, healed)?.iter().any(|e| h.near(e)) {
            continue;
        }
        if bits(BooleanKind::Cut, &open, healed)?.is_empty() {
            return Ok(true);
        }
        if short.is_none() {
            short = Some(fitted()?);
        }
        let short = short.as_ref().map_or(line, |s| &s[i]);
        if bits(BooleanKind::Cut, short, healed)?.is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// How far along `dir` from `from` the first bit of `body` lies, 0 from inside it.
pub(super) fn meets(body: &Shape, from: DVec3, dir: DVec3, far: f64) -> FResult<Option<f64>> {
    let to = from + dir * far;
    let (low, high) = (from.min(to), from.max(to));
    if kernel::coarse_bbox(body).is_some_and(|b| (0..3).any(|k| low[k] > b[k + 3] || high[k] < b[k])) {
        return Ok(None);
    }
    let up = dir.any_orthonormal_vector();
    let ray = Frame::new(from.to_array(), dir.to_array(), up.to_array())
        .locate(&kernel::edge_line([0.0, 0.0], [far, 0.0])?)?;
    let inside = raw_boolean(BooleanKind::Common, &ray, body)?;
    let first = inside
        .iter()
        .filter_map(|e| Some((e, kernel::edge_eval(e, 0.0)?.1)))
        .flat_map(|(e, range)| range.map(|t| kernel::edge_eval(e, t)))
        .flatten()
        .map(|(p, _)| (v(p) - from).dot(dir))
        .fold(f64::INFINITY, f64::min);
    Ok(first.is_finite().then_some(first.max(0.0)))
}

/// The size of everything in play, the part and the lines.
fn span(spec: &Spec, body: &Shape) -> f64 {
    let o = spec.at(spec.chains[0].links[0].el.a(), 0.0);
    let part = extent::corners(body).map(|c| c.distance(o)).fold(0.0, f64::max);
    let ends = spec.chains.iter().flat_map(|c| &c.links).map(|l| spec.at(l.el.b(), 0.0).distance(o));
    ends.fold(part, f64::max) + spec.inside + spec.outside
}

/// Whether a chain's end lies on another curve, which it then ends at.
fn ends_on_a_curve(spec: &Spec, chain: usize, p: P) -> bool {
    let near = spec.tol * 100.0;
    spec.chains.iter().enumerate().any(|(i, c)| {
        let n = c.links.len();
        c.links.iter().enumerate().any(|(j, l)| {
            let own_end = i == chain && ((j == 0 && l.el.a() == p) || (j + 1 == n && l.el.b() == p));
            !own_end && l.el.distance(p) <= near
        })
    })
}

/// How many places across a web tell where the part is.
const ACROSS: usize = 5;

/// The place `k` of `ACROSS` across a wall `dl` left and `dr` right of its line, `inset` of its width in from its sides.
fn place(k: usize, dl: f64, dr: f64, inset: f64) -> f64 {
    (dl + dr) * (inset + (1.0 - 2.0 * inset) * k as f64 / (ACROSS - 1) as f64) - dr
}

/// Takes off the end of a web's line that runs on past the part, up to where the whole width of the wall has the part
/// under it. A line with none of it under stays as it is.
fn shorten(spec: &Spec, chain: &mut Chain, end: usize, body: &Shape, dir: DVec3, far: f64) -> FResult<()> {
    const STEPS: usize = 32;
    let (dl, dr) = thin::sides_of(chain, spec.inside, spec.outside);
    let stands = |el: &El, s: f64| -> FResult<bool> {
        let p = el.along(s);
        let across = thin::left(el.tangent_at(p));
        for k in 0..ACROSS {
            let from = spec.at(thin::add(p, thin::mul(across, place(k, dl, dr, 1e-6))), 0.0);
            if meets(body, from, dir, far)?.is_none() {
                return Ok(false);
            }
        }
        Ok(true)
    };
    let n = chain.links.len();
    for i in 0..n {
        let at = if end == 0 { i } else { n - 1 - i };
        let el = chain.links[at].el;
        let s = |k: f64| if end == 0 { k } else { 1.0 - k };
        for k in 0..=STEPS {
            if !stands(&el, s(k as f64 / STEPS as f64))? {
                continue;
            }
            if k > 0 {
                let (mut off, mut on) = ((k - 1) as f64 / STEPS as f64, k as f64 / STEPS as f64);
                while (on - off) * el.length() > 1e-8 {
                    let mid = (off + on) / 2.0;
                    if stands(&el, s(mid))? {
                        on = mid;
                    } else {
                        off = mid;
                    }
                }
                if end == 0 {
                    chain.links[at].el.set_a(el.along(s(on)));
                } else {
                    chain.links[at].el.set_b(el.along(s(on)));
                }
            }
            if end == 0 {
                chain.links.drain(..at);
            } else {
                chain.links.truncate(at + 1);
            }
            return Ok(());
        }
    }
    Ok(())
}

/// The web's lines with each free end that stops short of the part lengthened along its tangent, until the whole
/// width of the wall is inside, and with `trim` each that runs on past it shortened.
fn fitted<'a>(spec: &Spec<'a>, body: &Shape, dir: DVec3, far: f64, trim: bool) -> FResult<Vec<Chain<'a>>> {
    let mut out = Vec::new();
    for (i, chain) in spec.chains.iter().enumerate() {
        let (dl, dr) = thin::sides_of(chain, spec.inside, spec.outside);
        let width = dl + dr;
        let last = chain.links.len() - 1;
        let mut by = [0.0; 2];
        let mut fit = chain.longer([0.0; 2]);
        for (end, by) in by.iter_mut().enumerate() {
            let el = &chain.links[if end == 0 { 0 } else { last }].el;
            let (p, sign) = if end == 0 { (el.a(), -1.0) } else { (el.b(), 1.0) };
            if ends_on_a_curve(spec, i, p) {
                continue;
            }
            let t = el.tangent_at(p);
            let ahead = spec.vector(thin::mul(t, sign));
            let look = |across: f64| -> FResult<Option<f64>> {
                let from = spec.at(thin::add(p, thin::mul(thin::left(t), across)), 0.0) + dir * LOOK_IN;
                meets(body, from, ahead, far)
            };
            if look((dl - dr) / 2.0)?.is_none() {
                if trim {
                    shorten(spec, &mut fit, end, body, dir, far)?;
                }
                continue;
            }
            let mut most: f64 = 0.0;
            for k in 0..ACROSS {
                most = most.max(look(place(k, dl, dr, 1e-3))?.unwrap_or(0.0));
            }
            if most > 0.0 {
                *by = most + width * 0.02 + LOOK_IN;
            }
        }
        out.push(fit.longer(by));
    }
    Ok(out)
}

fn grown_web(spec: &Spec, body: &Shape, dir: DVec3, far: f64, depth: Option<f64>, trim: bool) -> FResult<Shape> {
    let mut walls = Vec::new();
    for chain in fitted(spec, body, dir, far, trim)? {
        let (dl, dr) = thin::sides_of(&chain, spec.inside, spec.outside);
        walls.push(thin::open_wall(&chain, dl, dr, spec.tol)?);
    }
    let travel = depth.unwrap_or(2.0 * far);
    let flat = spec.plane.locate(&thin::fused(&walls, "")?)?;
    flat_prism(&flat, dir * travel)
}

fn flat_prism(flat: &Shape, d: DVec3) -> FResult<Shape> {
    let solids: Vec<Shape> =
        kernel::subshapes(flat, Kind::Face).iter().map(|f| kernel::prism(f, d.to_array())).collect::<Result<_, _>>()?;
    Ok(kernel::compound(&solids))
}

/// The two ways a rib can fill from a chain in the sketch plane, square to the line between its ends: the hollow side
/// first, for a straight run the one up the sketch, so the way it was drawn does not matter.
fn rib_ways(chain: &Chain) -> FResult<[P; 2]> {
    let (a, b) = (chain.links[0].el, chain.links[chain.links.len() - 1].el);
    let chord = thin::unit(thin::sub(b.b(), a.a()));
    if thin::dot(a.tangent_at(a.a()), chord) < 0.05 || thin::dot(b.tangent_at(b.b()), chord) < 0.05 {
        return Err(Fail::msg(format!(
            "the ends of curve {} turn back on themselves, a rib needs a line that runs from one side of the part to the other",
            chain.links[0].curve
        )));
    }
    let (l, r) = thin::sides_of(chain, 1.0, 0.0);
    let mut first = thin::mul(thin::left(chord), l - r);
    let down = if first[1].abs() > 1e-9 { first[1] < 0.0 } else { first[0] < 0.0 };
    if down && thin::runs_straight(chain) {
        first = thin::mul(first, -1.0);
    }
    Ok([first, thin::mul(first, -1.0)])
}

/// A rib's line runs on past the part at both ends, so a part that falls away behind the end leaves no gap.
fn grown_rib(spec: &Spec, chain: &Chain, way: P, far: f64, depth: Option<f64>) -> FResult<Shape> {
    let long = chain.longer([2.0 * far; 2]);
    let (a, b) = (long.links[0].el.a(), long.links[long.links.len() - 1].el.b());
    let shift = thin::mul(way, depth.unwrap_or(4.0 * far));
    let (a2, b2) = (thin::add(a, shift), thin::add(b, shift));
    let mut outline: Vec<El> = long.links.iter().map(|l| l.el).collect();
    outline.push(El::Line { a: b, b: b2 });
    if depth.is_some() {
        outline.extend(long.links.iter().rev().map(|l| l.el.reversed().moved(shift)));
    } else {
        outline.push(El::Line { a: b2, b: a2 });
    }
    outline.push(El::Line { a: a2, b: a });
    let n = spec.normal();
    let flat = spec.plane.locate(&thin::face_of(&outline, spec.tol, chain.links[0].curve)?)?;
    let flat = kernel::translated(&flat, (n * -spec.outside).to_array())?;
    flat_prism(&flat, n * (spec.inside + spec.outside))
}

fn inside(s: &Shape, p: DVec3, tol: f64) -> bool {
    kernel::point_inside(s, p.to_array(), tol)
}

/// The rooms a wall fills, and whether one of them is a hole it should have left open.
#[derive(Default)]
struct Filled {
    rooms: Vec<Shape>,
    hole: bool,
    /// The curves that make no wall beside others that do.
    left_out: Vec<(LeftOut, String)>,
}

#[derive(Clone, Copy, PartialEq)]
enum LeftOut {
    NoFloor,
    Buried,
    Short,
}

/// Whether a room touches the part, or stands over a closed hole with nothing under it.
fn stands(body: &Shape, room: &Shape) -> FResult<bool> {
    let merged = kernel::serial_bool(body, &[room], kernel::BoolKind::Fuse)?;
    Ok(kernel::count(&merged, Kind::Solid) <= kernel::count(body, Kind::Solid))
}

/// The web's lines apart, those whose walls touch together.
fn groups<'a>(spec: &Spec<'a>) -> FResult<Vec<Spec<'a>>> {
    let mut out: Vec<(Vec<Chain<'a>>, Vec<Shape>)> = Vec::new();
    for chain in &spec.chains {
        let (dl, dr) = thin::sides_of(chain, spec.inside, spec.outside);
        let (mut chains, mut walls) = (vec![chain.longer([0.0; 2])], vec![thin::open_wall(chain, dl, dr, spec.tol)?]);
        let wall = walls[0].clone();
        let mut apart = Vec::new();
        for (c, w) in out {
            let mut touch = false;
            for other in &w {
                touch =
                    touch || (boxes_meet(&wall, other) && !raw_boolean(BooleanKind::Common, &wall, other)?.is_empty());
            }
            if touch {
                chains.extend(c);
                walls.extend(w);
            } else {
                apart.push((c, w));
            }
        }
        apart.push((chains, walls));
        out = apart;
    }
    Ok(out.into_iter().map(|(chains, _)| Spec { chains, ..*spec }).collect())
}

/// What is left of the wall `grow` makes for a part between its lines `chains` and `body`. `grow` also takes whether what
/// runs on past the part is left out, only known once its holes are closed. With `sink` a room over nothing but a hole
/// goes down into it.
fn filled(
    spec: &Spec,
    body: &Shape,
    dir: DVec3,
    chains: &[Chain],
    far: f64,
    sink: bool,
    grow: &dyn Fn(&Shape, bool) -> FResult<Shape>,
) -> FResult<Filled> {
    let starts: Vec<Vec<DVec3>> = chains.iter().map(|c| spec.samples(c)).collect();
    let mid: Vec<Vec<Shape>> = chains.iter().map(|c| spec.mid_lines(c, dir)).collect::<Result<_, _>>()?;
    // A sample tells most rooms at once, one the line crosses between two samples takes the line itself.
    let runs_in = |i: usize, room: &Shape| -> FResult<bool> {
        Ok(starts[i].iter().any(|p| inside(room, *p + dir * LOOK_IN, 1e-6))
            || (mid[i].iter().any(|e| boxes_meet(e, room)) && !bits(BooleanKind::Common, &mid[i], room)?.is_empty()))
    };
    let rooms = |part: &Shape, caps: &[Shape], trim: bool| -> FResult<Vec<Shape>> {
        let tools: Vec<&Shape> = std::iter::once(part).chain(caps).collect();
        let whole = kernel::serial_bool(&grow(part, trim)?, &tools, kernel::BoolKind::Cut)?;
        let mut out = Vec::new();
        for r in kernel::subshapes(&whole, Kind::Solid) {
            for i in 0..chains.len() {
                if runs_in(i, &r)? {
                    out.push(r);
                    break;
                }
            }
        }
        Ok(out)
    };
    let wall = Wall {
        dir,
        thickness: spec.inside + spec.outside,
        across: &|p| spec.across(p),
        drawn_in: &|h, healed| {
            drawn_in(h, body, healed, &mid, &|| match spec.web {
                true => fitted(spec, healed, dir, far, true)?.iter().map(|c| spec.mid_lines(c, dir)).collect(),
                false => Ok(mid.clone()),
            })
        },
        wide: 4.0 * far,
    };
    let sealed = hollow::sealed(body, &wall, &|part, caps| rooms(part, caps, false))?;
    let part_box = kernel::bbox(body);
    let mut done = vec![false; chains.len()];
    let mut open = false;
    let mut kept = Vec::new();
    for room in rooms(&sealed.body, &sealed.caps, true)? {
        if !closed_in(&room, part_box, spec) {
            open = true;
            continue;
        }
        for (i, done) in done.iter_mut().enumerate() {
            *done = *done || runs_in(i, &room)?;
        }
        kept.push(room);
    }
    if let Some(i) = done.iter().position(|d| !d) {
        open = open || rooms(&sealed.body, &sealed.caps, false)?.iter().any(|r| !closed_in(r, part_box, spec));
        return Err(Fail::msg(if open {
            format!("the wall from curve {} has no closed room to fill, {OPEN}", chains[i].links[0].curve)
        } else {
            format!("curve {} {BURIED}", chains[i].links[0].curve)
        }));
    }
    let mut out = Filled { hole: sealed.fills, ..Filled::default() };
    for room in kept {
        if !sink || stands(body, &room)? {
            out.hole = out.hole || sealed.slots.iter().any(|h| h.lines(&room));
            out.rooms.push(room);
            continue;
        }
        let deep = hollow::sealed(body, &Wall { drawn_in: &|h, _| Ok(h.under(&room)), ..wall }, &|part, caps| {
            rooms(part, caps, false)
        })?;
        for r in rooms(&deep.body, &deep.caps, true)? {
            if closed_in(&r, part_box, spec)
                && !raw_boolean(BooleanKind::Common, &r, &room)?.is_empty()
                && stands(body, &r)?
            {
                out.hole = true;
                out.rooms.push(r);
            }
        }
    }
    Ok(out)
}

fn boxes_meet(a: &Shape, b: &Shape) -> bool {
    let (Some(a), Some(b)) = (kernel::bbox(a), kernel::bbox(b)) else { return false };
    (0..3).all(|k| a[k] <= b[k + 3] && b[k] <= a[k + 3])
}

/// Whether a room stays by the part and its lines, one open on the far side runs on to the end of the grown wall.
fn closed_in(room: &Shape, part: Option<[f64; 6]>, spec: &Spec) -> bool {
    let (Some(r), Some(mut b)) = (kernel::bbox(room), part) else { return false };
    let lines = spec.chains.iter().flat_map(|c| &c.links).flat_map(|l| [l.el.a(), l.el.mid(), l.el.b()]);
    for p in lines.map(|p| spec.at(p, 0.0)) {
        for k in 0..3 {
            b[k] = b[k].min(p[k]);
            b[k + 3] = b[k + 3].max(p[k]);
        }
    }
    let pad = spec.inside + spec.outside + 1.0;
    (0..3).all(|k| r[k] >= b[k] - pad && r[k + 3] <= b[k + 3] + pad)
}

/// The body the lines reach: the one named, else for a web the first below a line, for a rib the one both ends of
/// the first line point at soonest.
fn target(ctx: &Ctx, f: &Rib, spec: &Spec, dirs: [DVec3; 2]) -> FResult<usize> {
    if let Some(id) = f.body.as_deref().filter(|b| !b.is_empty()) {
        let i = ctx.find_body(id).ok_or_else(|| {
            extent::missing(format!(
                "no body called {id} exists at this point in the timeline, check the ids against the last build."
            ))
        })?;
        return if ctx.bodies[i].scan { Err(ctx.scan_refusal(i, "a rib or web")) } else { Ok(i) };
    }
    let mut best: Option<(f64, usize)> = None;
    for (i, b) in ctx.bodies.iter().enumerate() {
        if b.scan || ctx.hidden_bodies.contains(&b.id) || kernel::count(b.shape(), Kind::Solid) == 0 {
            continue;
        }
        if let Some(d) = how_far(spec, b.shape(), dirs)? {
            if best.map_or(true, |(bd, _)| d < bd) {
                best = Some((d, i));
            }
        }
    }
    best.map(|b| b.1).ok_or_else(|| Fail::msg(NEVER_MEETS))
}

/// How far the lines are from `body`, `None` when they do not reach it.
fn how_far(spec: &Spec, body: &Shape, dirs: [DVec3; 2]) -> FResult<Option<f64>> {
    let far = 2.0 * span(spec, body) + 1.0;
    if spec.web {
        let mut best: Option<f64> = None;
        for p in spec.chains.iter().flat_map(|c| spec.samples(c)) {
            for d in dirs {
                if let Some(hit) = meets(body, p, d, far)? {
                    best = Some(best.map_or(hit, |b| b.min(hit)));
                }
            }
        }
        return Ok(best);
    }
    Ok(rib_line(spec, &spec.chains[0], body, far)?.map(|(_, d)| d))
}

/// The middle of each stretch of a rib's line that runs inside `body`, in order, with the element it is on.
fn crossings(spec: &Spec, chain: &Chain, body: &Shape) -> FResult<Vec<(usize, P)>> {
    let lift = (spec.normal() * ((spec.inside - spec.outside) / 2.0)).to_array();
    let mut out = Vec::new();
    for (i, l) in chain.links.iter().enumerate() {
        let edge = kernel::translated(&spec.plane.locate(&l.el.edge()?)?, lift)?;
        let mut on: Vec<(f64, P)> = Vec::new();
        for e in raw_boolean(BooleanKind::Common, &edge, body)? {
            let Some((_, [t0, t1])) = kernel::edge_eval(&e, 0.0) else { continue };
            let Some((p, _)) = kernel::edge_eval(&e, (t0 + t1) / 2.0) else { continue };
            let from = v(p) - v(spec.plane.origin);
            let p = [from.dot(v(spec.plane.x)), from.dot(v(spec.plane.y))];
            let mut run = l.el;
            run.set_b(p);
            on.push((run.length(), p));
        }
        on.sort_by(|a, b| a.0.total_cmp(&b.0));
        out.extend(on.into_iter().map(|(_, p)| (i, p)));
    }
    Ok(out)
}

/// A rib's line as it meets `body` and how far its ends are from it. An end with nothing ahead has run past the part
/// and is brought back into the last stretch of it the line crosses. `None` when the line does not meet it.
fn rib_line<'a>(spec: &Spec, chain: &Chain<'a>, body: &Shape, far: f64) -> FResult<Option<(Chain<'a>, f64)>> {
    let ahead = rib_ends(spec, chain, body, far)?;
    let mut most = ahead.iter().flatten().fold(0.0, |a: f64, b| a.max(*b));
    let mut line = chain.longer([0.0; 2]);
    if ahead.iter().all(Option::is_some) {
        return Ok(Some((line, most)));
    }
    let on = crossings(spec, chain, body)?;
    let (Some(&(i, first)), Some(&(j, last))) = (on.first(), on.last()) else { return Ok(None) };
    if ahead[0].is_none() && ahead[1].is_none() && on.len() == 1 {
        return Ok(None);
    }
    if ahead[1].is_none() {
        most = most.max(thin::len(thin::sub(line.links[line.links.len() - 1].el.b(), last)));
        line.links.truncate(j + 1);
        line.links[j].el.set_b(last);
    }
    if ahead[0].is_none() {
        most = most.max(thin::len(thin::sub(line.links[0].el.a(), first)));
        line.links.drain(..i);
        line.links[0].el.set_a(first);
    }
    let buried = spec.samples(&line).iter().all(|p| inside(body, *p, 1e-6));
    Ok((!buried).then_some((line, most)))
}

/// How far each end of a rib's line is from the part along the line.
fn rib_ends(spec: &Spec, chain: &Chain, body: &Shape, far: f64) -> FResult<[Option<f64>; 2]> {
    let (a, b) = (chain.links[0].el, chain.links[chain.links.len() - 1].el);
    let back = spec.vector(thin::mul(a.tangent_at(a.a()), -1.0));
    let on = spec.vector(b.tangent_at(b.b()));
    Ok([meets(body, spec.middle(chain, &a, a.a()), back, far)?, meets(body, spec.middle(chain, &b, b.b()), on, far)?])
}

/// The rooms filled the way the feature asks, `fill` takes a way and a depth. On its own a wall goes whichever way has a
/// closed room with no depth set, the first if both have, and `flip` takes the other. A refusal names the flip only when
/// that would build.
fn either_way(flip: bool, depth: Option<f64>, fill: &dyn Fn(usize, Option<f64>) -> FResult<Filled>) -> FResult<Filled> {
    let hint = |e: Fail, what: &str| match e {
        Fail::Value { message, code } if message.ends_with(OPEN) => {
            Fail::Value { message: format!("{message}. {what}"), code }
        }
        e => e,
    };
    let mut own = 0;
    let mut rooms = fill(0, None);
    if rooms.is_err() {
        let other = fill(1, None);
        if other.is_err() {
            return rooms.map_err(|e| hint(e, "Move the line"));
        }
        (own, rooms) = (1, other);
    }
    match (flip, depth) {
        (true, _) => fill(1 - own, depth).map_err(|e| hint(e, "Turn Flip off, or move the line")),
        (false, Some(_)) => fill(own, depth),
        (false, None) => rooms,
    }
}

pub fn handle(ctx: &mut Ctx, f: &Rib) -> FResult {
    let entry = require(ctx, &f.sketch, f.kind.as_str())?;
    let (web, word) = match f.kind {
        RibKind::Rib => (false, "rib"),
        RibKind::Web => (true, "web"),
        ref other => return Err(Fail::msg(format!("rib kind {:?} is not rib or web", other.as_str()))),
    };
    let thickness = ctx.val(&f.thickness)?;
    if !(thickness.is_finite() && thickness > 0.0) {
        return Err(Fail::msg(format!("a {word} needs a thickness greater than 0, it has {}", py_g(thickness))));
    }
    let (inside, outside) = thin::one_width(thickness, f.side.as_deref()).ok_or_else(|| {
        Fail::msg(format!("{word} side {:?} is not one of center, inside or outside", f.side.as_deref().unwrap_or("")))
    })?;
    let depth = f.depth.as_ref().map(|d| ctx.val(d)).transpose()?;
    if let Some(d) = depth.filter(|d| !(d.is_finite() && *d > 0.0)) {
        return Err(Fail::msg(format!("a {word} needs a depth greater than 0, it has {}", py_g(d))));
    }
    let names = thin::names(entry);
    let picked = thin::chosen(entry, &f.sketch, f.curves.as_deref(), &format!("a {word}"))?;
    let found = thin::links(entry, &names, &picked, &format!("a {word} follows lines and arcs"))?;
    let chains: Vec<Chain> = thin::chains(found.links, found.tol * 10.0).into_iter().filter(|c| !c.closed).collect();
    if chains.is_empty() {
        return Err(Fail::msg(format!("sketch {} has only closed areas, a {word} follows an open line", f.sketch)));
    }
    let spec = Spec { web, word, plane: entry.plane, tol: found.tol, inside, outside, chains };
    let n = spec.normal();
    let target = target(ctx, f, &spec, [-n, n])?;
    let body = ctx.bodies[target].shape().clone();
    let far = 2.0 * span(&spec, &body) + 10.0 * thickness + 10.0;
    let flip = f.flip.unwrap_or(false);

    let mut joined = false;
    let Filled { rooms, hole, left_out } = if spec.web {
        let grown = |spec: &Spec, k: usize, depth: Option<f64>, sink: bool| {
            let dir = [-n, n][k];
            let mut reached = false;
            for p in spec.chains.iter().flat_map(|c| spec.samples(c)) {
                reached = reached || meets(&body, p, dir, far)?.is_some();
            }
            if !reached {
                return Err(Fail::msg(NEVER_MEETS));
            }
            let grow = |part: &Shape, trim: bool| grown_web(spec, part, dir, far, depth, trim);
            filled(spec, &body, dir, &spec.chains, far, sink, &grow)
        };
        let whole = either_way(flip, depth, &|k, depth| grown(&spec, k, depth, false));
        joined = match &whole {
            Ok(w) => boolean::join_flush(ctx, &f.id, target, &w.rooms)?,
            Err(_) => false,
        };
        if joined {
            whole?
        } else {
            // One line that cannot build does not take the others with it.
            let alone = groups(&spec)?;
            let apart = either_way(flip, depth, &|k, depth| {
                let mut all = Filled::default();
                let mut why = None;
                for group in &alone {
                    match grown(group, k, depth, true) {
                        Ok(one) if !one.rooms.is_empty() => {
                            all.rooms.extend(one.rooms);
                            all.hole |= one.hole;
                        }
                        Err(e) if !matches!(e, Fail::Value { .. }) => return Err(e),
                        other => {
                            let cause = match &other {
                                Err(Fail::Value { message, .. }) if message.ends_with(BURIED) => LeftOut::Buried,
                                // It has a wall with no depth set, so the depth is what stops it.
                                _ if depth.is_some()
                                    && grown(group, k, None, true).is_ok_and(|f| !f.rooms.is_empty()) =>
                                {
                                    LeftOut::Short
                                }
                                _ => LeftOut::NoFloor,
                            };
                            all.left_out.extend(group.chains.iter().map(|c| (cause, c.links[0].curve.to_owned())));
                            why = why.or(other.err());
                        }
                    }
                }
                match why {
                    Some(e) if all.rooms.is_empty() => Err(e),
                    _ => Ok(all),
                }
            });
            match apart {
                Ok(all) if !all.rooms.is_empty() => all,
                Err(e) if !matches!(e, Fail::Value { .. }) => return Err(e),
                _ => whole?,
            }
        }
    } else {
        let mut all = Filled::default();
        for chain in &spec.chains {
            let Some((chain, _)) = rib_line(&spec, chain, &body, far)? else {
                return Err(Fail::msg(NEVER_MEETS));
            };
            let ways = rib_ways(&chain)?;
            let one = either_way(flip, depth, &|k, depth| {
                let dir = spec.vector(ways[k]);
                filled(&spec, &body, dir, std::slice::from_ref(&chain), far, false, &|_, _| {
                    grown_rib(&spec, &chain, ways[k], far, depth)
                })
            })?;
            all.rooms.extend(one.rooms);
            all.hole |= one.hole;
        }
        all
    };
    if !joined && !boolean::join_flush(ctx, &f.id, target, &rooms)? {
        return Err(Fail::msg(format!("the {} does not touch the part, {NEVER_MEETS}", spec.word)));
    }
    for (cause, code, said) in [
        (LeftOut::NoFloor, "wallLeavesLineOut", LEAVES_OUT),
        (LeftOut::Buried, "wallLineInside", LINE_INSIDE),
        (LeftOut::Short, "wallStopsShort", STOPS_SHORT),
    ] {
        let curves: Vec<&str> = left_out.iter().filter(|l| l.0 == cause).map(|l| l.1.as_str()).collect();
        if !curves.is_empty() {
            ctx.advise(&f.id, code, format!("{said}: {}.", curves.join(", ")));
        }
    }
    if hole {
        ctx.advise(&f.id, "wallFillsHole", FILLS_HOLE.to_owned());
    }
    Ok(())
}
