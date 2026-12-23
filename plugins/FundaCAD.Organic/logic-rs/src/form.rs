//! nodeForm.ts: a node body's values and the edits the tool makes to them. Rows address a node by its id
//! (`nodes.n3.sx`), never its place in the list, so a binding follows the node through a reorder or a delete.

use std::collections::HashMap;

use glam::DVec3;
use serde_json::{json, Map, Value};

use super::session::Handle;

pub const TYPE: &str = "organic";

/// NODE_FIELDS: the key, the axis it names and whether it is a turn rather than a length.
pub const NODE_FIELDS: [(&str, &str, Group); 9] = [
    ("x", "X", Group::Centre),
    ("y", "Y", Group::Centre),
    ("z", "Z", Group::Centre),
    ("sx", "X", Group::Radius),
    ("sy", "Y", Group::Radius),
    ("sz", "Z", Group::Radius),
    ("rx", "X", Group::Turn),
    ("ry", "Y", Group::Turn),
    ("rz", "Z", Group::Turn),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Group {
    Centre,
    Radius,
    Turn,
}

/// A number, or the value a parameter-bound field last resolved to.
pub fn num_of(v: Option<&Value>, fallback: f64) -> f64 {
    let n = match v {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) if !s.trim().is_empty() => s.trim().parse().ok(),
        _ => None,
    };
    n.filter(|n| n.is_finite()).unwrap_or(fallback)
}

pub fn nodes(f: &Map<String, Value>) -> &[Value] {
    f.get("nodes").and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

pub fn chains(f: &Map<String, Value>) -> Vec<Vec<String>> {
    let Some(list) = f.get("chains").and_then(Value::as_array) else { return Vec::new() };
    list.iter()
        .filter_map(Value::as_array)
        .map(|c| c.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .collect()
}

pub fn id_of(n: &Value) -> Option<&str> {
    n.get("id").and_then(Value::as_str)
}

pub fn node<'a>(f: &'a Map<String, Value>, id: &str) -> Option<&'a Value> {
    nodes(f).iter().find(|n| id_of(n) == Some(id))
}

/// Where the node stands in the list from 1, the number a person knows it by.
pub fn place(f: &Map<String, Value>, id: &str) -> Option<usize> {
    nodes(f).iter().position(|n| id_of(n) == Some(id)).map(|i| i + 1)
}

pub fn centre(n: &Value) -> DVec3 {
    DVec3::new(num_of(n.get("x"), 0.), num_of(n.get("y"), 0.), num_of(n.get("z"), 0.))
}

pub fn radii(n: &Value) -> [f64; 3] {
    let sx = num_of(n.get("sx"), 5.);
    [sx, num_of(n.get("sy"), sx), num_of(n.get("sz"), sx)]
}

/// The first `n<k>` id no node has.
pub fn fresh_node_id(nodes: &[Value]) -> String {
    let taken: Vec<&str> = nodes.iter().filter_map(id_of).collect();
    let mut k = nodes.len() + 1;
    while taken.contains(&format!("n{k}").as_str()) {
        k += 1;
    }
    format!("n{k}")
}

/// A readable size for a first node: a round number near `target` mm.
pub fn round_size(target: f64) -> f64 {
    if !(target > 0.) || !target.is_finite() {
        return 5.;
    }
    let p = 10f64.powf(target.log10().floor());
    [1., 2., 5., 10.].into_iter().map(|m| m * p).find(|s| *s >= target * 0.75).unwrap_or(10. * p)
}

/// `from` joined to `to`: onto the end of a chain `from` closes, else a new chain of the two. Nothing when they are
/// already neighbours.
pub fn link(chains: &[Vec<String>], from: &str, to: &str) -> Vec<Vec<String>> {
    let mut next = chains.to_vec();
    let neighbours =
        |c: &Vec<String>| c.windows(2).any(|w| (w[0] == from && w[1] == to) || (w[0] == to && w[1] == from));
    if next.iter().any(neighbours) {
        return next;
    }
    let has = |c: &Vec<String>| c.iter().any(|n| n == to);
    if let Some(tail) = next.iter_mut().find(|c| c.last().is_some_and(|l| l == from) && !has(c)) {
        tail.push(to.to_owned());
        return next;
    }
    if let Some(head) = next.iter_mut().find(|c| c.first().is_some_and(|l| l == from) && !has(c)) {
        head.insert(0, to.to_owned());
        return next;
    }
    next.push(vec![from.to_owned(), to.to_owned()]);
    next
}

