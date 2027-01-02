//! The saved print of a face, and how a saved face finds itself in a new build, as FundaCAD 1's faceRefs.ts does it,
//! so a face material stays on its face when a later feature reorders OCCT's face list. The app and the MCP share it,
//! tests/vectors/materials.json pins it to FundaCAD 1.

#[cfg(test)]
#[path = "face_prints_tests.rs"]
mod tests;

mod follower;
mod parts;
mod rims;
pub use follower::{Bodies, Follower, Parted};
pub use parts::{follow_parted, Parting};

use rims::{rims, turned, Rim};

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use serde_json::{json, Map, Number, Value};

/// A built body as the prints read it.
pub trait FaceMesh {
    fn id(&self) -> &str;
    /// The engine's etag, an unchanged one keeps every face where it was.
    fn etag(&self) -> Option<&str> {
        None
    }
    fn positions(&self) -> &[f32];
    fn indices(&self) -> &[u32];
    /// Per triangle, its face local to the body.
    fn face_ids(&self) -> &[u32];
    fn face_count(&self) -> Option<u64>;
}

impl<T: FaceMesh> FaceMesh for Arc<T> {
    fn id(&self) -> &str {
        (**self).id()
    }
    fn etag(&self) -> Option<&str> {
        (**self).etag()
    }
    fn positions(&self) -> &[f32] {
        (**self).positions()
    }
    fn indices(&self) -> &[u32] {
        (**self).indices()
    }
    fn face_ids(&self) -> &[u32] {
        (**self).face_ids()
    }
    fn face_count(&self) -> Option<u64> {
        (**self).face_count()
    }
}

fn num(x: f64) -> Value {
    if x.fract() == 0.0 && x.abs() < 9.0e15 {
        Value::from(x as i64)
    } else {
        Number::from_f64(x).map_or(Value::Null, Value::Number)
    }
}

fn face_key(body: &str, face: u64) -> String {
    format!("{body}#{face}")
}

fn parse_face_key(key: &str) -> Option<(&str, u64)> {
    let (body, tail) = key.rsplit_once('#')?;
    if body.is_empty() || tail.is_empty() || !tail.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    tail.parse::<u64>().ok().filter(|f| *f <= 9_007_199_254_740_991).map(|f| (body, f))
}

const SAMPLES: usize = 12;
const PLANE_ANG: f64 = 1e-4;
const ANG_TOL: f64 = 0.02;
const AREA_REL: f64 = 0.05;
const MAX_CANDIDATE_TRIS: usize = 512;
// Prints keep points to 1e-4, so a point within 1e-3 of a face is on it.
const ON2: f64 = 1e-6;

type Vec3 = [f64; 3];

fn sub(a: &[f64], b: &[f64]) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn len(a: &[f64]) -> f64 {
    dot(a, a).sqrt()
}

// Math.round: halves go up, where f64::round takes them away from zero.
fn js_round(v: f64) -> f64 {
    let down = v.floor();
    if v - down >= 0.5 {
        down + 1.0
    } else {
        down
    }
}

fn rounded<const N: usize>(v: [f64; N], scale: f64) -> [f64; N] {
    v.map(|x| js_round(x * scale) / scale)
}

fn numbers(v: &[f64]) -> Vec<Value> {
    v.iter().map(|x| num(*x)).collect()
}

#[derive(Debug, Clone, PartialEq)]
struct Print {
    centroid: Vec3,
    normal: Vec3,
    area: f64,
    plane: bool,
    points: Vec<f64>,
    faces: u64,
}

impl Print {
    fn to_value(&self) -> Value {
        json!({
            "centroid": numbers(&self.centroid),
            "normal": numbers(&self.normal),
            "area": num(self.area),
            "surface": if self.plane { "plane" } else { "curved" },
            "points": numbers(&self.points),
            "faces": self.faces,
        })
    }

    /// isPrint: anything else counts as no print, as the app reads it.
    fn from_value(v: &Value) -> Option<Print> {
        let vec3 = |key: &str| -> Option<Vec3> {
            let list = v.get(key)?.as_array()?;
            let [x, y, z] = list.as_slice() else { return None };
            Some([x.as_f64()?, y.as_f64()?, z.as_f64()?])
        };
        let plane = match v.get("surface")?.as_str()? {
            "plane" => true,
            "curved" => false,
            _ => return None,
        };
        let points = v.get("points")?.as_array()?.iter().map(Value::as_f64).collect::<Option<Vec<f64>>>()?;
        let faces = v.get("faces")?.as_u64().filter(|n| *n <= 9_007_199_254_740_991)?;
        Some(Print {
            centroid: vec3("centroid")?,
            normal: vec3("normal")?,
            area: v.get("area")?.as_f64()?,
            plane,
            points,
            faces,
        })
    }
}

