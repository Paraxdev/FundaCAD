//! The `bodyOutline` op: bodies seen from a direction as flat curves in millimetres, hidden lines sorted out, with the
//! centres and axes of their round faces.

use std::collections::HashSet;
use std::f64::consts::{PI, TAU};
use std::time::Duration;

use fundacad_engine::error_result;
use fundacad_protocol::JobResult;
use glam::DVec3;
use opencascade::primitives::Shape;
use opencascade_sys::face_query as fq;
use opencascade_sys::hlr;
use serde_json::{json, Map, Value};

use crate::builder::{FResult, Fail, FeatureError, Watch};
use crate::export::flat::{chain, segs_of_edge, tolerance, Seg};
use crate::features::resize::surface::{surf, Surf};
use crate::inspect::rebuild_request;
use crate::kernel::{self, Frame, Kind};
use crate::select::entity::py_round;
use crate::topo::face_wraps;

pub const MAX_VIEWS: usize = 24;
const MAX_POINTS: usize = 500_000;
/// The exact removal compares every edge with every face, past this many faces the mesh one takes over.
const EXACT_FACES: usize = 600;
const VIEW_BEATS: Duration = Duration::from_secs(300);
const MESH_ANGLE: f64 = 0.2;
const SAME: f64 = 1e-4;
const SQUARE: f64 = 1e-6;

#[derive(Default)]
struct Drawn {
    visible: Vec<Seg>,
    smooth: Vec<Seg>,
    hidden: Vec<Seg>,
    exact: bool,
}

#[derive(Default, Debug, PartialEq)]
struct Rounds {
    /// x, y and radius of what is seen end on.
    centers: Vec<[f64; 3]>,
    /// Both ends of what is seen from the side.
    axes: Vec<[f64; 4]>,
}

fn flat_frame() -> Frame {
    Frame { origin: [0.0; 3], x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], z: [0.0, 0.0, 1.0] }
}

fn vec3(v: &Value) -> Option<DVec3> {
    let a = v.as_array().filter(|a| a.len() == 3)?;
    let p = DVec3::new(a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?);
    p.is_finite().then_some(p)
}

/// `from` points at the viewer and `up` to the top of the sheet. The origin stays the model's, so views line up.
fn view_frame(view: &Value) -> Result<Frame, String> {
    let ask = || "a view needs 'from' and 'up', two directions that are not parallel".to_owned();
    let read = |k: &str| view.get(k).and_then(vec3).and_then(DVec3::try_normalize).ok_or_else(ask);
    let (from, up) = (read("from")?, read("up")?);
    let x = up.cross(from);
    if x.length() < SQUARE {
        return Err(ask());
    }
    Ok(Frame::new([0.0; 3], x.normalize().into(), from.into()))
}

fn key(s: &Seg) -> Vec<i64> {
    let q = |v: f64| (v / SAME / 10.0).round() as i64;
    let pair = |a: [f64; 2], b: [f64; 2], tag: i64| {
        let (a, b) = ([q(a[0]), q(a[1])], [q(b[0]), q(b[1])]);
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        vec![tag, a[0], a[1], b[0], b[1]]
    };
    match s {
        Seg::Line(a, b) => pair(*a, *b, 0),
        Seg::Circle { c, r } => vec![1, q(c[0]), q(c[1]), q(*r)],
        Seg::Arc { c, r, a0, sweep } => {
            let mid = a0 + sweep / 2.0;
            let mut k = pair(s.start(), s.end(), 2);
            k.extend([q(c[0] + r * mid.cos()), q(c[1] + r * mid.sin())]);
            k
        }
        Seg::Poly(p) => {
            let mut k = pair(p[0], p[p.len() - 1], 3);
            let (m, n) = (p[(p.len() - 1) / 2], p[p.len() / 2]);
            k.extend([p.len() as i64, q((m[0] + n[0]) / 2.0), q((m[1] + n[1]) / 2.0)]);
            k
        }
    }
}

/// Mesh lines come as one short piece per triangle.
fn joined(segs: Vec<Seg>) -> Vec<Seg> {
    chain(segs)
        .into_iter()
        .map(|path| match path.segs.as_slice() {
            [one] => one.clone(),
            many => {
                let mut pts = vec![many[0].start()];
                pts.extend(many.iter().map(Seg::end));
                Seg::Poly(pts)
            }
        })
        .collect()
}

fn occt(e: cxx::Exception) -> Fail {
    Fail::Internal(e.what().split(':').next().unwrap_or("Standard_Failure").trim().to_owned())
}