/// Every chain with `id` taken out. A chain it split in two becomes two, and a chain left with one node is dropped.
pub fn unlink_node(chains: &[Vec<String>], id: &str) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    for c in chains {
        for run in c.split(|n| n == id) {
            if run.len() >= 2 {
                out.push(run.to_vec());
            }
        }
    }
    out
}

/// Row major 3x3: Rz * Ry * Rx, degrees, the geometry's own convention.
pub fn rotation_matrix(rx: f64, ry: f64, rz: f64) -> [[f64; 3]; 3] {
    let (sx, cx) = rx.to_radians().sin_cos();
    let (sy, cy) = ry.to_radians().sin_cos();
    let (sz, cz) = rz.to_radians().sin_cos();
    [
        [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
        [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
        [-sy, cy * sx, cy * cx],
    ]
}

/// The node's own axes, columns of its turn.
pub fn axes(n: &Value) -> [DVec3; 3] {
    let m = rotation_matrix(num_of(n.get("rx"), 0.), num_of(n.get("ry"), 0.), num_of(n.get("rz"), 0.));
    [0, 1, 2].map(|j| DVec3::new(m[0][j], m[1][j], m[2][j]))
}

/// The node's ellipsoid's half extent along each world axis.
pub fn half_extent(n: &Value) -> DVec3 {
    let m = rotation_matrix(num_of(n.get("rx"), 0.), num_of(n.get("ry"), 0.), num_of(n.get("rz"), 0.));
    let s = radii(n);
    let h = |i: usize| DVec3::new(m[i][0] * s[0], m[i][1] * s[1], m[i][2] * s[2]).length();
    DVec3::new(h(0), h(1), h(2))
}

/// The world box around every node's ellipsoid.
pub fn nodes_box(nodes: &[Value]) -> Option<(DVec3, DVec3)> {
    nodes.iter().fold(None, |acc, n| {
        let (c, h) = (centre(n), half_extent(n));
        Some(match acc {
            None => (c - h, c + h),
            Some((lo, hi)) => (lo.min(c - h), hi.max(c + h)),
        })
    })
}

/// Whole millimetres, or centimetres from 10 mm up when that is a round number.
pub fn size_label(mm: f64) -> String {
    let r = (mm * 100.).round() / 100.;
    if r >= 10. && (r / 10. - (r / 10.).round()).abs() < 1e-9 {
        return format!("{} cm", (r / 10.).round());
    }
    format!("{r} mm")
}

/// The reference size drawn by the picked node: one diameter when it is round, else all three.
pub fn size_text(n: &Value) -> String {
    let d = radii(n).map(|r| 2. * r);
    if (d[0] - d[1]).abs() < 1e-6 && (d[1] - d[2]).abs() < 1e-6 {
        return format!("\u{2300} {}", size_label(d[0]));
    }
    d.map(size_label).join(" \u{d7} ")
}

fn r6(v: f64) -> f64 {
    (v * 1e6).round() / 1e6
}

fn set_chains(f: &mut Map<String, Value>, chains: Vec<Vec<String>>) {
    f.insert("chains".into(), json!(chains));
}

/// A node at `at`, sized like `like` or else `size` round, linked from `from` when given. Its id.
pub fn add_node(f: &mut Map<String, Value>, at: DVec3, like: Option<&str>, size: f64, from: Option<&str>) -> String {
    let id = fresh_node_id(nodes(f));
    let s = like.and_then(|l| node(f, l)).map(radii).unwrap_or([size; 3]);
    let n = json!({
        "id": id, "x": r6(at.x), "y": r6(at.y), "z": r6(at.z),
        "sx": s[0], "sy": s[1], "sz": s[2], "rx": 0, "ry": 0, "rz": 0,
    });
    match f.get_mut("nodes").and_then(Value::as_array_mut) {
        Some(list) => list.push(n),
        None => {
            f.insert("nodes".into(), json!([n]));
        }
    }
    if let Some(from) = from {
        let next = link(&chains(f), from, &id);
        set_chains(f, next);
    }
    id
}

/// Moves a node, leaving out a coordinate a parameter drives.
pub fn move_node(f: &mut Map<String, Value>, id: &str, at: DVec3, bound: &dyn Fn(&str) -> bool) {
    let Some(n) =
        f.get_mut("nodes").and_then(Value::as_array_mut).and_then(|l| l.iter_mut().find(|n| id_of(n) == Some(id)))
    else {
        return;
    };
    for (k, v) in [("x", at.x), ("y", at.y), ("z", at.z)] {
        if !bound(k) {
            n[k] = json!(r6(v));
        }
    }
}

pub fn remove_node(f: &mut Map<String, Value>, id: &str) {
    if let Some(list) = f.get_mut("nodes").and_then(Value::as_array_mut) {
        list.retain(|n| id_of(n) != Some(id));
    }
    let next = unlink_node(&chains(f), id);
    set_chains(f, next);
}

pub fn link_nodes(f: &mut Map<String, Value>, from: &str, to: &str) {
    let next = link(&chains(f), from, to);
    set_chains(f, next);
}

pub fn remove_chain(f: &mut Map<String, Value>, index: usize) {
    let mut c = chains(f);
    if index < c.len() {
        c.remove(index);
    }
    set_chains(f, c);
}

/// The value rows after the blend: every node's centre, radii and turn, as (path, node id, field).
pub fn node_rows(f: &Map<String, Value>) -> Vec<(String, String, &'static str, Group)> {
    nodes(f)
        .iter()
        .filter_map(id_of)
        .flat_map(|id| NODE_FIELDS.iter().map(move |&(k, axis, g)| (format!("nodes.{id}.{k}"), id.to_owned(), axis, g)))
        .collect()
}

/// rotation_matrix's inverse: the turn about X, then Y, then Z in degrees that gives `m`. With the middle turn at
/// a right angle X and Z turn about the same line, so all of it goes to Z.
pub fn euler_degrees(m: [[f64; 3]; 3]) -> [f64; 3] {
    let ry = (-m[2][0]).clamp(-1., 1.).asin();
    if ry.cos().abs() < 1e-9 {
        return [0., ry.to_degrees(), (-m[0][1]).atan2(m[1][1]).to_degrees()];
    }
    [m[2][1].atan2(m[2][2]).to_degrees(), ry.to_degrees(), m[1][0].atan2(m[0][0]).to_degrees()]
}

pub fn mul(a: [[f64; 3]; 3], b: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let mut out = [[0.; 3]; 3];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    out
}

/// A turn of `rad` about the node's own axis `axis`, 0 to 2.
pub fn own_turn(axis: usize, rad: f64) -> [[f64; 3]; 3] {
    let (s, c) = rad.sin_cos();
    match axis {
        0 => [[1., 0., 0.], [0., c, -s], [0., s, c]],
        1 => [[c, 0., s], [0., 1., 0.], [-s, 0., c]],
        _ => [[c, -s, 0.], [s, c, 0.], [0., 0., 1.]],
    }
}

fn node_mut<'a>(f: &'a mut Map<String, Value>, id: &str) -> Option<&'a mut Value> {
    f.get_mut("nodes").and_then(Value::as_array_mut).and_then(|l| l.iter_mut().find(|n| id_of(n) == Some(id)))
}