struct FaceGeom {
    print: Print,
    tris: Vec<f64>,
    lo: Vec3,
    hi: Vec3,
}

struct BodyGeom {
    faces: Vec<FaceGeom>,
    lo: Vec3,
    hi: Vec3,
    diag: f64,
}

impl BodyGeom {
    /// Whether a face of `other` can come near enough to one of these for `stay_put`.
    fn meets(&self, other: &BodyGeom) -> bool {
        let near = 0.51 + 1e-3 * self.diag;
        (0..3).all(|a| other.hi[a] >= self.lo[a] - near && other.lo[a] <= self.hi[a] + near)
    }
}

fn sample(tris: &[f64], centroid: &Vec3) -> Vec<f64> {
    let count = tris.len() / 9;
    let step = (count / MAX_CANDIDATE_TRIS).max(1);
    let mut cand: Vec<Vec3> = Vec::new();
    for k in (0..count).step_by(step) {
        let o = 9 * k;
        let at = |a: usize| (tris[o + a] + tris[o + 3 + a] + tris[o + 6 + a]) / 3.0;
        let m = [at(0), at(1), at(2)];
        cand.push(m);
        for j in 0..3 {
            let mid = |a: usize| (m[a] + tris[o + 3 * j + a]) / 2.0;
            cand.push([mid(0), mid(1), mid(2)]);
        }
    }
    let mut out = Vec::new();
    if cand.is_empty() {
        return out;
    }
    let mut top = f64::NEG_INFINITY;
    let mut pick = 0;
    for (i, p) in cand.iter().enumerate() {
        let d = len(&sub(p, centroid));
        if d > top {
            top = d;
            pick = i;
        }
    }
    let mut gap = vec![f64::INFINITY; cand.len()];
    for _ in 0..SAMPLES {
        let p = cand[pick];
        out.extend_from_slice(&p);
        let mut best = None;
        let mut far = 1e-9;
        for (i, q) in cand.iter().enumerate() {
            gap[i] = gap[i].min(len(&sub(q, &p)));
            if gap[i] > far {
                far = gap[i];
                best = Some(i);
            }
        }
        match best {
            Some(next) => pick = next,
            None => break,
        }
    }
    out
}

fn measure_face(body: &dyn FaceMesh, list: &[usize], faces: usize) -> FaceGeom {
    let mut tris = vec![0.0; list.len() * 9];
    let mut lo: Vec3 = [f64::INFINITY; 3];
    let mut hi: Vec3 = [f64::NEG_INFINITY; 3];
    let mut centre: Vec3 = [0.0; 3];
    let mut n: Vec3 = [0.0; 3];
    let mut units: Vec<Vec3> = Vec::new();
    let mut area = 0.0;
    for (k, t) in list.iter().enumerate() {
        for j in 0..3 {
            let v = body.indices()[3 * t + j] as usize;
            for a in 0..3 {
                let x = f64::from(body.positions()[3 * v + a]);
                tris[9 * k + 3 * j + a] = x;
                lo[a] = lo[a].min(x);
                hi[a] = hi[a].max(x);
            }
        }
        let o = 9 * k;
        let cr = cross(sub(&tris[o + 3..], &tris[o..]), sub(&tris[o + 6..], &tris[o..]));
        let a2 = len(&cr);
        area += a2 / 2.0;
        for a in 0..3 {
            centre[a] += (a2 / 2.0) * ((tris[o + a] + tris[o + 3 + a] + tris[o + 6 + a]) / 3.0);
            n[a] += cr[a] / 2.0;
        }
        if a2 > 0.0 {
            units.push([cr[0] / a2, cr[1] / a2, cr[2] / a2]);
        }
    }
    let nl = len(&n);
    let centroid: Vec3 = if area > 0.0 {
        [centre[0] / area, centre[1] / area, centre[2] / area]
    } else {
        [tris.first().copied().unwrap_or(0.0), tris.get(1).copied().unwrap_or(0.0), tris.get(2).copied().unwrap_or(0.0)]
    };
    // A closed or half round face's area vectors cancel, its mean normal says nothing.
    let normal: Vec3 = if nl > 0.05 * area && nl > 0.0 { [n[0] / nl, n[1] / nl, n[2] / nl] } else { [0.0; 3] };
    let plane = len(&normal) > 0.0 && units.iter().all(|u| 1.0 - dot(u, &normal) <= PLANE_ANG);
    let print = Print {
        centroid: rounded(centroid, 1e4),
        normal: rounded(normal, 1e6),
        area: js_round(area * 1e4) / 1e4,
        plane,
        points: sample(&tris, &centroid).into_iter().map(|x| js_round(x * 1e4) / 1e4).collect(),
        faces: faces as u64,
    };
    FaceGeom { print, tris, lo, hi }
}