fn draw(shape: &Shape, frame: &Frame, hidden: bool, tol: f64, budget: &mut usize) -> FResult<Drawn> {
    let (o, n, x) = (frame.origin, frame.z, frame.x);
    let at = [o[0], o[1], o[2], n[0], n[1], n[2], x[0], x[1], x[2]];
    let exact = kernel::count(shape, Kind::Face) <= EXACT_FACES;
    let raw = match exact {
        true => hlr::HLR_outline(shape.raw(), &at, hidden),
        // Meshed on a copy, the body keeps the mesh the view shows.
        false => hlr::HLR_outline_mesh(kernel::copy_topology(shape)?.raw(), &at, hidden, tol.max(0.02), MESH_ANGLE),
    };
    let parts = kernel::children(&Shape::from_raw(raw.map_err(occt)?));
    let flat = flat_frame();
    let mut seen = HashSet::new();
    let mut lines = |part: Option<&Shape>| -> FResult<Vec<Seg>> {
        let mut out = Vec::new();
        for edge in part.map(|p| kernel::subshapes(p, Kind::Edge)).unwrap_or_default() {
            match segs_of_edge(&edge, &flat, tol, budget) {
                Ok(Some(s)) => out.extend(seen.insert(key(&s)).then_some(s)),
                Ok(None) | Err(Fail::Internal(_)) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(if exact { out } else { joined(out) })
    };
    let visible = lines(parts.first())?;
    let smooth = lines(parts.get(1))?;
    let hidden = lines(parts.get(2))?;
    Ok(Drawn { visible, smooth, hidden, exact })
}

struct Axis {
    dir: DVec3,
    at: DVec3,
    low: f64,
    high: f64,
    /// Radius, whether one face closes on itself, and the angles the faces of that radius reach.
    turns: Vec<(f64, bool, Vec<f64>)>,
}

impl Axis {
    /// The widest radius that goes at least half way round, which leaves out rounded corners.
    fn radius(&self) -> Option<f64> {
        let round = |angles: &[f64]| {
            let mut a = angles.to_vec();
            a.sort_by(f64::total_cmp);
            let last = a.first().zip(a.last()).map_or(TAU, |(f, l)| f + TAU - l);
            a.windows(2).map(|w| w[1] - w[0]).fold(last, f64::max) <= PI + 0.02
        };
        self.turns.iter().filter(|(_, wraps, a)| *wraps || round(a)).map(|t| t.0).reduce(f64::max)
    }
}

fn boundary(face: &Shape) -> Vec<DVec3> {
    let ts = [0.0, 0.25, 0.5, 0.75, 1.0];
    let mut out = [0.0; 15];
    let mut points = Vec::new();
    for edge in kernel::subshapes(face, Kind::Edge) {
        if fq::FQ_edge_positions(edge.raw(), &ts, &mut out).is_ok() {
            points.extend(out.chunks_exact(3).map(DVec3::from_slice));
        }
    }
    points
}

fn axes_of(shape: &Shape) -> Vec<Axis> {
    let mut found: Vec<Axis> = Vec::new();
    for face in kernel::subshapes(shape, Kind::Face) {
        let (dir, at, r) = match surf(&face) {
            Surf::Cyl { dir, loc, r } => (dir, loc, Some(r)),
            Surf::Cone { dir, apex, .. } => (dir, apex, None),
            _ => continue,
        };
        let same = |a: &Axis| a.dir.cross(dir).length() < SQUARE && (at - a.at).cross(a.dir).length() < SAME;
        let k = found.iter().position(same).unwrap_or_else(|| {
            found.push(Axis { dir, at, low: f64::MAX, high: f64::MIN, turns: Vec::new() });
            found.len() - 1
        });
        let axis = &mut found[k];
        let (u, v) = axis.dir.any_orthonormal_pair();
        let mut angles = Vec::new();
        for p in boundary(&face) {
            let d = p - axis.at;
            axis.low = axis.low.min(d.dot(axis.dir));
            axis.high = axis.high.max(d.dot(axis.dir));
            angles.push(d.dot(v).atan2(d.dot(u)));
        }
        if let Some(r) = r {
            let k = axis.turns.iter().position(|t| (t.0 - r).abs() < SAME).unwrap_or_else(|| {
                axis.turns.push((r, false, Vec::new()));
                axis.turns.len() - 1
            });
            axis.turns[k].1 |= face_wraps(&face);
            axis.turns[k].2.extend(angles);
        }
    }
    found
}

fn rounds(axes: &[Axis], frame: &Frame) -> Rounds {
    let (x, y, z) = (DVec3::from(frame.x), DVec3::from(frame.y), DVec3::from(frame.z));
    let on = |p: DVec3| [p.dot(x), p.dot(y)];
    let mut out = Rounds::default();
    for a in axes.iter().filter(|a| a.low < a.high) {
        let Some(r) = a.radius() else { continue };
        let along = a.dir.dot(z).abs();
        if along > 1.0 - SQUARE {
            let [cx, cy] = on(a.at);
            match out.centers.iter_mut().find(|c| (c[0] - cx).hypot(c[1] - cy) < SAME) {
                Some(c) => c[2] = c[2].max(r),
                None => out.centers.push([cx, cy, r]),
            }
        } else if along < SQUARE {
            let (p, q) = (on(a.at + a.dir * a.low), on(a.at + a.dir * a.high));
            let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < SAME;
            let known = out.axes.iter().any(|l| {
                let (s, e) = ([l[0], l[1]], [l[2], l[3]]);
                (near(s, p) && near(e, q)) || (near(s, q) && near(e, p))
            });
            if !known {
                out.axes.push([p[0], p[1], q[0], q[1]]);
            }
        }
    }
    out
}

fn num(x: f64) -> Value {
    json!(py_round(x, 5) + 0.0)
}

fn wire(segs: &[Seg]) -> Value {
    let row = |tag: &str, v: &[f64]| {
        let mut out = vec![json!(tag)];
        out.extend(v.iter().map(|x| num(*x)));
        Value::Array(out)
    };
    let one = |s: &Seg| match s {
        Seg::Line(a, b) => row("line", &[a[0], a[1], b[0], b[1]]),
        Seg::Circle { c, r } => row("circle", &[c[0], c[1], *r]),
        Seg::Arc { c, r, a0, sweep } => row("arc", &[c[0], c[1], *r, *a0, *sweep]),
        Seg::Poly(p) => row("poly", &p.concat()),
    };
    Value::Array(segs.iter().map(one).collect())
}

fn numbers<const N: usize>(rows: &[[f64; N]]) -> Value {
    json!(rows.iter().map(|r| r.map(num).to_vec()).collect::<Vec<_>>())
}

fn view_reply(d: &Drawn, r: &Rounds) -> Value {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    d.visible.iter().chain(&d.hidden).for_each(|s| s.grow(&mut b));
    json!({
        "visible": wire(&d.visible),
        "smooth": wire(&d.smooth),
        "hidden": wire(&d.hidden),
        "centers": numbers(&r.centers),
        "axes": numbers(&r.axes),
        "bounds": if b[0] <= b[2] { json!(b.map(num)) } else { Value::Null },
        "exact": d.exact,
    })
}

fn fail_text(f: Fail) -> String {
    match f {
        Fail::Value { message, .. } => message,
        Fail::Missing(k) => format!("the outline is missing '{k}'"),
        Fail::Internal(n) => format!("the outline failed in the kernel ({n})"),
    }
}

fn asked_views(req: &Map<String, Value>) -> Result<Vec<Frame>, String> {
    let views = req.get("views").and_then(Value::as_array).filter(|v| !v.is_empty());
    let views = views.ok_or("give views, each with the directions 'from' and 'up'")?;
    if views.len() > MAX_VIEWS {
        return Err(format!("{} views at once, at most {MAX_VIEWS} go in one request", views.len()));
    }
    views.iter().map(view_frame).collect()
}

pub fn body_outline_result(req: &Map<String, Value>, watch: &dyn Watch) -> JobResult {
    let _beat = crate::heartbeat::install(watch.heartbeat());
    let _cancel = crate::cancel::install(watch.cancel_token());
    let frames = match asked_views(req) {
        Ok(f) => f,
        Err(e) => return error_result(&e),
    };
    let asked: Option<Vec<&str>> =
        req.get("bodies").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect());
    let (_, r) = match rebuild_request(req, watch) {
        Ok(x) => x,
        Err(e) => return e,
    };
    if let Some(gone) = asked.iter().flatten().find(|id| !r.bodies.iter().any(|b| b.id == **id)) {
        return error_result(&format!("the document has no body {gone}"));
    }
    let bodies: Vec<_> =
        r.bodies.iter().filter(|b| asked.as_ref().is_none_or(|a| a.contains(&b.id.as_str()))).collect();
    if bodies.is_empty() {
        return error_result("there is no body to draw");
    }
    let shape = kernel::compound(bodies.iter().map(|b| &b.shape));
    let hidden = req.get("hidden").and_then(Value::as_bool).unwrap_or(true);
    let (tol, mut budget) = (tolerance(req), MAX_POINTS);
    let axes = axes_of(&shape);
    let mut views = Vec::with_capacity(frames.len());
    for frame in &frames {
        if crate::cancel::requested() {
            return error_result("cancelled");
        }
        match crate::heartbeat::while_running(VIEW_BEATS, || draw(&shape, frame, hidden, tol, &mut budget)) {
            Ok(d) => views.push(view_reply(&d, &rounds(&axes, frame))),
            Err(e) => return error_result(&fail_text(e)),
        }
    }
    let mut m = Map::new();
    m.insert("views".into(), Value::Array(views));
    m.insert("bodies".into(), json!(bodies.iter().map(|b| &b.id).collect::<Vec<_>>()));
    m.insert("errors".into(), Value::Array(r.errors.iter().map(FeatureError::wire).collect()));
    JobResult::Json(m)
}

#[cfg(test)]
#[path = "outline_tests.rs"]
mod tests;