/// A parameter drives a field written as its expression, which a handle leaves alone.
fn bound(n: &Value, k: &str) -> bool {
    n.get(k).is_some_and(Value::is_string)
}

/// A field's number with a parameter expression evaluated against the document's `params`, None when it will not.
pub fn resolved(v: Option<&Value>, fallback: f64, params: &HashMap<String, f64>) -> Option<f64> {
    match v {
        Some(Value::String(s)) if !s.trim().is_empty() && s.trim().parse::<f64>().is_err() => {
            fundacad_core::params::eval_expr(s, params).ok().filter(|n| n.is_finite())
        }
        _ => Some(num_of(v, fallback)),
    }
}

/// The node with every driven field it can evaluate written as its value, for where the handles stand.
pub fn resolve_node(n: &Value, params: &HashMap<String, f64>) -> Value {
    let mut out = n.clone();
    for (k, ..) in NODE_FIELDS {
        if let Some(v) = bound(n, k).then(|| resolved(n.get(k), 0., params)).flatten() {
            out[k] = json!(v);
        }
    }
    out
}

/// The node as `start` had it, turned `rad` about its own axis `axis`, the ring's drag. False, and nothing written,
/// when a driven angle of `start` will not evaluate, so the angles left to write cannot be known.
pub fn turn_node(
    f: &mut Map<String, Value>,
    id: &str,
    start: &Value,
    axis: usize,
    rad: f64,
    params: &HashMap<String, f64>,
) -> bool {
    let angle = |k: &str| resolved(start.get(k), 0., params);
    let (Some(rx), Some(ry), Some(rz)) = (angle("rx"), angle("ry"), angle("rz")) else { return false };
    let e = euler_degrees(mul(rotation_matrix(rx, ry, rz), own_turn(axis, rad)));
    let Some(n) = node_mut(f, id) else { return false };
    for (k, v) in [("rx", e[0]), ("ry", e[1]), ("rz", e[2])] {
        if !bound(start, k) {
            n[k] = json!(r6(v));
        }
    }
    true
}

