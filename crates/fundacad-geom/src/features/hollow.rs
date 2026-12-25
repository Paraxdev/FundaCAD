//! The openings of a part a grown wall runs into: which are holes to keep open and which are cavities to fill, told by
//! the opening and the wall alone, never by how far a line runs over it.

use glam::DVec3;
use opencascade::boolean_op::BooleanKind;
use opencascade::primitives::Shape;
use opencascade::select_access::{untrimmed, SurfaceType};

use super::defeature::remove_features;
use super::resize;
use super::resize::surface::{concave, inner_point, inner_points, surf, Surf};
use super::rib::meets;
use super::split::{raw_boolean, split_by};
use crate::builder::FResult;
use crate::kernel::{self, Frame, Kind};
use crate::select::entity::{edges_of, FaceEnt};
use crate::topo::FaceAdjacency;

const TOUCH: f64 = 1e-4;

/// An opening up to this many wall thicknesses across the wall is a hole, a wider one a cavity.
const HOLE_WIDTHS: f64 = 3.0;

/// Where through a hollow's depth its outline is read, off the even places where parts tend to have a face.
const DEPTHS: [f64; 6] = [0.03, 0.17, 0.37, 0.57, 0.77, 0.97];

/// A hole or pocket the room runs into.
pub(super) struct Hollow {
    faces: Vec<Shape>,
    down: DVec3,
    /// The open space its walls close in all round, at each depth that has some, the shallowest first.
    outline: Vec<(DVec3, Shape)>,
    /// A point at the depth its walls end.
    low: DVec3,
}

/// What tells a hole from a cavity.
pub(super) struct Wall<'a> {
    pub dir: DVec3,
    pub thickness: f64,
    /// The way across the wall where it passes a point.
    pub across: &'a dyn Fn(DVec3) -> DVec3,
    /// Whether a line has only that hollow to fill, which the body given has closed.
    pub drawn_in: &'a dyn Fn(&Hollow, &Shape) -> FResult<bool>,
    /// Spans the whole body.
    pub wide: f64,
}

/// The part with its holes closed.
pub(super) struct Sealed {
    pub body: Shape,
    /// Holes that could not be closed, the wall fills them.
    pub fills: bool,
    /// What stops the wall at the far end of those that run right through.
    pub caps: Vec<Shape>,
    /// Slots and grooves that count as cavities only for how far they run across the wall.
    pub slots: Vec<Hollow>,
}

impl Hollow {
    /// Whether `s` reaches into the box round its walls.
    pub fn near(&self, s: &Shape) -> bool {
        let x = self.down.any_orthonormal_vector();
        [self.down, x, self.down.cross(x)].into_iter().all(|a| {
            let (low, high) = self.reach(a);
            kernel::axial_extent(s, self.low.to_array(), a.to_array()).is_some_and(|(l, h)| l < high && h > low)
        })
    }

    /// Whether `room` stands over it, on the lid that closes it.
    pub fn under(&self, room: &Shape) -> bool {
        let x = self.down.any_orthonormal_vector();
        [self.down, x, self.down.cross(x)].into_iter().all(|a| {
            let (low, high) = self.reach(a);
            kernel::axial_extent(room, self.low.to_array(), a.to_array())
                .is_some_and(|(l, h)| l < high + TOUCH && h > low - TOUCH)
        })
    }

    /// Whether a face of `room` lies on one of its walls.
    pub fn lines(&self, room: &Shape) -> bool {
        let skin = skin(room);
        self.faces.iter().any(|f| lined_by(&skin, f))
    }

