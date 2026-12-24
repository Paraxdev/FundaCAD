//! Rib and web: a wall grown from open sketch lines past the part, of which only the room between the lines and the
//! first surface of the part is kept and joined.

use fundacad_core::schema::{Rib, RibKind};
use glam::DVec3;
use opencascade::boolean_op::BooleanKind;
use opencascade::primitives::Shape;
use opencascade::select_access::{self as sa, SurfaceType};

use super::face_anchor::cylinder_axis;
use super::sketch::require;
use super::split::{raw_boolean, split_by, split_by_plane};
use super::thin::{self, Chain, El, P};
use super::{boolean, extent};
use crate::builder::{py_g, Ctx, FResult, Fail};
use crate::kernel::{self, Frame, Kind};
use crate::select::entity::{edges_of, FaceEnt};

/// How near two points of kernel results must lie to be the same place.
const TOUCH: f64 = 1e-4;

/// How far off the sketch plane a line looks for the part, so a sketch lying on a face does not graze it.
const LOOK_IN: f64 = 1e-3;

const NEVER_MEETS: &str = "the line never meets the part, draw it so its ends point at the part";

/// How a refusal of an open room ends, `either_way` adds what to do about it.
const OPEN: &str = "the part is open on the far side";

/// The wanted wall, read once.
struct Spec<'a> {
    web: bool,
    word: &'static str,
    plane: Frame,
    tol: f64,
    inside: f64,
    outside: f64,
    depth: Option<f64>,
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
}

/// The wall grown past the part, with what tells its long sides from its ends.
struct Grown {
    solid: Shape,
    /// The short closing edges of a web's flat wall, at the sketch.
    caps: Vec<[DVec3; 2]>,
}

/// How far along `dir` from `from` the first bit of `body` lies, 0 from inside it.
fn meets(body: &Shape, from: DVec3, dir: DVec3, far: f64) -> FResult<Option<f64>> {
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

/// The web's lines with each free end that stops short of the part lengthened along its tangent, until the whole
/// width of the wall is inside.
fn lengthened<'a>(spec: &Spec<'a>, body: &Shape, dir: DVec3, far: f64) -> FResult<Vec<Chain<'a>>> {
    let mut out = Vec::new();
    for (i, chain) in spec.chains.iter().enumerate() {
        let (dl, dr) = thin::sides_of(chain, spec.inside, spec.outside);
        let width = dl + dr;
        let last = chain.links.len() - 1;
        let mut by = [0.0; 2];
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
                continue;
            }
            const ACROSS: usize = 5;
            let mut most: f64 = 0.0;
            for k in 0..ACROSS {
                let inset = width * (0.001 + 0.998 * k as f64 / (ACROSS - 1) as f64);
                most = most.max(look(inset - dr)?.unwrap_or(0.0));
            }
            if most > 0.0 {
                *by = most + width * 0.02 + LOOK_IN;
            }
        }
        out.push(chain.longer(by));
    }
    Ok(out)
}

fn grown_web(spec: &Spec, body: &Shape, dir: DVec3, far: f64) -> FResult<Grown> {
    let mut walls = Vec::new();
    let mut caps = Vec::new();
    for chain in lengthened(spec, body, dir, far)? {
        let (dl, dr) = thin::sides_of(&chain, spec.inside, spec.outside);
        let (wall, ends) = thin::open_wall(&chain, dl, dr, spec.tol)?;
        walls.push(wall);
        caps.extend(ends.map(|c| c.map(|p| spec.at(p, 0.0))));
    }
    let travel = spec.depth.unwrap_or(2.0 * far);
    let flat = spec.plane.locate(&thin::fused(&walls, "")?)?;
    let solids = flat_prism(&flat, dir * travel)?;
    Ok(Grown { solid: solids, caps })
}

fn flat_prism(flat: &Shape, d: DVec3) -> FResult<Shape> {
    let solids: Vec<Shape> =
        kernel::subshapes(flat, Kind::Face).iter().map(|f| kernel::prism(f, d.to_array())).collect::<Result<_, _>>()?;
    Ok(kernel::compound(&solids))
}

/// The two ways a rib can fill from a chain in the sketch plane, square to the line between its ends.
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
    let left = thin::mul(thin::left(chord), l - r);
    Ok([left, thin::mul(left, -1.0)])
}