fn face_count(body: &dyn FaceMesh) -> usize {
    let top = body.face_ids().iter().max().map_or(0, |f| *f as usize + 1);
    body.face_count().map_or(top, |n| n as usize)
}

fn measure(body: &dyn FaceMesh) -> BodyGeom {
    let count = face_count(body);
    let mut lists = vec![Vec::new(); count];
    for (t, f) in body.face_ids().iter().enumerate() {
        if let Some(list) = lists.get_mut(*f as usize) {
            list.push(t);
        }
    }
    let faces: Vec<FaceGeom> = lists.iter().map(|list| measure_face(body, list, count)).collect();
    let mut lo: Vec3 = [f64::INFINITY; 3];
    let mut hi: Vec3 = [f64::NEG_INFINITY; 3];
    for f in &faces {
        for a in 0..3 {
            lo[a] = lo[a].min(f.lo[a]);
            hi[a] = hi[a].max(f.hi[a]);
        }
    }
    let diag = if lo[0].is_finite() { len(&sub(&hi, &lo)) } else { 0.0 };
    BodyGeom { faces, lo, hi, diag }
}

/// The print of each of the body's faces, by local face index.
pub fn body_prints(body: &impl FaceMesh) -> Vec<Value> {
    measure(body).faces.iter().map(|f| f.print.to_value()).collect()
}

/// Squared distance from `p` to the triangle at `o` in `t` (Ericson, closest point on triangle).
fn tri_dist2(p: &Vec3, t: &[f64], o: usize) -> f64 {
    let (a, b, c) = (&t[o..o + 3], &t[o + 3..o + 6], &t[o + 6..o + 9]);
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(&ab, &ap), dot(&ac, &ap));
    let at = |q: &[f64]| {
        let d = sub(p, q);
        dot(&d, &d)
    };
    let along = |s: &[f64], e: &Vec3, v: f64| at(&[s[0] + v * e[0], s[1] + v * e[1], s[2] + v * e[2]]);
    if d1 <= 0.0 && d2 <= 0.0 {
        return at(a);
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(&ab, &bp), dot(&ac, &bp));
    if d3 >= 0.0 && d4 <= d3 {
        return at(b);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return along(a, &ab, d1 / (d1 - d3));
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(&ab, &cp), dot(&ac, &cp));
    if d6 >= 0.0 && d5 <= d6 {
        return at(c);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return along(a, &ac, d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        return along(b, &sub(c, b), (d4 - d3) / (d4 - d3 + (d5 - d6)));
    }
    let den = 1.0 / (va + vb + vc);
    let (v, w) = (vb * den, vc * den);
    at(&[a[0] + ab[0] * v + ac[0] * w, a[1] + ab[1] * v + ac[1] * w, a[2] + ab[2] * v + ac[2] * w])
}

/// Squared distance from `p` to the face, infinite past `tol` of its box.
fn dist2(p: &Vec3, g: &FaceGeom, tol: f64) -> f64 {
    if (0..3).any(|a| p[a] < g.lo[a] - tol || p[a] > g.hi[a] + tol) {
        return f64::INFINITY;
    }
    let mut best = f64::INFINITY;
    let mut o = 0;
    while o < g.tris.len() && best > ON2 {
        best = best.min(tri_dist2(p, &g.tris, o));
        o += 9;
    }
    best
}

#[derive(Debug, Clone, Copy)]
struct Claim {
    face: usize,
    /// 0 stayed put, 1 kept its index.
    rank: u8,
    hits: usize,
}

