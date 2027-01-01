//! Model areas a guide points at, named with FundaCAD 1's viewport/modelSelectors.ts: `body1:top`, `body1:index=3`,
//! `body1:between top front`, `body1:near=10,0,5` or a body id.

#[cfg(test)]
#[path = "point_at_tests.rs"]
mod tests;

use std::collections::{BTreeMap, HashMap};

use glam::{DVec2, Vec3};
use gpui::{Bounds, Pixels, Point};

use super::edges::{midpoint, Lines};
use super::resolve::{closest_on_triangle, line_distance};
use super::scene::{Scene, SceneBody};
use super::Viewport;

/// Cosine of 2 degrees, how far a face may lean from the direction it was named by.
const MATCH_COS: f32 = 0.999_390_8;
/// Cosine of 1 degree.
const PLANAR_COS: f32 = 0.999_847_7;
/// Candidates named in a refusal.
const NEAR: usize = 5;
const NAMED: [(&str, Vec3); 12] = [
    ("top", Vec3::Z),
    ("bottom", Vec3::NEG_Z),
    ("front", Vec3::NEG_Y),
    ("back", Vec3::Y),
    ("left", Vec3::NEG_X),
    ("right", Vec3::X),
    ("+x", Vec3::X),
    ("-x", Vec3::NEG_X),
    ("+y", Vec3::Y),
    ("-y", Vec3::NEG_Y),
    ("+z", Vec3::Z),
    ("-z", Vec3::NEG_Z),
];

/// Why nothing answers a selector, in English for the assistant, with selectors that would.
pub type Miss = (String, Vec<String>);

fn miss<T>(why: impl Into<String>) -> Result<T, Miss> {
    Err((why.into(), Vec::new()))
}

struct Face {
    index: u32,
    tris: Vec<[Vec3; 3]>,
    area: f32,
    normal: Vec3,
    centroid: Vec3,
    planar: bool,
}

impl Face {
    fn new(index: u32, tris: Vec<[Vec3; 3]>) -> Face {
        let cross = |t: &[Vec3; 3]| (t[1] - t[0]).cross(t[2] - t[0]);
        let (mut sum, mut centroid, mut area) = (Vec3::ZERO, Vec3::ZERO, 0.);
        for t in &tris {
            let c = cross(t);
            let a = c.length() / 2.;
            (sum, centroid, area) = (sum + c, centroid + (t[0] + t[1] + t[2]) / 3. * a, area + a);
        }
        let normal = sum.normalize_or_zero();
        let planar = tris.iter().all(|t| cross(t).try_normalize().is_none_or(|n| n.dot(normal) >= PLANAR_COS));
        Face { index, tris, area, normal, centroid: centroid / area.max(f32::MIN_POSITIVE), planar }
    }

    fn distance(&self, p: Vec3) -> f32 {
        self.tris.iter().map(|&[a, b, c]| closest_on_triangle(p, a, b, c).distance(p)).fold(f32::INFINITY, f32::min)
    }

    /// The sides only one of its triangles has.
    fn outline(&self) -> Vec<Vec<Vec3>> {
        let key = |v: Vec3| (v * 1e4).round().as_ivec3().to_array();
        let mut sides: HashMap<_, (usize, [Vec3; 2])> = HashMap::new();
        for &[a, b, c] in &self.tris {
            for (p, q) in [(a, b), (b, c), (c, a)] {
                let (kp, kq) = (key(p), key(q));
                sides.entry((kp.min(kq), kp.max(kq))).or_insert((0, [p, q])).0 += 1;
            }
        }
        sides.into_values().filter(|(n, _)| *n == 1).map(|(_, side)| side.to_vec()).collect()
    }
}

fn faces(b: &SceneBody) -> Vec<Face> {
    let mut by_face: BTreeMap<u32, Vec<[Vec3; 3]>> = BTreeMap::new();
    for t in b.indices.chunks_exact(3) {
        let [a, u, v] = [0, 1, 2].map(|k| b.vertices[t[k] as usize].position());
        let first = &b.vertices[t[0] as usize];
        // An imported mesh may wind its triangles inwards.
        let tri = if (u - a).cross(v - a).dot(first.normal()) < 0. { [a, v, u] } else { [a, u, v] };
        by_face.entry(first.face).or_default().push(tri);
    }
    by_face.into_iter().map(|(i, tris)| Face::new(i, tris)).collect()
}

fn vec(text: &str, what: &str) -> Result<Vec3, Miss> {
    let parts: Option<Vec<f32>> =
        text.split(',').map(|p| p.trim().parse().ok().filter(|n: &f32| n.is_finite())).collect();
    match parts.as_deref() {
        Some(&[x, y, z]) => Ok(Vec3::new(x, y, z)),
        _ => miss(format!("{what} needs three numbers like 10,0,5, got \"{text}\"")),
    }
}