/// A rib's line runs on past the part at both ends, so a part that falls away behind the end leaves no gap.
fn grown_rib(spec: &Spec, chain: &Chain, way: P, far: f64) -> FResult<Grown> {
    let long = chain.longer([2.0 * far; 2]);
    let (a, b) = (long.links[0].el.a(), long.links[long.links.len() - 1].el.b());
    let shift = thin::mul(way, spec.depth.unwrap_or(4.0 * far));
    let (a2, b2) = (thin::add(a, shift), thin::add(b, shift));
    let mut outline: Vec<El> = long.links.iter().map(|l| l.el).collect();
    outline.push(El::Line { a: b, b: b2 });
    if spec.depth.is_some() {
        outline.extend(long.links.iter().rev().map(|l| l.el.reversed().moved(shift)));
    } else {
        outline.push(El::Line { a: b2, b: a2 });
    }
    outline.push(El::Line { a: a2, b: a });
    let n = spec.normal();
    let flat = spec.plane.locate(&thin::face_of(&outline, spec.tol, chain.links[0].curve)?)?;
    let flat = kernel::translated(&flat, (n * -spec.outside).to_array())?;
    Ok(Grown { solid: flat_prism(&flat, n * (spec.inside + spec.outside))?, caps: Vec::new() })
}

/// The long side faces of a grown wall, the ones a hole's edge may be cut short by.
fn long_sides(spec: &Spec, grown: &Grown, dir: DVec3) -> Vec<Shape> {
    let near = |f: &Shape, p: DVec3| kernel::distance_to_point(f, p.to_array()).is_some_and(|d| d <= TOUCH);
    let wall = |f: &Shape| {
        let n = kernel::face_normal_mid(f).map_or(DVec3::ZERO, v);
        if spec.web {
            n.dot(dir).abs() < 1e-6 && !grown.caps.iter().any(|[a, b]| near(f, *a) && near(f, *b))
        } else {
            n.dot(spec.normal()).abs() > 1.0 - 1e-6
        }
    };
    kernel::subshapes(&grown.solid, Kind::Face).into_iter().filter(wall).collect()
}

/// The pieces of `room` parted by the whole surface `face` lies on, `None` when that surface is neither flat nor
/// a cylinder or does not cross it.
fn parted(room: &Shape, face: &FaceEnt, far: f64) -> FResult<Option<Vec<Shape>>> {
    let pieces = match face.surface {
        SurfaceType::Plane => {
            let (o, n) = (face.centroid(), face.normal());
            let ahead = extent::corners(room).map(|c| (c - o).dot(n));
            let (low, high) = ahead.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), d| (l.min(d), h.max(d)));
            if low > -TOUCH || high < TOUCH {
                return Ok(None);
            }
            let (above, below) = split_by_plane(room, o, n, n.any_orthonormal_vector())?;
            above.into_iter().chain(below).collect()
        }
        SurfaceType::Cylinder => {
            let Some((o, axis, r)) = cylinder_axis(&face.shape) else { return Ok(None) };
            let axis = axis.normalize_or_zero();
            let mid = o + axis * (face.centroid() - o).dot(axis);
            let long = 12.0 * far;
            let bar = kernel::make_cylinder(r, long)?;
            let bar_mid = kernel::center_of_mass(&bar).map_or(DVec3::ZERO, v);
            let frame = Frame::new(mid.to_array(), axis.any_orthonormal_vector().to_array(), axis.to_array());
            split_by(room, &frame.locate(&kernel::translated(&bar, (-bar_mid).to_array())?)?)?
        }
        _ => return Ok(None),
    };
    Ok((pieces.len() > 1).then_some(pieces))
}

/// Whether the piece that `f` bounds, on the surface of `front`, lies on the part's side of it.
fn behind(front: &FaceEnt, f: &FaceEnt) -> bool {
    let axis = cylinder_axis(&front.shape);
    let out = |f: &FaceEnt| match axis {
        Some((o, axis, _)) => {
            let (from, axis) = (f.centroid() - o, axis.normalize_or_zero());
            f.normal().dot(from - axis * from.dot(axis))
        }
        None => f.normal().dot(front.normal()),
    };
    out(front) * out(f) > 0.0
}

/// A face two pieces share, by where it is.
fn same_face(a: &FaceEnt, b: &FaceEnt) -> bool {
    a.centroid().distance(b.centroid()) <= TOUCH && (a.area - b.area).abs() <= TOUCH * a.area.max(1.0)
}

