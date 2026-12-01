//! FundaCAD 1's load arrows from panels.ts `glyphModel`: a force's on the area centre of its faces when it has any,
//! else on its first spot, a pressure's spread over its faces and on each spot with a normal, and own weight's on the
//! body's centre of mass, or the area centre of its surface when it holds no volume.

use std::collections::BTreeMap;

use fundacad_client::Body;
use glam::DVec3;
use serde_json::Value;

use super::model::{force_direction, Axis, Direction, Load, LoadKind, Setup, GRAVITY_COLOR, LOAD_COLOR};
use crate::viewport::stress_overlay::arrow_drag::{ArrowGrab, Snap};
use crate::viewport::stress_overlay::arrows::{force_to_arrow_px, LoadArrow};

// stressGlyphs.ts.
const PRESSURE_PX: f64 = 24.;
const GRAVITY_PX: f64 = 64.;
/// panels.ts: the most arrows a pressure's faces get.
const PRESSURE_SITES: usize = 12;

fn v3(v: Option<&Value>) -> Option<DVec3> {
    let a = v?.as_array()?;
    let n: Vec<f64> = a.iter().filter_map(Value::as_f64).filter(|x| x.is_finite()).collect();
    (n.len() == 3).then(|| DVec3::new(n[0], n[1], n[2]))
}

fn corner(b: &Body, i: u32) -> Option<DVec3> {
    let i = i as usize * 3;
    let p = b.positions.get(i..i + 3)?;
    Some(DVec3::new(p[0].into(), p[1].into(), p[2].into()))
}

fn triangle(b: &Body, t: usize) -> Option<[DVec3; 3]> {
    let i = b.indices.get(t * 3..t * 3 + 3)?;
    Some([corner(b, i[0])?, corner(b, i[1])?, corner(b, i[2])?])
}

/// The nearest point to `p` on triangle `a b c`, Ericson's Real-Time Collision Detection 5.1.5.
fn closest_on_triangle(p: DVec3, [a, b, c]: [DVec3; 3]) -> DVec3 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0. && d2 <= 0. {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0. && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0. && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && d4 - d3 >= 0. && d5 - d6 >= 0. {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let denom = va + vb + vc;
    if denom.abs() < f64::MIN_POSITIVE {
        return a;
    }
    a + ab * (vb / denom) + ac * (vc / denom)
}

/// One face of a body as its triangles have it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FaceShape {
    /// The area weighted centre, as the engine's fingerprint centroid.
    pub centre: DVec3,
    pub area: f64,
    /// The area weighted sum of the triangle normals, as long as the area on a flat face and shorter on a curved one.
    pub normal: DVec3,
}

/// Every face of `b` by its id.
pub fn face_shapes(b: &Body) -> BTreeMap<u32, FaceShape> {
    let mut out: BTreeMap<u32, FaceShape> = BTreeMap::new();
    for t in 0..b.indices.len() / 3 {
        let (Some(&f), Some([p, q, r])) = (b.face_ids.get(t), triangle(b, t)) else { continue };
        let n = (q - p).cross(r - p) / 2.;
        let a = n.length();
        let s = out.entry(f).or_default();
        s.centre += (p + q + r) / 3. * a;
        s.area += a;
        s.normal += n;
    }
    for s in out.values_mut() {
        if s.area > 0. {
            s.centre /= s.area;
        }
    }
    out
}

/// The diagonal of the box around the body's vertices, the size the engine's selector tolerances scale with.
fn diagonal(b: &Body) -> f64 {
    let (lo, hi) = b.positions.chunks_exact(3).fold((DVec3::MAX, DVec3::MIN), |(lo, hi), p| {
        let p = DVec3::new(p[0].into(), p[1].into(), p[2].into());
        (lo.min(p), hi.max(p))
    });
    if lo.cmple(hi).all() {
        lo.distance(hi)
    } else {
        0.
    }
}

fn nearest_face(b: &Body, p: DVec3) -> Option<u32> {
    let near = (0..b.indices.len() / 3)
        .filter_map(|t| Some((t, closest_on_triangle(p, triangle(b, t)?).distance_squared(p))))
        .min_by(|x, y| x.1.total_cmp(&y.1))?;
    b.face_ids.get(near.0).copied()
}