    /// Whether no place in its mouth is wider than a hole may be, however far it runs. Measured the way it is widest, as
    /// a rib can look into it at a slant.
    fn is_slot(&self, body: &Shape, wall: &Wall) -> FResult<bool> {
        let half = HOLE_WIDTHS * wall.thickness / 2.0 + TOUCH;
        let mut mouths = self.mouth();
        let mut seen = vec![self.down];
        for face in &self.faces {
            for way in ways(face, self.down)? {
                if !seen.iter().any(|s| s.dot(way).abs() > 1.0 - 1e-6) {
                    seen.push(way);
                    for f in shallowest(&outline(body, &self.faces, way, wall.wide)?) {
                        // With the part in front of it this is the hollow seen from its side, no mouth.
                        let Some((p, _)) = inner_point(&f) else { continue };
                        if meets(body, p, -way, wall.wide)?.is_none() {
                            mouths.push(f);
                        }
                    }
                }
            }
        }
        for f in mouths {
            let rims: Vec<Shape> = edges_of(&f)?.into_iter().map(|e| e.shape).collect();
            let rims = kernel::compound(&rims);
            let room = |p: DVec3| kernel::distance_to_point(&rims, p.to_array()).unwrap_or(0.0);
            let mut spots: Vec<(f64, DVec3)> = inner_points(&f, 12).into_iter().map(|p| (room(p), p)).collect();
            spots.sort_by(|a, b| b.0.total_cmp(&a.0));
            let Some((_, n)) = inner_point(&f) else { continue };
            let x = n.any_orthonormal_vector();
            let y = n.cross(x);
            // Climbs from the best few spots, a step shorter than the way to the rim never leaves the mouth.
            for (mut most, mut p) in spots.into_iter().take(4) {
                let mut step = most * 0.9;
                while step > 1e-4 && most <= half {
                    let next = (0..8)
                        .map(|k| f64::from(k) * std::f64::consts::FRAC_PI_4)
                        .map(|a| p + (x * a.cos() + y * a.sin()) * step)
                        .map(|q| (room(q), q))
                        .max_by(|a, b| a.0.total_cmp(&b.0));
                    match next.filter(|n| n.0 > most) {
                        Some(n) => (most, p) = n,
                        None => step /= 2.0,
                    }
                    step = step.min(most * 0.9);
                }
                if most > half {
                    return Ok(false);
                }
            }
        }
        Ok(!self.outline.is_empty())
    }

    /// The open space where it starts.
    fn mouth(&self) -> Vec<Shape> {
        shallowest(&self.outline)
    }

    /// A point in the open space of the hollow.
    fn middle(&self) -> Option<DVec3> {
        match self.outline.first() {
            Some((_, f)) => inner_point(f).map(|(p, _)| p),
            None => {
                let (p, _) = inner_point(&self.faces[0])?;
                let (at, axis) = surf(&self.faces[0]).axis()?;
                Some(at + axis * (p - at).dot(axis))
            }
        }
    }

    fn holds(&self, p: DVec3) -> bool {
        self.faces.iter().any(|f| kernel::distance_to_point(f, p.to_array()).is_some_and(|d| d <= TOUCH))
    }

    fn is_hole(&self, body: &Shape, wall: &Wall) -> FResult<bool> {
        let Some(mid) = self.middle() else { return Ok(false) };
        let mouth = if self.outline.is_empty() { self.faces.clone() } else { self.mouth() };
        let width = kernel::axial_extent(&kernel::compound(&mouth), mid.to_array(), (wall.across)(mid).to_array());
        if width.is_some_and(|(a, b)| b - a <= HOLE_WIDTHS * wall.thickness + TOUCH) {
            return Ok(true);
        }
        self.bottomless(body, wall.wide)
    }

    /// Whether next to nothing lies under the hollow, so no wall can go down into it.
    fn bottomless(&self, body: &Shape, far: f64) -> FResult<bool> {
        let Some((deep, _)) = self.outline.last() else { return Ok(false) };
        let (mut hits, mut all) = (0, 0);
        for p in self.outline.iter().filter(|(o, _)| o == deep).flat_map(|(_, f)| inner_points(f, 6)) {
            let from = p + self.down * ((self.low - p).dot(self.down) + 10.0 * TOUCH);
            hits += usize::from(meets(body, from, self.down, far)?.is_some());
            all += 1;
        }
        Ok(hits * 5 < all)
    }

    /// Closes the far end, for a wall that has to fill the hollow.
    fn cap(&self, wide: f64) -> FResult<Shape> {
        // From where its walls still close all round, a rim that dips would let the wall out beside the cap.
        let from = self.outline.last().map_or(0.0, |(o, _)| (*o - self.low).dot(self.down));
        self.block(from, wide, TOUCH)
    }

    /// A block `wider` than the hollow on each side, `from` to `to` along it from where its walls end.
    fn block(&self, from: f64, to: f64, wider: f64) -> FResult<Shape> {
        let x = self.down.any_orthonormal_vector();
        let ((x0, x1), (y0, y1)) = (self.reach(x), self.reach(self.down.cross(x)));
        let sheet =
            kernel::face_rect((x0 + x1) / 2.0, (y0 + y1) / 2.0, x1 - x0 + 2.0 * wider, y1 - y0 + 2.0 * wider, 0.0)?;
        let at = Frame::new((self.low + self.down * from).to_array(), x.to_array(), self.down.to_array());
        Ok(kernel::prism(&at.locate(&sheet)?, (self.down * (to - from)).to_array())?)
    }