/// `room` without what lies behind the mouth of a hole or pocket in `front`, a face of the part the wall lands on. A
/// mouth is a stretch of `front`'s surface with the face itself on every edge the wall's long sides do not cut, and the
/// part's side behind it: the round of a filleted corner runs on through the open room, which is no mouth.
fn without_holes(
    room: Shape,
    front: &FaceEnt,
    sides: &[Shape],
    starts: &[DVec3],
    tol: f64,
    far: f64,
) -> FResult<Shape> {
    let Some(pieces) = parted(&room, front, far)? else { return Ok(room) };
    let on = |s: &Shape, p: DVec3| kernel::distance_to_point(s, p.to_array()).is_some_and(|d| d <= TOUCH);
    let mut shared: Vec<Vec<FaceEnt>> = Vec::new();
    for p in &pieces {
        let mut own = Vec::new();
        for f in kernel::subshapes(p, Kind::Face) {
            let f = FaceEnt::new(f)?;
            let at_front =
                edges_of(&f.shape)?.iter().all(|e| sa::surface_distance(&front.shape, e.mid.to_array()) <= TOUCH);
            if at_front && sa::surface_distance(&front.shape, f.centroid().to_array()) <= TOUCH {
                own.push(f);
            }
        }
        shared.push(own);
    }
    let mut kept: Vec<bool> = pieces.iter().map(|p| starts.iter().any(|s| inside(p, *s, tol))).collect();
    if !kept.contains(&true) {
        return Ok(room);
    }
    let mut sealed = false;
    let mut todo: Vec<usize> = (0..pieces.len()).filter(|&i| kept[i]).collect();
    while let Some(i) = todo.pop() {
        for k in 0..pieces.len() {
            if kept[k] {
                continue;
            }
            for f in &shared[i] {
                let Some(g) = shared[k].iter().find(|g| same_face(f, g)) else { continue };
                let mut rims = 0;
                let mut mouth = behind(front, g);
                for e in edges_of(&f.shape)? {
                    let m = e.mid;
                    if on(&front.shape, m) {
                        rims += 1;
                    } else if !sides.iter().any(|s| on(s, m)) {
                        mouth = false;
                    }
                }
                if mouth && rims > 0 {
                    sealed = true;
                } else {
                    kept[k] = true;
                    todo.push(k);
                    break;
                }
            }
        }
    }
    if !sealed || kept.iter().all(|k| *k) {
        return Ok(room);
    }
    let kept: Vec<&Shape> = pieces.iter().zip(&kept).filter(|(_, k)| **k).map(|(p, _)| p).collect();
    match kept.as_slice() {
        [one] => Ok((*one).clone()),
        [first, rest @ ..] => Ok(kernel::serial_bool(first, rest, kernel::BoolKind::Fuse)?),
        [] => Ok(room),
    }
}

fn inside(s: &Shape, p: DVec3, tol: f64) -> bool {
    kernel::point_inside(s, p.to_array(), tol)
}

/// What is left of a grown wall between its lines and the part, for the lines that start at `starts` (one list per
/// line, each with the line's name).
fn filled(
    spec: &Spec,
    grown: &Grown,
    body: &Shape,
    dir: DVec3,
    starts: &[(&str, Vec<DVec3>)],
    far: f64,
) -> FResult<Vec<Shape>> {
    let sides = long_sides(spec, grown, dir);
    let tol = 1e-6;
    let fronts: Vec<FaceEnt> = kernel::subshapes(body, Kind::Face)
        .into_iter()
        .map(FaceEnt::new)
        .collect::<FResult<Vec<_>>>()?
        .into_iter()
        .filter(|f| match f.surface {
            SurfaceType::Plane => f.normal().dot(dir) < -1e-6,
            SurfaceType::Cylinder => true,
            _ => false,
        })
        .collect();
    let mut rooms = Vec::new();
    let mut open = false;
    let whole = kernel::serial_bool(&grown.solid, &[body], kernel::BoolKind::Cut)?;
    let part_box = kernel::bbox(body);
    let mut done = vec![false; starts.len()];
    for room in kernel::subshapes(&whole, Kind::Solid) {
        let own: Vec<(usize, DVec3)> = starts
            .iter()
            .enumerate()
            .flat_map(|(i, (_, ps))| ps.iter().map(move |p| (i, *p + dir * LOOK_IN)))
            .filter(|(_, p)| inside(&room, *p, tol))
            .collect();
        if own.is_empty() {
            continue;
        }
        let points: Vec<DVec3> = own.iter().map(|(_, p)| *p).collect();
        let mut room = room;
        for front in &fronts {
            if touches(&room, &front.shape) {
                room = without_holes(room, front, &sides, &points, tol, far)?;
            }
        }
        if !closed_in(&room, part_box, spec) {
            open = true;
            continue;
        }
        for (i, _) in own {
            done[i] = true;
        }
        rooms.push(room);
    }
    if let Some(i) = done.iter().position(|d| !d) {
        return Err(Fail::msg(if open {
            format!("the wall from curve {} has no closed room to fill, {OPEN}", starts[i].0)
        } else {
            format!("curve {} lies inside the part, there is nothing to fill", starts[i].0)
        }));
    }
    Ok(rooms)
}