// The app's face grid only narrows this down, each face it would skip fails the box test below too.
fn stay_put(o: &Print, g: &BodyGeom) -> Vec<Claim> {
    let near = if o.plane { 1e-3 + 1e-5 * g.diag } else { 0.5 + 1e-3 * g.diag };
    let plane_tol = 1e-3 + 1e-5 * g.diag;
    let mut lo: Vec3 = [f64::INFINITY; 3];
    let mut hi: Vec3 = [f64::NEG_INFINITY; 3];
    for p in o.points.chunks_exact(3) {
        for a in 0..3 {
            lo[a] = lo[a].min(p[a]);
            hi[a] = hi[a].max(p[a]);
        }
    }
    let mut cands = vec![];
    for (face, f) in g.faces.iter().enumerate() {
        let n = &f.print;
        if n.plane != o.plane || (0..3).any(|a| hi[a] < f.lo[a] - near || lo[a] > f.hi[a] + near) {
            continue;
        }
        if o.plane
            && (1.0 - dot(&o.normal, &n.normal) > PLANE_ANG
                || dot(&n.normal, &sub(&o.centroid, &n.centroid)).abs() > plane_tol)
        {
            continue;
        }
        cands.push(face);
    }
    if cands.is_empty() {
        return vec![];
    }
    // Each point counts for the nearest face only: a face narrower than the
    // tolerance would otherwise hand its material to its neighbours.
    let mut hits = vec![0; g.faces.len()];
    for chunk in o.points.chunks_exact(3) {
        let p = [chunk[0], chunk[1], chunk[2]];
        let mut best = None;
        let mut best_d = near * near;
        for &face in &cands {
            let d = dist2(&p, &g.faces[face], near);
            if d <= best_d {
                best_d = d;
                best = Some(face);
            }
            if best_d <= ON2 {
                break;
            }
        }
        if let Some(face) = best {
            hits[face] += 1;
        }
    }
    let most = hits.iter().copied().max().unwrap_or(0);
    hits.iter()
        .enumerate()
        // A curved face's points near its edge can lie nearer a round cut next to it,
        // so only the faces holding a fair share of them count.
        .filter(|(_, h)| **h > 0 && (o.plane || 3 * **h >= most))
        .map(|(face, h)| Claim { face, rank: 0, hits: *h })
        .collect()
}

fn looks_like(o: &Print, n: &Print) -> bool {
    o.plane == n.plane
        && ((n.area - o.area).abs() <= AREA_REL * n.area.max(o.area) || 1.0 - dot(&n.normal, &o.normal) <= ANG_TOL)
}

fn by_index(o: Option<&Print>, face: usize, g: &BodyGeom) -> Vec<Claim> {
    let Some(n) = g.faces.get(face).map(|f| &f.print) else { return vec![] };
    if o.is_some_and(|o| o.faces != g.faces.len() as u64 || !looks_like(o, n)) {
        return vec![];
    }
    vec![Claim { face, rank: 1, hits: 0 }]
}

/// faceRefs.ts mapBody: where each face of the build before lands in this one, staying put, then keeping its index
/// while the face count holds and it still looks alike, then on the nearest free face of its kind and normal.
fn map_body(old: &[Print], g: &BodyGeom) -> Vec<Vec<Claim>> {
    let mut map: Vec<Vec<Claim>> = old.iter().map(|o| stay_put(o, g)).collect();
    let mut taken: HashSet<usize> = map.iter().flatten().map(|c| c.face).collect();
    if old.len() == g.faces.len() {
        for (i, o) in old.iter().enumerate() {
            if !map[i].is_empty() || taken.contains(&i) {
                continue;
            }
            let c = by_index(Some(o), i, g);
            if !c.is_empty() {
                map[i] = c;
                taken.insert(i);
            }
        }
    }
    for (i, o) in old.iter().enumerate() {
        if !map[i].is_empty() {
            continue;
        }
        let mut best = None;
        let mut best_d = 0.5 * g.diag;
        for (face, f) in g.faces.iter().enumerate() {
            let n = &f.print;
            if taken.contains(&face) || n.plane != o.plane {
                continue;
            }
            let both_aim = len(&o.normal) > 0.0 && len(&n.normal) > 0.0;
            if (o.plane || both_aim) && 1.0 - dot(&o.normal, &n.normal) > ANG_TOL {
                continue;
            }
            let d = len(&sub(&o.centroid, &n.centroid));
            if d <= best_d {
                best_d = d;
                best = Some(face);
            }
        }
        if let Some(face) = best {
            map[i] = vec![Claim { face, rank: 2, hits: 0 }];
        }
    }
    // Of several faces that moved onto one, it is the one nearest to it in size.
    let apart = |i: usize, face: usize| {
        let (a, b) = (old[i].area.max(1e-9), g.faces[face].print.area.max(1e-9));
        (a / b).ln().abs()
    };
    let mut fits: HashMap<usize, f64> = HashMap::new();
    for (i, claims) in map.iter().enumerate() {
        for c in claims.iter().filter(|c| c.rank == 2) {
            let least = fits.entry(c.face).or_insert(f64::INFINITY);
            *least = least.min(apart(i, c.face));
        }
    }
    for (i, claims) in map.iter_mut().enumerate() {
        claims.retain(|c| c.rank < 2 || apart(i, c.face) <= fits[&c.face]);
    }
    map
}

