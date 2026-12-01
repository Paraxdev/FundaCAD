//! nodeForm.ts: a node body's values and the edits the tool makes to them. Rows address a node by its id
//! (`nodes.n3.sx`), never its place in the list, so a binding follows the node through a reorder or a delete.

use glam::DVec3;
use serde_json::{json, Map, Value};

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