/// The bodies a selector may mean, and its words without the body's name.
fn split(scene: &Scene, sel: &str) -> Result<(Vec<usize>, String), Miss> {
    let sel = sel.trim().to_lowercase();
    let named = sel.split_once(':').filter(|(name, _)| !name.contains(['=', ' ']));
    let Some((name, words)) = named else { return Ok(((0..scene.bodies.len()).collect(), sel)) };
    let says = |f: fn(&SceneBody) -> &str| scene.bodies.iter().position(|b| f(b).to_lowercase() == name);
    match says(|b| &b.source.id).or_else(|| says(|b| &b.source.name)) {
        Some(i) => Ok((vec![i], words.trim().to_string())),
        None => {
            Err((format!("no body \"{name}\""), scene.bodies.iter().take(NEAR).map(|b| b.source.id.clone()).collect()))
        }
    }
}

fn only(scene: &Scene, bodies: &[usize], words: &str) -> Result<usize, Miss> {
    let named = || bodies.iter().take(NEAR).map(|&b| format!("{}:{words}", scene.bodies[b].source.id)).collect();
    match bodies {
        [] => miss("there is no body on screen"),
        [one] => Ok(*one),
        many => Err((format!("{} bodies, name one", many.len()), named())),
    }
}

fn axis(n: Vec3) -> String {
    let i = n.abs().max_position();
    format!("{}{}", if n[i] >= 0. { "+" } else { "-" }, ["x", "y", "z"][i])
}

fn face(scene: &Scene, bodies: &[usize], words: &str) -> Result<Face, Miss> {
    if let Some(at) = words.strip_prefix("near=") {
        let p = vec(at, "near=")?;
        let all = bodies.iter().flat_map(|&b| faces(&scene.bodies[b]));
        let near = all.map(|f| (f.distance(p), f)).min_by(|a, b| a.0.total_cmp(&b.0));
        return near.map_or_else(|| miss("there is no face on screen"), |(_, f)| Ok(f));
    }
    let body = &scene.bodies[only(scene, bodies, words)?];
    let id = &body.source.id;
    let mut all = faces(body);
    if let Some(i) = words.strip_prefix("index=") {
        let last = all.last().map_or(0, |f| f.index);
        let hit = i.parse::<u32>().ok().and_then(|i| all.iter().position(|f| f.index == i));
        return hit.map_or_else(|| miss(format!("{id} has faces 0 to {last}, not {i}")), |at| Ok(all.swap_remove(at)));
    }
    let named = NAMED.iter().find(|(n, _)| *n == words).map(|(_, d)| Ok(*d));
    if let Some(dir) = named.or_else(|| Some(vec(words.strip_prefix("normal=")?, "normal="))) {
        let dir = dir?.normalize_or_zero();
        let facing = |f: &Face| f.planar && f.normal.dot(dir) >= MATCH_COS;
        let most = all.iter().filter(|f| facing(f)).map(|f| f.area).fold(0., f32::max);
        let at = (0..all.len())
            .filter(|&i| facing(&all[i]) && all[i].area >= most * 0.999)
            .max_by(|&a, &b| all[a].centroid.dot(dir).total_cmp(&all[b].centroid.dot(dir)));
        return at.map(|at| all.swap_remove(at)).ok_or_else(|| {
            all.sort_by(|a, b| b.area.total_cmp(&a.area));
            let row = |f: &Face| {
                let way = if f.planar { axis(f.normal) } else { "curved".into() };
                format!("{id}:index={} {way} area {}", f.index, f.area.round())
            };
            (format!("{id} has no flat face facing {words}"), all.iter().take(NEAR).map(row).collect())
        });
    }
    let mut asked = words.split_whitespace();
    let (size, kind) = (asked.next().unwrap_or_default(), asked.next());
    if matches!(size, "largest" | "smallest") && matches!(kind, None | Some("planar" | "curved")) {
        all.retain(|f| kind.is_none_or(|k| (k == "planar") == f.planar));
        let sign = if size == "largest" { 1. } else { -1. };
        let best = all.into_iter().max_by(|a, b| (a.area * sign).total_cmp(&(b.area * sign)));
        return best.map_or_else(|| miss(format!("{id} has no {} face", kind.unwrap_or("drawn"))), Ok);
    }
    miss(format!(
        "cannot read face selector \"{words}\", use top, bottom, front, back, left, right, +x, normal=x,y,z, largest, \
         smallest, near=x,y,z or index=n"
    ))
}

fn length(line: &[Vec3]) -> f32 {
    line.windows(2).map(|w| w[0].distance(w[1])).sum()
}