/// What one follow learnt of the build it ran on: each dressed body's prints, and the faces each saved key is on.
/// The next build is matched against it, faceRefs.ts FaceTrack in the saved form.
#[derive(Debug, Clone, Default)]
pub struct FaceTrack {
    bodies: HashMap<String, (Option<String>, Vec<Print>)>,
    /// What stands round each dressed flat face, by body id.
    rims: HashMap<String, HashMap<usize, Rim>>,
    refs: HashMap<String, (Value, Option<Print>, Vec<usize>)>,
}

struct Ref<'a> {
    key: &'a str,
    body: &'a str,
    face: u64,
    material: &'a Value,
    at: Option<Print>,
    on: Vec<usize>,
}

struct Located<'a> {
    refs: Vec<Ref<'a>>,
    foreign: Vec<&'a String>,
    bodies: Vec<(&'a str, Option<String>, Vec<Print>)>,
    rims: HashMap<String, HashMap<usize, Rim>>,
}

/// resolveFaceRefs: per body, an unchanged etag keeps every face, a key the track knows goes where its faces went,
/// any other stays put by its print or keeps its index. A face two keys claim goes to the stronger claim.
fn locate<'a>(
    materials: &'a Map<String, Value>,
    prints: &Map<String, Value>,
    held: Option<&'a Held>,
    mesh: &[impl FaceMesh],
    track: Option<&FaceTrack>,
) -> Located<'a> {
    let mut refs: Vec<Ref> = vec![];
    let mut foreign = vec![];
    for (key, material) in materials {
        match parse_face_key(key).filter(|_| material.is_string()) {
            Some((body, face)) => {
                let at = prints.get(key).and_then(Print::from_value);
                refs.push(Ref { key, body, face, material, at, on: vec![] });
            }
            None => foreign.push(key),
        }
    }
    for (key, material) in held.into_iter().flat_map(|h| &h.materials) {
        let held_print = held.and_then(|h| h.prints.get(key));
        let Some((body, face)) = parse_face_key(key).filter(|_| material.is_string()) else { continue };
        if materials.get(key) == Some(material) && prints.get(key) == held_print {
            continue;
        }
        let at = held_print.and_then(Print::from_value);
        refs.push(Ref { key, body, face, material, at, on: vec![] });
    }
    let mut ids: Vec<&str> = vec![];
    for r in &refs {
        if !ids.contains(&r.body) {
            ids.push(r.body);
        }
    }
    let mut bodies = vec![];
    let mut all_rims = HashMap::new();
    for id in ids {
        let Some(body) = mesh.iter().find(|b| b.id() == id) else { continue };
        let etag = body.etag().map(str::to_owned);
        let prev = track.and_then(|t| t.bodies.get(id));
        let same = prev.is_some_and(|(was, p)| etag.is_some() && *was == etag && p.len() == face_count(body));
        let mut geom: Option<BodyGeom> = None;
        let mut moved: Option<Vec<Vec<Claim>>> = None;
        let mut claims: Vec<(usize, Claim)> = vec![];
        // Claims by resemblance alone, each with the face it was before.
        let mut alike: Vec<(usize, usize, Claim)> = vec![];
        for (i, r) in refs.iter().enumerate().filter(|(_, r)| r.body == id) {
            let was = track
                .and_then(|t| t.refs.get(r.key))
                .filter(|(m, at, _)| m == r.material && *at == r.at)
                .map(|(_, _, faces)| faces);
            let mine: Vec<Claim> = match (was, prev) {
                (Some(faces), Some(_)) if same => faces.iter().map(|&face| Claim { face, rank: 0, hits: 1 }).collect(),
                (Some(faces), Some((_, old))) => {
                    let g = geom.get_or_insert_with(|| measure(body));
                    let moved = moved.get_or_insert_with(|| map_body(old, g));
                    let now = faces.iter().flat_map(|f| moved.get(*f).into_iter().flatten().map(move |c| (*f, *c)));
                    let (put, rest): (Vec<_>, Vec<_>) = now.partition(|(_, c)| c.rank == 0);
                    alike.extend(rest.into_iter().map(|(f, c)| (i, f, c)));
                    put.into_iter().map(|(_, c)| c).collect()
                }
                _ => {
                    let g = geom.get_or_insert_with(|| measure(body));
                    let mut mine = r.at.as_ref().map_or(vec![], |at| stay_put(at, g));
                    if mine.is_empty() {
                        mine = by_index(r.at.as_ref(), r.face as usize, g);
                    }
                    mine
                }
            };
            claims.extend(mine.into_iter().map(|c| (i, c)));
        }
        if let (false, Some(g), Some((_, old))) = (alike.is_empty(), &geom, prev) {
            let now = rims(body, |f| &g.faces[f].print, &alike.iter().map(|(.., c)| c.face).collect());
            let was = track.and_then(|t| t.rims.get(id));
            for (i, f, c) in alike {
                let (was, is) = (was.and_then(|r| r.get(&f)), now.get(&c.face));
                if turned((&old[f], was), (&g.faces[c.face].print, is)) {
                    // Note: no body has 0 faces, so its number does not lead it back to that face either.
                    refs[i].at.iter_mut().for_each(|at| at.faces = 0);
                } else {
                    claims.push((i, c));
                }
            }
        }
        claims.sort_by(|(_, a), (_, b)| a.rank.cmp(&b.rank).then(b.hits.cmp(&a.hits)));
        let mut taken = HashSet::new();
        for (i, c) in claims {
            if taken.insert(c.face) {
                refs[i].on.push(c.face);
            }
        }
        let face_prints = match prev {
            Some((_, p)) if same => p.clone(),
            _ => geom.unwrap_or_else(|| measure(body)).faces.into_iter().map(|f| f.print).collect(),
        };
        let on: HashSet<usize> = refs.iter().filter(|r| r.body == id).flat_map(|r| r.on.iter().copied()).collect();
        let kept = track.and_then(|t| t.rims.get(id)).filter(|r| same && on.iter().all(|f| r.contains_key(f)));
        all_rims.insert(id.to_owned(), kept.cloned().unwrap_or_else(|| rims(body, |f| &face_prints[f], &on)));
        bodies.push((id, etag, face_prints));
    }
    for r in &mut refs {
        r.on.sort_unstable();
    }
    Located { refs, foreign, bodies, rims: all_rims }
}

