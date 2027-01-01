//! Where each shown datum sits, from the latest build's `datumPlanes` and `datumMarks`, else the feature's own fields,
//! and which plane a ray lands on.

#[cfg(test)]
#[path = "geom_tests.rs"]
mod tests;

use glam::{DVec2, DVec3, Vec3};
use serde_json::{Map, Value};

use crate::items::{self, reached};
use crate::sketch::Plane;
use crate::viewport::origin_tiles::polygon_distance;

#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Plane { id: String, plane: Plane },
    Axis { id: String, origin: DVec3, dir: DVec3 },
    Point { id: String, at: DVec3 },
    Curve { id: String, lines: Vec<Vec<DVec3>> },
}

impl Mark {
    pub fn id(&self) -> &str {
        match self {
            Mark::Plane { id, .. } | Mark::Axis { id, .. } | Mark::Point { id, .. } | Mark::Curve { id, .. } => id,
        }
    }
}

fn vec3(v: Option<&Value>) -> Option<DVec3> {
    let a = v?.as_array()?;
    Some(DVec3::new(a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?))
}

fn points(v: &Value) -> Vec<DVec3> {
    v.as_array().into_iter().flatten().filter_map(|p| vec3(Some(p))).collect()
}

/// Where the build put the points of the curve `id`, which is elsewhere than typed for those that follow the model.
pub fn curve_points(result: &Map<String, Value>, id: &str) -> Vec<DVec3> {
    result.get("datumMarks").and_then(|m| m.get(id)?.get("points")).map(points).unwrap_or_default()
}

/// The longest line of the curve `id` as the build drew it.
pub fn curve_line(result: &Map<String, Value>, id: &str) -> Option<Vec<DVec3>> {
    let lines = result.get("datumMarks")?.get(id)?.get("lines")?.as_array()?;
    let long = |l: &Vec<DVec3>| l.windows(2).map(|w| w[0].distance(w[1])).sum::<f64>();
    lines.iter().map(points).filter(|l| l.len() > 1).max_by(|a, b| long(a).total_cmp(&long(b)))
}

fn built_plane(result: &Map<String, Value>, id: &str) -> Option<Plane> {
    let r = result.get("datumPlanes")?.get(id)?;
    Plane::from_spec(r)
}

/// A datum plane before the engine built it: its reference plane moved `offset` along the normal.
fn own_plane(f: &Value) -> Option<Plane> {
    let mut p = Plane::from_spec(f.get("plane")?)?;
    p.origin += p.n * f.get("offset").and_then(Value::as_f64).unwrap_or(0.0);
    Some(p)
}

fn datum_plane(f: &Value, result: &Map<String, Value>, id: &str) -> Option<Plane> {
    built_plane(result, id).or_else(|| own_plane(f))
}

/// The datum plane `id`, also one whose eye is off.
pub fn plane_named(doc: &Map<String, Value>, result: &Map<String, Value>, id: &str) -> Option<Plane> {
    let f = reached(doc).iter().find(|f| f.get("id").and_then(Value::as_str) == Some(id))?;
    let plane = f.get("type").and_then(Value::as_str) == Some("datumPlane") && !items::suppressed(doc, id);
    plane.then(|| datum_plane(f, result, id))?
}

/// The visible Origin planes, then each visible datum before the rollback marker and not suppressed.
pub fn marks(doc: &Map<String, Value>, result: &Map<String, Value>) -> Vec<Mark> {
    let mut out: Vec<Mark> = ["XY", "XZ", "YZ"]
        .into_iter()
        .filter(|id| items::plane_visible(doc, id))
        .filter_map(|id| Some(Mark::Plane { id: id.into(), plane: Plane::named(id)? }))
        .collect();
    for f in reached(doc) {
        let Some(id) = f.get("id").and_then(Value::as_str) else { continue };
        if items::suppressed(doc, id) || !items::plane_visible(doc, id) {
            continue;
        }
        let mark = result.get("datumMarks").and_then(|m| m.get(id));
        let found = match f.get("type").and_then(Value::as_str) {
            Some("datumPlane") => datum_plane(f, result, id).map(|plane| Mark::Plane { id: id.into(), plane }),
            Some("datumAxis") => {
                let origin = vec3(mark.and_then(|m| m.get("origin"))).or_else(|| vec3(f.get("origin")));
                let dir = vec3(mark.and_then(|m| m.get("dir"))).or_else(|| vec3(f.get("dir")));
                origin.zip(dir.and_then(|d| d.try_normalize())).map(|(origin, dir)| Mark::Axis {
                    id: id.into(),
                    origin,
                    dir,
                })
            }
            Some("datumPoint") => vec3(mark.and_then(|m| m.get("position")))
                .or_else(|| vec3(f.get("point")))
                .map(|at| Mark::Point { id: id.into(), at }),
            Some("curve") => {
                let lines = mark.and_then(|m| m.get("lines")).and_then(Value::as_array);
                lines.map(|l| Mark::Curve { id: id.into(), lines: l.iter().map(points).collect() })
            }
            _ => None,
        };
        out.extend(found);
    }
    out
}

/// A plane's square, `half` from its origin each way, as sketch coordinates.
pub fn square(half: f64) -> [DVec2; 4] {
    [DVec2::new(-half, -half), DVec2::new(half, -half), DVec2::new(half, half), DVec2::new(-half, half)]
}

/// How close to a plane square seen edge on a press takes it, in pixels.
const EDGE_ON_PX: f64 = 10.0;

/// The nearest plane square seen nearly edge on within reach of `p` on screen, where a ray all but misses it.
/// `project` gives None behind the eye.
pub fn edge_on_under(
    marks: &[Mark],
    half: f64,
    p: DVec2,
    project: impl Fn(DVec3) -> Option<DVec2>,
) -> Option<(&str, f64)> {
    marks
        .iter()
        .filter_map(|m| {
            let Mark::Plane { id, plane } = m else { return None };
            let c: Vec<DVec2> = square(half).iter().map(|q| project(plane.to_3d(*q))).collect::<Option<_>>()?;
            let (d1, d2) = (c[2] - c[0], c[3] - c[1]);
            let long = d1.length().max(d2.length()).max(1e-9);
            let reach = EDGE_ON_PX - d1.perp_dot(d2).abs() / 2.0 / long / 2.0;
            let d = polygon_distance(p, &c);
            (reach > 0.0 && d <= reach).then_some((id.as_str(), d))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// The plane square a ray meets first, and how far along it.
pub fn plane_under<'a>(marks: &'a [Mark], half: f64, origin: Vec3, dir: Vec3) -> Option<(&'a str, f64)> {
    marks
        .iter()
        .filter_map(|m| match m {
            Mark::Plane { id, plane } => {
                let q = plane.hit(origin, dir)?;
                let t = (plane.to_3d(q) - origin.as_dvec3()).length();
                (q.x.abs() <= half && q.y.abs() <= half).then_some((id.as_str(), t))
            }
            _ => None,
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
}