fn touches(a: &Shape, b: &Shape) -> bool {
    let (Some(p), Some(q)) = (kernel::bbox(a), kernel::bbox(b)) else { return false };
    if (0..3).any(|k| p[k] > q[k + 3] + TOUCH || q[k] > p[k + 3] + TOUCH) {
        return false;
    }
    crate::inspect::min_distance(a, b).is_some_and(|(d, _, _)| d <= TOUCH)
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
            on.push((if let El::Arc { .. } = run { run.sweep() } else { thin::len(thin::sub(p, run.a())) }, p));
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

/// The rooms filled the way the feature asks. On its own a wall fills whichever way has a closed room, the inside
/// first, and `flip` takes the other. A refusal names the flip only when that would build.
fn either_way(flip: bool, fill: &dyn Fn(usize) -> FResult<Vec<Shape>>) -> FResult<Vec<Shape>> {
    let hint = |e: Fail, what: &str| match e {
        Fail::Value { message, code } if message.ends_with(OPEN) => {
            Fail::Value { message: format!("{message}. {what}"), code }
        }
        e => e,
    };
    let unflip = "Turn Flip off, or move the line";
    match (fill(0), flip) {
        (Ok(rooms), false) => Ok(rooms),
        (Ok(_), true) => fill(1).map_err(|e| hint(e, unflip)),
        (Err(first), flip) => match (fill(1), flip) {
            (Ok(rooms), false) => Ok(rooms),
            (Ok(_), true) => Err(hint(first, unflip)),
            (Err(_), _) => Err(hint(first, "Move the line")),
        },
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
    let spec = Spec { web, word, plane: entry.plane, tol: found.tol, inside, outside, depth, chains };
    let n = spec.normal();
    let target = target(ctx, f, &spec, [-n, n])?;
    let body = ctx.bodies[target].shape().clone();
    let far = 2.0 * span(&spec, &body) + 10.0 * thickness + 10.0;
    let flip = f.flip.unwrap_or(false);

    let rooms = if spec.web {
        either_way(flip, &|k| {
            let dir = [-n, n][k];
            let starts: Vec<(&str, Vec<DVec3>)> =
                spec.chains.iter().map(|c| (c.links[0].curve, spec.samples(c))).collect();
            let mut reached = false;
            for p in starts.iter().flat_map(|s| &s.1) {
                reached |= meets(&body, *p, dir, far)?.is_some();
            }
            if !reached {
                return Err(Fail::msg(NEVER_MEETS));
            }
            filled(&spec, &grown_web(&spec, &body, dir, far)?, &body, dir, &starts, far)
        })?
    } else {
        let mut rooms = Vec::new();
        for chain in &spec.chains {
            let Some((chain, _)) = rib_line(&spec, chain, &body, far)? else {
                return Err(Fail::msg(NEVER_MEETS));
            };
            let ways = rib_ways(&chain)?;
            let starts = [(chain.links[0].curve, spec.samples(&chain))];
            rooms.extend(either_way(flip, &|k| {
                let dir = spec.vector(ways[k]);
                filled(&spec, &grown_rib(&spec, &chain, ways[k], far)?, &body, dir, &starts, far)
            })?);
        }
        rooms
    };
    if !boolean::join_flush(ctx, &f.id, target, &rooms)? {
        return Err(Fail::msg(format!("the {} does not touch the part, {NEVER_MEETS}", spec.word)));
    }
    Ok(())
}