/// One saved face and the faces of `mesh` it draws on, none when it is lost.
pub struct Placed<'a> {
    pub body: &'a str,
    pub face: u64,
    pub material: &'a Value,
    pub on: Vec<usize>,
}

/// Where the app draws each saved face. A lost face draws nothing, whatever now holds its old number.
pub fn placed<'a>(
    materials: &'a Map<String, Value>,
    prints: &Map<String, Value>,
    mesh: &[impl FaceMesh],
) -> Vec<Placed<'a>> {
    let refs = locate(materials, prints, None, mesh, None).refs;
    refs.into_iter().map(|r| Placed { body: r.body, face: r.face, material: r.material, on: r.on }).collect()
}

/// `faceMaterials` and `facePrints` saved against a build, each dressed face at the faces it is on now, or where it
/// was last seen while it is on none, and the track the next build is matched against.
pub struct Followed {
    pub materials: Map<String, Value>,
    pub prints: Map<String, Value>,
    pub track: FaceTrack,
    /// Every lost face's key where it was last seen and its material.
    pub lost: Vec<(String, Value)>,
    /// Those of `lost` that another body of a split shows in the same material.
    pub elsewhere: Vec<String>,
    /// The lost faces whose key a found face took, which the saved form cannot hold, for the next follow to place.
    pub held: Held,
}

