//! Finds the face, edge or body a stored target means on the current build, by the point a `nearest` selector keeps.

#[cfg(test)]
#[path = "resolve_tests.rs"]
mod tests;

use std::collections::HashMap;

use glam::Vec3;
use serde_json::Value;

use super::edges;
use super::scene::Scene;
use crate::selection::Pick;

pub fn resolve(scene: &Scene, lines: &[edges::Lines], entry: &Value) -> Option<Pick> {
    resolve_with(scene, lines, entry, &mut Boxes::default())
}

const BLOCK: usize = 128;

/// The boxes of each body asked for so far, its edges and its triangles in blocks of `BLOCK`, so many targets of one
/// body do not each measure all of it.
#[derive(Default)]
pub struct Boxes {
    edges: HashMap<usize, Vec<(Vec3, Vec3)>>,
    faces: HashMap<usize, Vec<(Vec3, Vec3)>>,
}

fn around(points: impl Iterator<Item = Vec3>) -> (Vec3, Vec3) {
    points.fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), p| (lo.min(p), hi.max(p)))
}

/// The first of the nearest items: `measure` gives the distance of one block's nearest item and that item, and blocks
/// whose box lies further away than one already found are left out.
fn nearest(
    boxes: &[(Vec3, Vec3)],
    at: Vec3,
    mut measure: impl FnMut(usize) -> Option<(f32, usize)>,
) -> Option<(f32, usize)> {
    let away = |b: &(Vec3, Vec3)| at.clamp(b.0, b.1).distance(at);
    let full = |b: &&(Vec3, Vec3)| b.0.cmple(b.1).all();
    let (seed, _) = boxes.iter().enumerate().filter(|(_, b)| full(b)).min_by(|a, b| away(a.1).total_cmp(&away(b.1)))?;
    let mut best = measure(seed)?;
    for (i, _) in boxes.iter().enumerate().filter(|(i, b)| *i != seed && full(b)) {
        // The box and the item inside it round apart by a hair.
        if away(&boxes[i]) > best.0 * 1.0001 + at.length() * 1e-6 {
            continue;
        }
        if let Some(found) = measure(i) {
            if found.0 < best.0 || found.0 == best.0 && found.1 < best.1 {
                best = found;
            }
        }
    }
    Some(best)
}

pub fn resolve_with(scene: &Scene, lines: &[edges::Lines], entry: &Value, boxes: &mut Boxes) -> Option<Pick> {
    if let Some(pick) = crate::tools::cutters::drawn(entry) {
        return Some(pick);
    }
    let entry = crate::tools::joint::face_of(entry);
    let whole = || entry.get("body").filter(|_| entry.get("kind").is_none())?.as_str();
    if let Some(id) = entry.as_str().or_else(whole) {
        return scene.body_index(id).map(|_| Pick::Body { body: id.into() });
    }
    let body = entry.get("body")?.as_str()?;
    let at = entry.get("point")?.as_array()?;
    let at: Vec<f32> = at.iter().filter_map(Value::as_f64).map(|c| c as f32).collect();
    let at = Vec3::from_slice(at.get(..3)?);
    let bi = scene.body_index(body)?;
    match entry.get("kind")?.as_str()? {
        "edge" => {
            let lines = lines.get(bi)?;
            let made = || lines.iter().map(|l| around(l.iter().copied())).collect();
            let known = boxes.edges.entry(bi).or_insert_with(made);
            let (_, edge) = nearest(known, at, |i| Some((line_distance(&lines[i], at), i)))?;
            let mid = edges::midpoint(&lines[edge])?;
            let dir = edges::straight(&lines[edge]).map(|d| d.to_array());
            Some(Pick::Edge { body: body.into(), edge: edge as u32, mid: mid.to_array(), dir })
        }
        "face" => {
            let b = &scene.bodies[bi];
            let corner = |i: u32| b.vertices[i as usize].position();
            let made = || b.indices.chunks(3 * BLOCK).map(|c| around(c.iter().map(|i| corner(*i)))).collect();
            let known = boxes.faces.entry(bi).or_insert_with(made);
            let (_, tri) = nearest(known, at, |block| {
                let first = block * BLOCK;
                let tris = b.indices[3 * first..].chunks_exact(3).take(BLOCK).enumerate();
                let away = |(k, t): (usize, &[u32])| {
                    let near = closest_on_triangle(at, corner(t[0]), corner(t[1]), corner(t[2]));
                    (near.distance(at), first + k)
                };
                tris.map(away).min_by(|a, b| a.0.total_cmp(&b.0))
            })?;
            let tri = &b.indices[3 * tri..][..3];
            let [p, q, r] = [0, 1, 2].map(|k| corner(tri[k]));
            let (face, n) = (b.vertices[tri[0] as usize].face, (q - p).cross(r - p));
            Some(Pick::Face { body: body.into(), face, point: at.to_array(), normal: n.normalize_or_zero().to_array() })
        }
        _ => None,
    }
}

pub(super) fn line_distance(line: &[Vec3], at: Vec3) -> f32 {
    line.windows(2)
        .map(|s| {
            let d = s[1] - s[0];
            let t =
                if d.length_squared() > 0.0 { ((at - s[0]).dot(d) / d.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
            (s[0] + d * t).distance(at)
        })
        .fold(f32::INFINITY, f32::min)
}

/// Ericson's closest point on a triangle.
pub(super) fn closest_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let denom = 1.0 / (va + vb + vc);
    a + ab * (vb * denom) + ac * (vc * denom)
}