    /// More than its open space can hold, a face next to it may bulge over it. Measured the way it is widest, as a rib
    /// can look into it at a slant.
    fn most(&self, body: &Shape) -> FResult<f64> {
        let wide = 4.0 * kernel::bbox_diagonal(body);
        let mut seen: Vec<DVec3> = Vec::new();
        let mut most: f64 = 0.0;
        for f in &self.faces {
            for way in ways(f, self.down)? {
                if seen.iter().any(|s| s.dot(way).abs() > 1.0 - 1e-6) {
                    continue;
                }
                seen.push(way);
                let (top, low) = self.reach(way);
                let slices = outline(body, &self.faces, way, wide)?;
                let area = |at: DVec3| slices.iter().filter(|(o, _)| *o == at).map(|(_, f)| kernel::area(f)).sum();
                most = most.max(slices.iter().map(|(o, _)| area(*o)).fold(0.0, f64::max) * (low - top));
            }
        }
        if most == 0.0 {
            let x = self.down.any_orthonormal_vector();
            let ((x0, x1), (y0, y1)) = (self.reach(x), self.reach(self.down.cross(x)));
            let (top, low) = self.reach(self.down);
            most = (x1 - x0) * (y1 - y0) * (low - top);
        }
        Ok(2.0 * most)
    }

    /// How far its walls go along `a`, from where they end.
    fn reach(&self, a: DVec3) -> (f64, f64) {
        let walls = kernel::compound(&self.faces);
        kernel::axial_extent(&walls, self.low.to_array(), a.to_array()).unwrap_or((0.0, 0.0))
    }
}

/// Finds the rooms of the wall beside a part, with what else stops it.
type Rooms<'a> = dyn Fn(&Shape, &[Shape]) -> FResult<Vec<Shape>> + 'a;

/// `body` with every hole closed that the rooms `rooms` finds beside it run into.
pub(super) fn sealed(body: &Shape, wall: &Wall, rooms: &Rooms) -> FResult<Sealed> {
    let mut out = Sealed { body: body.clone(), fills: false, caps: Vec::new(), slots: Vec::new() };
    let mut settled: Vec<DVec3> = Vec::new();
    loop {
        let skin: Vec<(DVec3, DVec3)> = rooms(&out.body, &out.caps)?.iter().flat_map(skin).collect();
        let (mut holes, mut rest) = (Vec::new(), Vec::new());
        for h in entered(&out.body, &skin, wall.dir, wall.wide)? {
            if settled.iter().any(|p| h.holds(*p)) {
                continue;
            }
            let of = if h.is_hole(&out.body, wall)? { &mut holes } else { &mut rest };
            of.push(h);
        }
        if holes.is_empty() {
            for h in rest {
                if h.is_slot(&out.body, wall)? {
                    out.slots.push(h);
                }
            }
            return Ok(out);
        }
        let own = |h: &Hollow| inner_point(&h.faces[0]).map(|(p, _)| p);
        while !holes.is_empty() {
            let Some(healed) = closed(&out.body, &holes, wall.wide)? else {
                if holes.len() > 1 {
                    holes.truncate(1);
                    continue;
                }
                settled.extend(own(&holes[0]));
                out.fills = true;
                if holes[0].bottomless(&out.body, wall.wide)? {
                    out.caps.push(holes[0].cap(wall.wide)?);
                }
                break;
            };
            let (mut inside, mut over) = (Vec::new(), Vec::new());
            for h in holes {
                let of = if (wall.drawn_in)(&h, &healed)? { &mut inside } else { &mut over };
                of.push(h);
            }
            if inside.is_empty() {
                out.body = healed;
                break;
            }
            for h in &inside {
                settled.extend(own(h));
                out.fills = out.fills || !h.bottomless(&out.body, wall.wide)?;
            }
            holes = over;
        }
    }
}

/// `body` with `holes` closed, `None` when no way to do it gives a sound part.
fn closed(body: &Shape, holes: &[Hollow], wide: f64) -> FResult<Option<Shape>> {
    // The kernel's own way moves a spline a little, so the wall would not lie against the part.
    let spline = holes.iter().any(|h| mouths(body, h).0.iter().any(|f| matches!(surf(f), Surf::Other)));
    if let Some(healed) = if spline { None } else { without(body, holes) } {
        return Ok(Some(healed));
    }
    match holes {
        [one] => plugged(body, one, wide),
        _ => Ok(None),
    }
}