/// Lost face keys kept outside the saved form, as faceRefs.ts kept a FaceRef in memory with no key of its own.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Held {
    pub materials: Map<String, Value>,
    pub prints: Map<String, Value>,
}

impl Held {
    pub fn is_empty(&self) -> bool {
        self.materials.is_empty()
    }
}

impl Followed {
    /// Whether any face key found no face in the build.
    pub fn any_lost(&self) -> bool {
        !self.lost.is_empty()
    }

    /// Each found face and its material, by body id.
    pub fn worn(&self) -> HashMap<&str, Vec<(u32, &str)>> {
        let mut out: HashMap<&str, Vec<(u32, &str)>> = HashMap::new();
        for (key, (material, _, faces)) in &self.track.refs {
            let (Some((body, _)), Some(m)) = (parse_face_key(key), material.as_str()) else { continue };
            out.entry(body).or_default().extend(faces.iter().map(|f| (*f as u32, m)));
        }
        for faces in out.values_mut() {
            faces.sort_unstable();
        }
        out
    }
}

/// resolveFaceRefs then savedFaceRefs, against `mesh` and the track the build before left. A key that is not a face
/// key, or a key with no material, rides along untouched.
pub fn follow(
    materials: &Map<String, Value>,
    prints: &Map<String, Value>,
    mesh: &[impl FaceMesh],
    track: Option<&FaceTrack>,
) -> Followed {
    follow_held(materials, prints, &Held::default(), mesh, track)
}

/// `follow` with the lost faces an earlier follow held back placed too.
pub fn follow_held(
    materials: &Map<String, Value>,
    prints: &Map<String, Value>,
    held: &Held,
    mesh: &[impl FaceMesh],
    track: Option<&FaceTrack>,
) -> Followed {
    let Located { refs, foreign, bodies, rims } = locate(materials, prints, Some(held), mesh, track);
    let mut out_materials = Map::new();
    let mut out_prints = Map::new();
    let mut next = FaceTrack { rims, ..Default::default() };
    let mut lost = vec![];
    let mut out_held = Held::default();
    let found: HashSet<String> = refs.iter().flat_map(|r| r.on.iter().map(|f| face_key(r.body, *f as u64))).collect();
    // A ref found on a face wins that key, a lost one it shadows is held back.
    for r in refs.iter().filter(|r| r.on.is_empty()) {
        let key = face_key(r.body, r.face);
        lost.push((key.clone(), r.material.clone()));
        if found.contains(&key) || out_materials.contains_key(&key) {
            out_held.materials.insert(key.clone(), r.material.clone());
            if let Some(at) = &r.at {
                out_held.prints.insert(key, at.to_value());
            }
            continue;
        }
        out_materials.insert(key.clone(), r.material.clone());
        match &r.at {
            Some(at) => out_prints.insert(key, at.to_value()),
            None => out_prints.shift_remove(&key),
        };
    }
    for r in refs.iter().filter(|r| !r.on.is_empty()) {
        let (_, _, face_prints) = bodies.iter().find(|(id, ..)| *id == r.body).expect("a ref on a face has its body");
        for f in &r.on {
            let key = face_key(r.body, *f as u64);
            out_materials.insert(key.clone(), r.material.clone());
            out_prints.insert(key.clone(), face_prints[*f].to_value());
            next.refs.insert(key, (r.material.clone(), Some(face_prints[*f].clone()), vec![*f]));
        }
    }
    for key in foreign {
        out_materials.insert(key.clone(), materials[key].clone());
        if let Some(print) = prints.get(key) {
            out_prints.insert(key.clone(), print.clone());
        }
    }
    for (id, etag, face_prints) in bodies {
        next.bodies.insert(id.to_owned(), (etag, face_prints));
    }
    // A print read back from the saved form is the same print, so the next build finds each key in the track.
    for (key, (_, at, _)) in next.refs.iter_mut() {
        *at = out_prints.get(key).and_then(Print::from_value);
    }
    Followed { materials: out_materials, prints: out_prints, track: next, lost, elsewhere: vec![], held: out_held }
}

/// `faceMaterials` and `facePrints` as the app saves them after a first build of `mesh`.
pub fn rekeyed(
    materials: &Map<String, Value>,
    prints: &Map<String, Value>,
    mesh: &[impl FaceMesh],
) -> (Map<String, Value>, Map<String, Value>) {
    let f = follow(materials, prints, mesh, None);
    (f.materials, f.prints)
}