fn edge(scene: &Scene, lines: &[Lines], bodies: &[usize], words: &str) -> Result<Vec<Vec3>, Miss> {
    let of = |b: usize| lines.get(b).into_iter().flat_map(|l| l.iter()).filter(|l| !l.is_empty());
    let none = |best: Option<&Vec<Vec3>>| best.map_or_else(|| miss("there is no edge on screen"), |l| Ok(l.clone()));
    if let Some(at) = words.strip_prefix("near=") {
        let p = vec(at, "near=")?;
        let all = bodies.iter().flat_map(|&b| of(b));
        return none(all.min_by(|a, b| line_distance(a, p).total_cmp(&line_distance(b, p))));
    }
    let bi = only(scene, bodies, words)?;
    match words.split_whitespace().collect::<Vec<_>>()[..] {
        ["longest"] => none(of(bi).max_by(|a, b| length(a).total_cmp(&length(b)))),
        ["shortest"] => none(of(bi).min_by(|a, b| length(a).total_cmp(&length(b)))),
        ["between", a, b] => {
            let (fa, fb) = (face(scene, &[bi], a)?, face(scene, &[bi], b)?);
            let diag = scene.aabb().map_or(100., |(lo, hi)| lo.distance(hi));
            let tol = (diag * 2e-3).max(1e-3);
            let on = |p: Vec3| fa.distance(p) <= tol && fb.distance(p) <= tol;
            let found: Vec<_> =
                of(bi).filter(|l| l.iter().filter(|p| !on(**p)).count() <= l.len() / 10).cloned().collect();
            let id = &scene.bodies[bi].source.id;
            match &found[..] {
                [] => miss(format!("no edge between {a} and {b} on {id}")),
                [one] => Ok(one.clone()),
                many => {
                    let at = |l: &Vec<Vec3>| {
                        let m = midpoint(l).unwrap_or_default();
                        let r = |v: f32| (v * 100.).round() / 100.;
                        format!("{id}:edge near={},{},{}", r(m.x), r(m.y), r(m.z))
                    };
                    let near = many.iter().take(NEAR).map(at).collect();
                    Err((format!("{} edges between {a} and {b}, pick one by near=", many.len()), near))
                }
            }
        }
        _ => miss(format!(
            "cannot read edge selector \"{words}\", use near=x,y,z, between <face> <face>, longest or shortest"
        )),
    }
}

/// The lines around what `sel` names: a body's edges, a face's outline or one edge.
fn outline(scene: &Scene, lines: &[Lines], sel: &str) -> Result<Vec<Vec<Vec3>>, Miss> {
    let id = sel.trim();
    if let Some(b) = scene.body_index(id.strip_prefix("body:").unwrap_or(id)) {
        return Ok(lines.get(b).map(|l| l.to_vec()).unwrap_or_default());
    }
    let (bodies, words) = split(scene, sel)?;
    let first = words.split_whitespace().next().unwrap_or_default();
    if matches!(first, "between" | "longest" | "shortest" | "edge") {
        let words = words.strip_prefix("edge ").unwrap_or(&words).trim();
        return Ok(vec![edge(scene, lines, &bodies, words)?]);
    }
    Ok(face(scene, &bodies, &words)?.outline())
}

/// An outline kept for the build it was read from, as reading a face walks all triangles of its body.
#[derive(Default)]
pub struct Outline(Option<(u64, String, Result<Vec<Vec<Vec3>>, Miss>)>);

/// What a guide knows of the open sketch.
pub struct SketchFacts {
    pub lines: usize,
    pub regions: usize,
    /// What is drawn and the origin with some room around it, in window space.
    pub at: Option<Bounds<Pixels>>,
}

/// Room kept free around a sketch's origin in mm.
const ROOM: f64 = 50.;

impl Viewport {
    /// The view of the model, in window space.
    pub fn canvas_box(&self) -> Bounds<Pixels> {
        self.win.bounds
    }

    pub fn sketch_facts(&self) -> Option<SketchFacts> {
        let e = self.sketch.as_ref()?;
        let areas = e.arrangement();
        let drawn = e.solved.entities.iter().flat_map(|x| x.dim_ref_points()).map(|(_, p)| DVec2::new(p.x, p.y));
        let room = [DVec2::splat(-ROOM), DVec2::splat(ROOM), DVec2::new(-ROOM, ROOM), DVec2::new(ROOM, -ROOM)];
        let points = drawn.chain(areas.regions.iter().flatten().copied()).chain(room);
        let project = self.projector();
        let at = super::tool_focus::around(points.filter_map(|p| project(e.plane.to_3d(p).as_vec3())), self.win.bounds);
        let lines = e.entities.iter().filter(|x| x["type"] == "line").count();
        Some(SketchFacts { lines, regions: areas.regions.len(), at })
    }

    /// The size typed into a running fillet or chamfer, which the view's own keys type.
    pub fn typed_size(&self) -> Option<(&'static str, String)> {
        let field = if self.edge_readout()?.fillet { "radius" } else { "distance" };
        Some((field, self.blend.as_ref()?.typed()?.to_string()))
    }

    /// The outline of what `sel` names, in window space. Empty while all of it is behind the camera.
    pub fn point_at(&self, sel: &str, kept: &mut Outline) -> Result<Vec<Vec<Point<Pixels>>>, Miss> {
        let revision = self.scene.revision;
        if kept.0.as_ref().is_none_or(|(r, s, _)| *r != revision || s != sel) {
            kept.0 = Some((revision, sel.to_string(), outline(&self.scene, self.picking.lines(), sel)));
        }
        let found = kept.0.as_ref().expect("read just now").2.as_ref().map_err(Clone::clone)?;
        let project = self.projector();
        let drawn = |l: &Vec<Vec3>| l.iter().map(|p| project(*p)).collect::<Option<Vec<_>>>();
        Ok(found.iter().filter_map(drawn).collect())
    }
}