/// The faces of `b` a selector names, read off the faces' own triangles. A point on the face takes the face of the
/// triangle nearest it. A fingerprint takes the face whose real centre lies nearest its centroid, its normal and area
/// weighing in, as a curved face's centroid lies off the face and can be nearer another face's triangles.
pub fn faces_of(b: &Body, shapes: &BTreeMap<u32, FaceShape>, selector: &Value) -> Vec<u32> {
    match selector.get("by").and_then(Value::as_str) {
        Some("all") => return shapes.keys().copied().collect(),
        Some("normal") => {
            let Some(d) = v3(selector.get("dir")).map(DVec3::normalize_or_zero) else { return Vec::new() };
            return shapes
                .iter()
                .filter(|(_, s)| s.area > 0. && s.normal.dot(d) > 0.99 * s.area)
                .map(|(f, _)| *f)
                .collect();
        }
        _ => {}
    }
    if let Some(p) = v3(selector.get("point")).or_else(|| v3(selector.get("center"))) {
        return nearest_face(b, p).into_iter().collect();
    }
    let fp = selector.get("fp");
    let Some(c) = v3(fp.and_then(|f| f.get("centroid"))).or_else(|| v3(fp.and_then(|f| f.get("mid")))) else {
        return Vec::new();
    };
    let normal = v3(fp.and_then(|f| f.get("normal"))).map(DVec3::normalize_or_zero);
    let area = fp.and_then(|f| f.get("area")).and_then(Value::as_f64).filter(|a| a.is_finite() && *a > 0.);
    let size = diagonal(b).max(1.);
    let cost = |s: &FaceShape| {
        let mut cost = s.centre.distance(c);
        if let Some(n) = normal.filter(|_| s.normal.length() > 0.5 * s.area) {
            cost += 1e-2 * size * (1. - s.normal.normalize_or_zero().dot(n));
        }
        if let Some(a) = area {
            cost += 5e-2 * size * ((s.area - a).abs() / a.max(s.area)).min(1.);
        }
        cost
    };
    shapes
        .iter()
        .filter(|(_, s)| s.area > 0.)
        .min_by(|x, y| cost(x.1).total_cmp(&cost(y.1)))
        .map(|(f, _)| *f)
        .into_iter()
        .collect()
}

/// The faces a row's selectors name, each once, first named first as panels.ts keeps `faceIds`.
pub(super) fn faces_named(b: &Body, shapes: &BTreeMap<u32, FaceShape>, selectors: &[Value]) -> Vec<u32> {
    let mut out = Vec::new();
    for f in selectors.iter().flat_map(|sel| faces_of(b, shapes, sel)) {
        if !out.contains(&f) {
            out.push(f);
        }
    }
    out
}

/// The triangles of `faces` in their order, each face's in the mesh's order, as panels.ts `trianglesOf`.
pub(super) fn triangles_of(b: &Body, faces: &[u32]) -> Vec<[DVec3; 3]> {
    let mut out = Vec::new();
    for f in faces {
        for t in 0..b.indices.len() / 3 {
            if b.face_ids.get(t) == Some(f) {
                out.extend(triangle(b, t));
            }
        }
    }
    out
}

/// panels.ts `areaCentre`: the area weighted centre of the triangles, None when they have no area.
pub fn area_centre(tris: &[[DVec3; 3]]) -> Option<DVec3> {
    let (mut sum, mut area) = (DVec3::ZERO, 0.);
    for [p, q, r] in tris {
        let a = (*q - *p).cross(*r - *p).length() / 2.;
        sum += (*p + *q + *r) / 3. * a;
        area += a;
    }
    (area > 0.).then(|| sum / area)
}

/// stress.ts `pressureSites`: at most `max` triangles spread evenly through the list, each one's centre and the way
/// into it.
pub fn pressure_sites(tris: &[[DVec3; 3]], max: usize) -> Vec<(DVec3, DVec3)> {
    let mut out = Vec::new();
    if tris.is_empty() || max == 0 {
        return out;
    }
    let step = tris.len().div_ceil(max).max(1);
    let mut i = step / 2;
    while i < tris.len() && out.len() < max {
        let [p, q, r] = tris[i];
        let n = (q - p).cross(r - p);
        if n.length() > 0. {
            out.push(((p + q + r) / 3., -n.normalize()));
        }
        i += step;
    }
    out
}