/// The walls of `hole` and the fillets round its mouths.
fn with_rims(adj: &FaceAdjacency, hole: &Hollow) -> Vec<Shape> {
    hole.faces.iter().cloned().chain(resize::rounded_rim(adj, &hole.faces)).collect()
}

/// The faces round the mouths of `hole` and the middles of the edges they meet it at.
fn mouths(body: &Shape, hole: &Hollow) -> (Vec<Shape>, Vec<DVec3>) {
    let adj = FaceAdjacency::new(body);
    let own = with_rims(&adj, hole);
    let mut fronts: Vec<Shape> = Vec::new();
    let mut rims: Vec<DVec3> = Vec::new();
    for f in &own {
        for (j, e) in adj.walk(adj.index_of(f)) {
            let front = adj.face(j);
            if j == 0 || adj.is_seam(&e) || own.iter().any(|h| h.is_same(&front)) {
                continue;
            }
            rims.extend(edges_of(&e).into_iter().flatten().map(|e| e.mid));
            if !fronts.iter().any(|g| g.is_same(&front)) {
                fronts.push(front);
            }
        }
    }
    (fronts, rims)
}

/// `body` with the open space of `hole` filled up to the whole surfaces of the faces round its mouths. For a skin the
/// kernel cannot grow over a hole, like a spline.
fn plugged(body: &Shape, hole: &Hollow, wide: f64) -> FResult<Option<Shape>> {
    let Some(middle) = hole.middle() else { return Ok(None) };
    let (top, _) = hole.reach(hole.down);
    let mut space = raw_boolean(BooleanKind::Cut, &hole.block(top - 1.0, 1.0, 1.0)?, body)?;
    let (fronts, rims) = mouths(body, hole);
    let holds = |s: &Shape| kernel::point_inside(s, middle.to_array(), 1e-6);
    for front in &fronts {
        let whole = match surf(front) {
            Surf::Other => untrimmed(front, wide),
            _ => match resize::whole_surface(front, wide) {
                Some(w) => Some(seam_away(&w, front, hole)?),
                None => None,
            },
        };
        let Some(whole) = whole else { return Ok(None) };
        let Some(own) = space.iter().find(|s| holds(s)) else { return Ok(None) };
        space = split_by(own, &whole)?;
        // Note: a cut by a whole torus can miss its underside, the same torus upside down finds it.
        if let Surf::Torus { dir, loc, .. } = surf(front) {
            let Some(own) = space.iter().find(|s| holds(s)) else { return Ok(None) };
            let over = kernel::rotated_about(&whole, loc.to_array(), dir.any_orthonormal_vector().to_array(), 180.0)?;
            space = split_by(own, &over)?;
        }
    }
    let Some(plug) = space.iter().find(|s| holds(s)) else { return Ok(None) };
    // One that reaches a rim nowhere, or a side of the block, is not the hole alone.
    let near = |p: &DVec3| kernel::distance_to_point(plug, p.to_array()).is_some_and(|d| d <= TOUCH);
    let x = hole.down.any_orthonormal_vector();
    let slim = [hole.down, x, hole.down.cross(x)].into_iter().all(|a| {
        let (low, high) = hole.reach(a);
        let got = kernel::axial_extent(plug, hole.low.to_array(), a.to_array());
        got.is_some_and(|(l, h)| l > low - 0.9 && h < high + 0.9)
    });
    if !slim || !rims.iter().all(near) {
        return Ok(None);
    }
    let healed = kernel::serial_bool(body, &[plug], kernel::BoolKind::Fuse)?;
    Ok(sound(body, &healed, std::slice::from_ref(hole)).then_some(healed))
}

/// The whole round surface `whole` that `front` lies on, turned so its seam runs clear of `hole`, where a cut goes wrong.
fn seam_away(whole: &Shape, front: &Shape, hole: &Hollow) -> FResult<Shape> {
    let Some((at, axis)) = surf(front).axis() else { return Ok(whole.clone()) };
    let Some(p) = hole.middle() else { return Ok(whole.clone()) };
    let mut best = (f64::NEG_INFINITY, whole.clone());
    for deg in [0.0, 120.0, 240.0] {
        let turned = kernel::rotated_about(whole, at.to_array(), axis.to_array(), deg)?;
        let edges: Vec<Shape> = edges_of(&turned)?.into_iter().map(|e| e.shape).collect();
        let off = kernel::distance_to_point(&kernel::compound(&edges), p.to_array()).unwrap_or(f64::INFINITY);
        if off > best.0 {
            best = (off, turned);
        }
    }
    Ok(best.1)
}