/// The smallest radius a cube drag leaves, so a drag through the centre never writes a radius the geometry refuses.
pub const MIN_RADIUS: f64 = 0.01;

/// The node as `start` had it with its radius along its own axis `axis` times `factor`, the cube's drag. `start` has
/// its driven fields resolved, see `resolve_node`.
pub fn scale_node(f: &mut Map<String, Value>, id: &str, start: &Value, axis: usize, factor: f64) {
    let mut r = radii(start);
    r[axis] = r6((r[axis] * factor).max(MIN_RADIUS));
    let Some(n) = node_mut(f, id) else { return };
    for (j, k) in ["sx", "sy", "sz"].into_iter().enumerate() {
        if !bound(start, k) {
            n[k] = json!(r[j]);
        }
    }
}

/// Where the ray meets the plane of the ring about `axis` of the node's own `axes`, as an angle from the next axis
/// round. None when the ring is seen nearly edge on, where a pixel is any angle.
pub fn ring_angle(origin: DVec3, dir: DVec3, centre: DVec3, axes: [DVec3; 3], axis: usize) -> Option<f64> {
    let n = axes[axis];
    if dir.normalize_or_zero().dot(n).abs() < 0.05 {
        return None;
    }
    let d = dir.dot(n);
    let t = (centre - origin).dot(n) / d;
    let p = origin + dir * t - centre;
    let (u, v) = (axes[(axis + 1) % 3], axes[(axis + 2) % 3]);
    Some(p.dot(v).atan2(p.dot(u)))
}

/// The step from angle `a` to `b`, the short way round, so a drag past the half turn keeps counting.
pub fn angle_step(a: f64, b: f64) -> f64 {
    let tau = std::f64::consts::TAU;
    let d = (b - a).rem_euclid(tau);
    if d > std::f64::consts::PI {
        d - tau
    } else {
        d
    }
}

/// A cube's drag as a factor: how far along its axis the cursor is now over how far it was at the grab.
pub fn scale_factor(grab: f64, now: f64) -> Option<f64> {
    (grab.abs() > 1e-9).then(|| (now / grab).max(0.))
}