/// The body's centre of mass from its closed surface, the tetrahedra to the origin weighed by their signed volume as
/// viewport.ts `bodyProperties`. None when it holds no volume.
pub fn centre_of_mass(b: &Body) -> Option<DVec3> {
    let (mut sum, mut volume) = (DVec3::ZERO, 0.);
    for t in 0..b.indices.len() / 3 {
        let Some([p, q, r]) = triangle(b, t) else { continue };
        let v = p.dot(q.cross(r)) / 6.;
        sum += (p + q + r) / 4. * v;
        volume += v;
    }
    (volume.abs() > 1e-9).then(|| sum / volume)
}

fn arrow(at: DVec3, dir: DVec3, px: f64, tip_at_root: bool, color: u32) -> LoadArrow {
    LoadArrow { at: at.to_array(), dir: (dir + DVec3::ZERO).to_array(), px, tip_at_root, color, grab: None }
}

/// What a drag of a force's arrow snaps to, as stressGlyphs.ts: its own direction first, so a drag along the arrow only
/// resizes it, then into the face, then the axes. A negative force's own direction is the way its arrow points, as
/// panels.ts oppositeDirection names it.
pub fn force_grab(l: &Load) -> Option<ArrowGrab> {
    let snap = |d: Direction, dir: [f64; 3]| Snap { word: d.word(), dir };
    let own = force_direction(l).ok()?;
    let (direction, own) = if l.force < 0. {
        let flipped = match l.direction {
            Direction::Axis(a) => Direction::Axis(a.opposite()),
            _ => Direction::Custom,
        };
        (flipped, own.map(|c| -c + 0.))
    } else {
        (l.direction, own)
    };
    let mut snaps = vec![snap(direction, own)];
    if direction != Direction::Into {
        let into = Load { direction: Direction::Into, ..l.clone() };
        snaps.extend(force_direction(&into).ok().map(|d| snap(Direction::Into, d)));
    }
    let axes = Axis::ALL.into_iter().filter(|a| direction != Direction::Axis(*a));
    snaps.extend(axes.map(|a| snap(Direction::Axis(a), a.vec())));
    let force = if l.force.is_finite() { l.force.abs() } else { 0. };
    Some(ArrowGrab { load: l.id, force, snaps })
}

/// The arrows of the study's loads and own weight on `body`, the analysed body as shown, none when it is hidden or
/// gone.
pub fn load_arrows(s: &Setup, body: Option<&Body>) -> Vec<LoadArrow> {
    let Some(b) = body else { return Vec::new() };
    let shapes = face_shapes(b);
    let mut out = Vec::new();
    for l in &s.loads {
        if l.faces.selectors.is_empty() && l.spots.is_empty() {
            continue;
        }
        let tris = triangles_of(b, &faces_named(b, &shapes, &l.faces.selectors));
        if l.kind == LoadKind::Pressure {
            // A negative pressure pulls: its arrows leave the faces.
            let pull = l.pressure < 0.;
            let mut sites = pressure_sites(&tris, PRESSURE_SITES);
            sites.extend(l.spots.iter().filter_map(|v| Some((v3(v.get("at"))?, -v3(v.get("normal"))?))));
            for (at, dir) in sites {
                out.push(arrow(at, if pull { -dir } else { dir }, PRESSURE_PX, !pull, LOAD_COLOR));
            }
            continue;
        }
        let anchor = area_centre(&tris).or_else(|| v3(l.spots.first()?.get("at")));
        let (Some(at), Ok(dir)) = (anchor, force_direction(l)) else { continue };
        let force = if l.force.is_finite() { l.force } else { 0. };
        // The sign is part of the direction, so the arrow points the way the load really pushes.
        let sign = if force < 0. { -1. } else { 1. };
        let grab = force_grab(l);
        out.push(LoadArrow {
            grab,
            ..arrow(at, DVec3::from_array(dir) * sign, force_to_arrow_px(force), false, LOAD_COLOR)
        });
    }
    if s.gravity.on {
        // FundaCAD 1 leaves the moment undivided when the volume is nil, which lands the arrow near the origin.
        let surface = || area_centre(&(0..b.indices.len() / 3).filter_map(|t| triangle(b, t)).collect::<Vec<_>>());
        if let Some(at) = centre_of_mass(b).or_else(surface) {
            out.push(arrow(at, DVec3::from_array(s.gravity.direction.vec()), GRAVITY_PX, false, GRAVITY_COLOR));
        }
    }
    out
}

#[cfg(test)]
#[path = "arrows_tests.rs"]
mod tests;