/// `body` with the walls of `holes` taken away and the faces round their mouths grown together.
fn without(body: &Shape, holes: &[Hollow]) -> Option<Shape> {
    let adj = FaceAdjacency::new(body);
    let mut faces: Vec<Shape> = Vec::new();
    for f in holes.iter().flat_map(|h| with_rims(&adj, h)) {
        if !faces.iter().any(|g| g.is_same(&f)) {
            faces.push(f);
        }
    }
    let healed = remove_features(body, &faces).0?;
    sound(body, &healed, holes).then_some(healed)
}

/// Whether `healed` is `body` with `holes` closed and nothing else. A hole through a round top takes the top with it, so
/// the part may grow by as much as the hole is long.
fn sound(body: &Shape, healed: &Shape, holes: &[Hollow]) -> bool {
    let (Some(a), Some(b)) = (kernel::bbox(body), kernel::bbox(healed)) else { return false };
    let walls: Vec<Shape> = holes.iter().flat_map(|h| h.faces.iter().cloned()).collect();
    let room = kernel::bbox_diagonal(&kernel::compound(&walls));
    let more = kernel::volume(healed) - kernel::volume(body);
    (0..6).all(|k| (a[k] - b[k]).abs() < room)
        && more > 0.0
        && more < holes.iter().map(|h| h.most(body).unwrap_or(0.0)).sum::<f64>()
        && kernel::count(healed, Kind::Solid) == kernel::count(body, Kind::Solid)
        && holes.iter().all(|h| h.middle().is_some_and(|p| kernel::point_inside(healed, p.to_array(), 1e-6)))
}

/// Whether a face of `room` lies on `wall`.
fn lined_by(room: &[(DVec3, DVec3)], wall: &Shape) -> bool {
    room.iter().any(|(p, n)| {
        kernel::distance_to_point(wall, p.to_array()).is_some_and(|d| d <= TOUCH) && {
            let own = wall.as_face().and_then(|w| {
                let at = w.project_point(*p).ok()??;
                Some(w.point_and_normal(at.u, at.v).ok()?.1)
            });
            own.is_some_and(|o| o.dot(*n).abs() > 1.0 - 1e-6)
        }
    })
}

/// A point on each face of `room` with the normal there.
fn skin(room: &Shape) -> Vec<(DVec3, DVec3)> {
    kernel::subshapes(room, Kind::Face).iter().filter_map(inner_point).collect()
}

/// The ways a hollow with the wall `face` can run: `down`, then the ones the wall itself has.
fn ways(face: &Shape, down: DVec3) -> FResult<Vec<DVec3>> {
    let mut out = vec![down];
    let mut add = |d: DVec3| {
        let d = if d.dot(down) < 0.0 { -d } else { d };
        if d.length() > 0.5 && !out.iter().any(|o| o.dot(d).abs() > 1.0 - 1e-6) {
            out.push(d);
        }
    };
    let ent = FaceEnt::new(face.clone())?;
    match ent.surface {
        SurfaceType::Cylinder | SurfaceType::Cone if is_bore(&ent) => {
            add(surf(face).axis().map_or(DVec3::ZERO, |a| a.1))
        }
        SurfaceType::Plane => {
            for e in edges_of(face)? {
                let ends = kernel::edge_eval(&e.shape, 0.0).map(|(_, r)| r.map(|t| kernel::edge_eval(&e.shape, t)));
                if let Some([Some((a, _)), Some((b, _))]) = ends {
                    let (a, b) = (DVec3::from(a), DVec3::from(b));
                    if ((a + b) * 0.5).distance(e.mid) < TOUCH {
                        add((b - a).normalize_or_zero());
                    }
                }
            }
        }
        _ => {}
    }
    Ok(out)
}

/// The wall of a round hole, all the way round.
fn is_bore(f: &FaceEnt) -> bool {
    matches!(f.surface, SurfaceType::Cylinder | SurfaceType::Cone)
        && f.shape.as_face().is_some_and(|w| w.wraps())
        && concave(&f.shape, &surf(&f.shape)) == Some(true)
}