/// What keeps the body from being built, the locale key to show: no node, or a radius of zero or less.
pub fn problem(f: &Map<String, Value>) -> Option<&'static str> {
    let list = nodes(f);
    if list.is_empty() {
        return Some("organic.error.noNodes");
    }
    let flat =
        |n: &Value| ["sx", "sy", "sz"].into_iter().any(|k| n.get(k).and_then(Value::as_f64).is_some_and(|r| r <= 0.));
    list.iter().any(flat).then_some("organic.error.radius")
}

/// The key of the geometry's own words for a failed node body, when it is one this plugin knows.
pub fn issue_key(message: &str) -> Option<&'static str> {
    let m = message.to_ascii_lowercase();
    if m.contains("add at least one node") {
        Some("organic.error.noNodes")
    } else if m.contains("must be greater than 0") {
        Some("organic.error.radius")
    } else {
        None
    }
}

/// gizmoStep.ts ROTATE_STEP_DEG and ROTATE_FINE_DEG: a ring turns in 15 degree steps, 1 with Shift.
pub fn turn_step(fine: bool) -> f64 {
    if fine {
        1.
    } else {
        15.
    }
}

/// `v` on the nearest whole `step`.
pub fn snap(v: f64, step: f64) -> f64 {
    if !(step > 0.) || !v.is_finite() {
        return v;
    }
    r6((v / step).round() * step)
}

/// A popup field of the node's handles, as moveTool.ts's MOVE, ANGLE and SCALE.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Typed {
    Move,
    Turn,
    Size,
}

/// MOVE, ANGLE and SCALE since `start`: the slide along the arrow `last` grabbed in mm, `turned` degrees about its
/// ring, the factor along its cube; 0, 0 and 1 for the kinds not grabbed. `start` and `now` have their driven fields
/// resolved.
pub fn shown(now: &Value, start: &Value, last: Handle, turned: f64) -> [f64; 3] {
    let frame = axes(start);
    let slide = match last {
        Handle::Arrow(k) => (centre(now) - centre(start)).dot(frame[k]),
        _ => 0.,
    };
    let size = match last {
        Handle::Cube(k) => radii(now)[k] / radii(start)[k].max(MIN_RADIUS),
        _ => 1.,
    };
    let turn = if matches!(last, Handle::Ring(_)) { turned } else { 0. };
    [r6(slide), r6(turn), r6(size)]
}

/// The node `start` with `v` typed into `which` along the handle `last` grabbed, or the locale key of why a value
/// means nothing there. `start` is the node as written, driven fields and all.
pub fn apply_typed(
    f: &mut Map<String, Value>,
    id: &str,
    start: &Value,
    last: Handle,
    which: Typed,
    v: f64,
    params: &HashMap<String, f64>,
) -> Result<(), &'static str> {
    let at = resolve_node(start, params);
    match (which, last) {
        (Typed::Move, Handle::Arrow(k)) => {
            move_node(f, id, centre(&at) + axes(&at)[k] * v, &|key| bound(start, key));
            Ok(())
        }
        (Typed::Move, Handle::Cube(_)) => Err("tool.move.needScale"),
        (Typed::Move, _) => Err("tool.move.needArrow"),
        (Typed::Turn, Handle::Ring(k)) => match turn_node(f, id, start, k, v.to_radians(), params) {
            true => Ok(()),
            false => Err("organic.error.drivenTurn"),
        },
        (Typed::Turn, _) => Err("tool.move.needRing"),
        (Typed::Size, Handle::Cube(k)) => {
            scale_node(f, id, &at, k, v.max(0.));
            restore_bound(f, id, start);
            Ok(())
        }
        (Typed::Size, _) => Err("tool.move.needCube"),
    }
}

/// Puts back every field `start` has driven, which a write from its resolved twin overwrote.
pub fn restore_bound(f: &mut Map<String, Value>, id: &str, start: &Value) {
    let Some(n) = node_mut(f, id) else { return };
    for (k, ..) in NODE_FIELDS {
        if bound(start, k) {
            n[k] = start[k].clone();
        }
    }
}

/// A value as a popup field shows it, at most three decimals and no trailing zeros.
pub fn field_text(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0" } else { s }.to_owned()
}
