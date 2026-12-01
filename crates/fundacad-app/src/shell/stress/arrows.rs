//! FundaCAD 1's force arrows from panels.ts `glyphModel`: one per force load, on the area centre of its faces when it
//! has any, else on its first spot, pointing the way the force pushes.

use fundacad_client::Body;
use glam::DVec3;
use serde_json::Value;

use super::model::{force_direction, LoadKind, Setup, LOAD_COLOR};
use crate::viewport::stress_overlay::arrows::ForceArrow;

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

/// The face of `b` a selector names, by the point it keeps on the face: the face of the triangle nearest it.
pub fn face_of(b: &Body, selector: &Value) -> Option<u32> {
    let fp = |k: &str| v3(selector.get("fp")?.get(k));
    let p = v3(selector.get("point")).or_else(|| fp("centroid")).or_else(|| fp("mid"))?;
    let tris = b.indices.len() / 3;
    let near = (0..tris)
        .filter_map(|t| Some((t, closest_on_triangle(p, triangle(b, t)?).distance_squared(p))))
        .min_by(|x, y| x.1.total_cmp(&y.1))?;
    b.face_ids.get(near.0).copied()
}

/// panels.ts `areaCentre`: the area weighted centre of the faces' triangles, None when they have no area.
pub fn area_centre(b: &Body, faces: &[u32]) -> Option<DVec3> {
    let (mut sum, mut area) = (DVec3::ZERO, 0.);
    for t in 0..b.indices.len() / 3 {
        if !b.face_ids.get(t).is_some_and(|f| faces.contains(f)) {
            continue;
        }
        let Some([p, q, r]) = triangle(b, t) else { continue };
        let a = (q - p).cross(r - p).length() / 2.;
        sum += (p + q + r) / 3. * a;
        area += a;
    }
    (area > 0.).then(|| sum / area)
}

/// The arrows of the study's force loads on `body`, the analysed body as shown, None when it is hidden or gone.
pub fn force_arrows(s: &Setup, body: Option<&Body>) -> Vec<ForceArrow> {
    let Some(b) = body else { return Vec::new() };
    let mut out = Vec::new();
    for l in s.loads.iter().filter(|l| l.kind == LoadKind::Force) {
        let mut faces: Vec<u32> = l.faces.selectors.iter().filter_map(|sel| face_of(b, sel)).collect();
        faces.sort_unstable();
        faces.dedup();
        let anchor = area_centre(b, &faces).or_else(|| v3(l.spots.first()?.get("at")));
        let (Some(at), Ok(dir)) = (anchor, force_direction(l)) else { continue };
        let force = if l.force.is_finite() { l.force } else { 0. };
        // The sign is part of the direction, so the arrow points the way the load really pushes.
        let sign = if force < 0. { -1. } else { 1. };
        out.push(ForceArrow {
            at: at.to_array(),
            dir: dir.map(|c| c * sign + 0.),
            force: force.abs(),
            color: LOAD_COLOR,
        });
    }
    out
}

#[cfg(test)]
#[path = "arrows_tests.rs"]
mod tests;