/// The hollows of `body` whose walls the rooms with `skin` lie on, seen along `down` first. `wide` spans the body.
fn entered(body: &Shape, skin: &[(DVec3, DVec3)], down: DVec3, wide: f64) -> FResult<Vec<Hollow>> {
    let adj = FaceAdjacency::new(body);
    let mut out: Vec<Hollow> = Vec::new();
    let mut open: Vec<(DVec3, Vec<Shape>)> = Vec::new();
    for i in adj.indices() {
        let face = adj.face(i);
        let known = |fs: &[Shape]| fs.iter().any(|s| s.is_same(&face));
        if out.iter().any(|h| known(&h.faces)) || !lined_by(skin, &face) {
            continue;
        }
        for (k, way) in ways(&face, down)?.into_iter().enumerate() {
            if open.iter().any(|(d, fs)| *d == way && known(fs)) {
                continue;
            }
            let faces = resize::hollow(&adj, &face, way);
            let bore = is_bore(&FaceEnt::new(face.clone())?);
            if k > 0 && !bore && faces.len() < 3 {
                continue;
            }
            if resize::all_outward(&adj, &faces) {
                open.push((way, faces));
                continue;
            }
            let walls = kernel::compound(&faces);
            let Some(mid) = inner_point(&face).map(|(p, _)| p) else { continue };
            let Some((_, end)) = kernel::axial_extent(&walls, mid.to_array(), way.to_array()) else { continue };
            let outline = outline(body, &faces, way, wide)?;
            // A round wall that is closed at no depth, through a steep face, still is a hole.
            let steep = bore && surf(&face).axis().is_some_and(|a| a.1.dot(way).abs() > 1.0 - 1e-6);
            if outline.is_empty() && !steep {
                open.push((way, faces));
                continue;
            }
            let mut faces = faces;
            faces.sort_by_key(|f| !f.is_same(&face));
            out.push(Hollow { faces, down: way, outline, low: mid + way * end });
            break;
        }
    }
    Ok(out)
}

fn shallowest(outline: &[(DVec3, Shape)]) -> Vec<Shape> {
    let top = outline.first().map(|(o, _)| *o);
    outline.iter().filter(|(o, _)| Some(*o) == top).map(|(_, f)| f.clone()).collect()
}

fn outline(body: &Shape, faces: &[Shape], down: DVec3, wide: f64) -> FResult<Vec<(DVec3, Shape)>> {
    let walls = kernel::compound(faces);
    let Some(mid) = kernel::bbox(body).map(|b| (DVec3::from_slice(&b[..3]) + DVec3::from_slice(&b[3..])) * 0.5) else {
        return Ok(Vec::new());
    };
    let Some((top, low)) = kernel::axial_extent(&walls, mid.to_array(), down.to_array()) else {
        return Ok(Vec::new());
    };
    if low - top < TOUCH {
        return Ok(Vec::new());
    }
    let sheet = kernel::face_rect(0.0, 0.0, wide, wide, 0.0)?;
    let on = |wire: &Shape| -> FResult<Vec<bool>> {
        let near = |p: DVec3| kernel::distance_to_point(&walls, p.to_array()).is_some_and(|d| d <= TOUCH);
        Ok(edges_of(wire)?.iter().map(|e| near(e.mid)).collect())
    };
    let at = DEPTHS.map(|s| mid + down * (top + (low - top) * s));
    let mut sheets = Vec::new();
    for o in at {
        let frame = Frame::new(o.to_array(), down.any_orthonormal_vector().to_array(), down.to_array());
        sheets.push(frame.locate(&sheet)?);
    }
    // All in one cut, which takes less time than six.
    let mut cut: [Vec<(Shape, Shape)>; DEPTHS.len()] = Default::default();
    for part in raw_boolean(BooleanKind::Cut, &kernel::compound(&sheets), body)? {
        for f in kernel::subshapes(&part, Kind::Face) {
            let Some(rim) = kernel::outer_wire(&f) else { continue };
            let Some(p) = edges_of(&rim)?.first().map(|e| e.mid) else { continue };
            let off = |k: &usize| (p - at[*k]).dot(down).abs();
            let k = (0..at.len()).min_by(|a, b| off(a).total_cmp(&off(b))).unwrap_or(0);
            cut[k].push((f, rim));
        }
    }
    let mut out = Vec::new();
    for (o, faces) in at.into_iter().zip(cut) {
        let (mut closed, mut opens) = (Vec::new(), false);
        for (f, rim) in faces {
            if on(&rim)?.iter().all(|e| *e) {
                closed.push((o, f));
            } else {
                // The slope inside a torus runs on over its crest, a hole's walls stop at a rim.
                opens |= on(&f)?.contains(&true);
            }
        }
        if !opens {
            out.extend(closed);
        }
    }
    Ok(out)
}
