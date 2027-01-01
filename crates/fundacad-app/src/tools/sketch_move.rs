//! FundaCAD 1's sketchFeatureTarget: a Move that carries whole sketches writes their planes, and what was picked in the
//! world on them and on the bodies built from them goes along, so each step still finds its profile, face or edge.

use std::collections::HashMap;

use glam::{DMat4, DVec3, Vec3};
use serde_json::{json, Value};

use super::sketch_walls::{Step, Trace, Walls};
use super::{feature, Doc};
use crate::sketch::{links, solve, Editor, Plane};
use crate::viewport::{move_bodies, placement};

#[cfg(test)]
#[path = "sketch_move_tests.rs"]
mod tests;

/// The running move's list of sketches. The document never keeps it.
pub const SKETCHES: &str = "sketches";
const TURN: [&str; 6] = ["dx", "dy", "dz", "rx", "ry", "rz"];

pub fn ids(f: &Value) -> Vec<&str> {
    let list = f.get(SKETCHES).and_then(Value::as_array);
    list.map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default()
}

pub fn carries(f: &Value) -> bool {
    !ids(f).is_empty()
}

/// Whether the move carries sketches alone, so no step of it stays behind.
pub fn alone(f: &Value) -> bool {
    carries(f) && f.get("bodies").and_then(Value::as_array).is_none_or(Vec::is_empty)
}

/// The bodies of `named` that no moved sketch builds, one that does moves with its sketch already.
pub fn not_built_on(doc: &Doc, sketches: &[String], named: Vec<String>) -> Vec<String> {
    let moving: Vec<&str> = sketches.iter().map(String::as_str).collect();
    let on = built_on(doc, &moving);
    let makers = crate::timeline::deps::body_makers(doc);
    named.into_iter().filter(|b| makers.get(b.as_str()).is_none_or(|m| !on.iter().any(|o| o == m))).collect()
}

/// `sketches` and every step that uses them, at whatever remove.
fn built_on(doc: &Doc, sketches: &[&str]) -> Vec<String> {
    let mut on: Vec<String> = sketches.iter().map(|s| s.to_string()).collect();
    for (id, uses) in crate::timeline::ids(doc).into_iter().zip(crate::timeline::deps::uses(doc)) {
        if uses.iter().any(|u| on.contains(u)) {
            on.push(id);
        }
    }
    on
}

#[derive(Clone)]
pub struct Moved {
    feature: String,
    before: Doc,
    /// The moved sketches with the plane each was drawn on.
    planes: Vec<(String, Plane)>,
    /// The middle of what moves, where the handles start.
    pub centre: Vec3,
    /// The sketches that followed a face or a plane.
    pub detached: Vec<String>,
    /// Whether a projected curve of theirs stops following its source, which stays behind.
    pub unlinked: bool,
    /// The steps that shape another body from a sketch, so what was picked there goes with that sketch.
    walls: HashMap<String, Walls>,
    /// Every step a move of them can change, with the fields it writes. The rest stays free to be edited meanwhile.
    touched: Vec<(String, Vec<String>)>,
}

impl Moved {
    /// What the move `f` carries, `bodies` the extent of the bodies it moves too.
    pub fn of(before: &Doc, f: &Value, bodies: Option<([f32; 3], [f32; 3])>) -> Option<Self> {
        let mut planes = Vec::new();
        let mut points: Vec<Vec3> = bodies.into_iter().flat_map(|(lo, hi)| [lo.into(), hi.into()]).collect();
        let mut detached = Vec::new();
        for id in ids(f) {
            let Some(e) = Editor::open(before, id) else { continue };
            let drawn = e.outlines().into_iter().flat_map(|(_, line)| line);
            points.extend(drawn.map(|q| e.plane.to_3d(q).as_vec3()));
            let own = feature(before, id)?;
            if ["planeId", "face"].iter().any(|k| own.get(*k).is_some_and(|v| !v.is_null())) {
                detached.push(id.to_string());
            }
            planes.push((id.to_string(), e.plane));
        }
        let lo = points.iter().copied().reduce(Vec3::min).unwrap_or_default();
        let hi = points.iter().copied().reduce(Vec3::max).unwrap_or_default();
        let step = f.get("id")?.as_str()?.to_string();
        if planes.is_empty() {
            return None;
        }
        let centre = (lo + hi) * 0.5;
        let mut moved = Self {
            feature: step,
            before: before.clone(),
            planes,
            centre,
            detached,
            unlinked: false,
            walls: HashMap::new(),
            touched: Vec::new(),
        };
        moved.walls = moved.shaped();
        let any = DMat4::from_rotation_translation(glam::DQuat::from_rotation_y(1.0), DVec3::new(3.0, 5.0, 7.0));
        let there = moved.carried(any);
        moved.touched = there.iter().filter_map(|now| moved.written(now)).collect();
        moved.unlinked = there.iter().any(|now| {
            let was = now["id"].as_str().and_then(|id| feature(before, id));
            was.is_some_and(|was| linked(was) > linked(now))
        });
        Some(moved)
    }

    /// The text key for what the sketches no longer follow.
    pub fn left_behind(&self) -> Option<&'static str> {
        match (self.detached.is_empty(), self.unlinked) {
            (false, _) => Some("tool.sketchMove.detached"),
            (true, true) => Some("tool.sketchMove.unlinked"),
            (true, false) => None,
        }
    }

    fn written(&self, now: &Value) -> Option<(String, Vec<String>)> {
        let id = now["id"].as_str()?;
        let was = feature(&self.before, id)?.as_object()?;
        let fields = was.keys().filter(|k| was.get(*k) != now.get(k.as_str())).cloned().collect();
        Some((id.to_string(), fields))
    }

    /// Writes the planes and picks where the move as `doc` holds it puts them, counted from the document before it.
    pub fn apply(&self, doc: &mut Doc) {
        let Some(f) = feature(doc, &self.feature).filter(|f| carries(f)) else { return };
        let f = numbers(doc, f);
        let still = TURN.iter().all(|k| f[*k].as_f64().unwrap_or(0.0).abs() <= 1e-9);
        let steps = if still { Vec::new() } else { self.carried(placement(&f)) };
        let mut at: HashMap<String, Value> =
            steps.into_iter().filter_map(|v| Some((v["id"].as_str()?.to_string(), v))).collect();
        let Some(list) = doc.get_mut("features").and_then(Value::as_array_mut) else { return };
        for v in list {
            let Some((id, fields)) = self.touched.iter().find(|(id, _)| v["id"] == **id) else { continue };
            let now = at.remove(id).or_else(|| feature(&self.before, id).cloned());
            let (Some(now), Some(o)) = (now, v.as_object_mut()) else { continue };
            for k in fields {
                match now.get(k) {
                    Some(x) => o.insert(k.clone(), x.clone()),
                    None => o.remove(k),
                };
            }
        }
    }

    /// The walls of every step the move can part from the body they stand in.
    fn shaped(&self) -> HashMap<String, Walls> {
        let moving: Vec<&str> = self.planes.iter().map(|(id, _)| id.as_str()).collect();
        let on = built_on(&self.before, &moving);
        let makers = crate::timeline::deps::body_makers(&self.before);
        let steps = self.before.get("features").and_then(Value::as_array).into_iter().flatten();
        steps
            .filter_map(|f| {
                let targets = f.get("targets").and_then(Value::as_array);
                let on_body =
                    |b: &Value| b.as_str().and_then(|b| makers.get(b)).is_some_and(|m| on.iter().any(|o| o == m));
                let parts = on.iter().any(|o| f["sketch"] == **o) || targets.is_none_or(|t| t.iter().any(on_body));
                Some((f["id"].as_str()?.to_string(), Walls::of(&self.before, f).filter(|_| parts)?))
            })
            .collect()
    }

    /// Every step the move changes, in its new place.
    fn carried(&self, m: DMat4) -> Vec<Value> {
        let makers = crate::timeline::deps::body_makers(&self.before);
        // How far each step's own geometry travels: all of `m`, except a sketch that follows a face, which the engine
        // keeps over the world origin.
        let mut by: HashMap<&str, DMat4> = HashMap::new();
        let mut trace = Trace::default();
        let mut last: Option<&str> = None;
        let off: Vec<&str> = match self.before.get("suppressed").and_then(Value::as_array) {
            Some(list) => list.iter().filter_map(Value::as_str).collect(),
            None => Vec::new(),
        };
        let mut out = Vec::new();
        for was in self.before.get("features").and_then(Value::as_array).into_iter().flatten() {
            let Some(id) = was["id"].as_str() else { continue };
            let mut f = was.clone();
            let body =
                |b: &str, spot: Option<DVec3>| trace.carry(b, spot, makers.get(b).and_then(|m| by.get(m)).copied());
            if let Some((_, p)) = self.planes.iter().find(|(s, _)| s == id) {
                f["plane"] = spec(&frame(p, m));
                let o = f.as_object_mut().expect("a feature is an object");
                for k in ["planeId", "face", "at", "tangent"] {
                    o.remove(k);
                }
                for e in f.get_mut("entities").and_then(Value::as_array_mut).into_iter().flatten() {
                    let source = &e["source"];
                    let goes = match (source["sketch"].as_str(), source["body"].as_str()) {
                        (Some(s), _) => by.get(s).copied(),
                        (_, Some(b)) => body(b, spot(source)),
                        _ => continue,
                    };
                    if goes.is_some_and(|t| t.abs_diff_eq(m, 1e-9)) {
                        selectors(&mut e["source"], &body);
                    } else if let Some(own) = links::native(e) {
                        *e = own;
                    }
                }
                by.insert(id, m);
            } else if matches!(was["type"].as_str(), Some("sketch" | "datumPlane")) {
                if let Some(entities) = f.get_mut("entities") {
                    selectors(entities, &body);
                }
                let on = was["face"]["body"].as_str().and_then(|b| body(b, spot(&was["face"])));
                let datum = was["planeId"].as_str().and_then(|d| by.get(d)).copied();
                let t = on.or(datum);
                if let (Some(face), Some(t)) = (f.get_mut("face"), t) {
                    carry(face, t);
                }
                if let (Some(at), Some(t)) = (f.get_mut("at"), t) {
                    point(at, t);
                }
                if let (Some(p), Some(t)) = (Plane::from_spec(&was["plane"]), t) {
                    let (from, to) = match on {
                        Some(_) if was["tangent"] != true => (p.following_face(), frame(&p, t).following_face()),
                        _ => (p, frame(&p, t)),
                    };
                    f["plane"] = spec(&to);
                    by.insert(id, matrix(&to) * matrix(&from).inverse());
                }
            } else {
                let sketch = |k: &str| was[k].as_str().and_then(|s| by.get(s)).copied();
                let pipe = || sketch("path").filter(|_| was["type"] == "pipe");
                let profile = sketch("sketch").or_else(|| sketch("profile")).or_else(pipe);
                let own = profile.or_else(|| first_body(was).and_then(|b| body(b, None)));
                if let Some(t) = own {
                    for (k, v) in f.as_object_mut().expect("a feature is an object") {
                        match k.as_str() {
                            "region" | "regions" | "points" | "origin" | "about" => point(v, t),
                            "axis" if v.is_object() => carry(v, t),
                            "plane" if v.is_object() && profile.is_none() => carry(v, t),
                            _ => {}
                        }
                    }
                }
                for p in f.get_mut("profiles").and_then(Value::as_array_mut).into_iter().flatten() {
                    if let Some(t) = p["sketch"].as_str().and_then(|s| by.get(s)).copied() {
                        point(&mut p["region"], t);
                    }
                }
                f.as_object_mut().expect("a feature is an object").values_mut().for_each(|v| selectors(v, &body));
                let running = !off.contains(&id);
                if let Some(b) = makers.iter().filter(|(_, m)| **m == id).map(|(b, _)| *b).max().filter(|_| running) {
                    last = Some(b);
                }
                let placed = match was["type"].as_str() {
                    Some("move" | "duplicate") => placement(&numbers(&self.before, was)),
                    _ => DMat4::IDENTITY,
                };
                if let Some(t) = own {
                    by.insert(id, placed * t * placed.inverse());
                }
                if was["type"] == "move" && running {
                    // A move that lists no body takes the one made last.
                    let named = move_bodies(was);
                    let taken = if named.is_empty() { last.iter().map(|b| b.to_string()).collect() } else { named };
                    trace.push(Step::Placed(taken, placed));
                } else if let Some(walls) = self.walls.get(id).filter(|_| running) {
                    trace.push(Step::Shaped(walls, profile.unwrap_or(DMat4::IDENTITY)));
                }
            }
            if f != *was {
                out.push(f);
            }
        }
        out
    }
}

/// The step with its parameters as their values.
fn numbers(doc: &Doc, f: &Value) -> Value {
    let mut f = f.clone();
    if TURN.iter().any(|k| f[*k].is_string()) {
        let params = solve::params(doc);
        for k in TURN {
            if let Some(v) = f[k].as_str().and_then(|name| params.get(name)) {
                f[k] = json!(v);
            }
        }
    }
    f
}

fn linked(sketch: &Value) -> usize {
    let list = sketch["entities"].as_array().into_iter().flatten();
    list.filter(|e| e["type"] == "projected").count()
}

/// Takes the running move out of a document that is written or finished: a move of sketches alone leaves no step.
pub fn strip(doc: &mut Doc, before: &Doc, id: &str) {
    let Some(f) = feature(doc, id).filter(|f| carries(f)) else { return };
    let alone = alone(f);
    let Some(list) = doc.get_mut("features").and_then(Value::as_array_mut) else { return };
    if !alone {
        for f in list.iter_mut().filter(|f| f["id"] == id) {
            f.as_object_mut().expect("a feature is an object").remove(SKETCHES);
        }
        return;
    }
    list.retain(|f| f["id"] != id);
    for k in ["suppressed", "rollback"] {
        match before.get(k) {
            Some(v) => doc.insert(k.into(), v.clone()),
            None => doc.remove(k),
        };
    }
}

fn first_body(f: &Value) -> Option<&str> {
    match f {
        Value::Object(o) => o.get("body").and_then(Value::as_str).or_else(|| {
            let named = |k: &str| o.get(k).and_then(|v| v.as_str().or_else(|| v.get(0)?.as_str()));
            named("bodies").or_else(|| named("target")).or_else(|| o.values().find_map(first_body))
        }),
        Value::Array(a) => a.iter().find_map(first_body),
        _ => None,
    }
}

/// The world point a selector was picked at.
fn spot(v: &Value) -> Option<DVec3> {
    let own = ["point", "mid", "center", "centroid"].iter().find_map(|k| vec3(v.get(*k)?));
    own.or_else(|| spot(v.get("sel")?))
}

fn selectors(v: &mut Value, by: &impl Fn(&str, Option<DVec3>) -> Option<DMat4>) {
    let at = spot(v);
    match v {
        Value::Object(o) => match o.get("body").and_then(Value::as_str).map(|b| by(b, at)) {
            Some(Some(t)) => carry(v, t),
            Some(None) => {}
            None => o.values_mut().for_each(|v| selectors(v, by)),
        },
        Value::Array(a) => a.iter_mut().for_each(|v| selectors(v, by)),
        _ => {}
    }
}

/// Moves the world points and directions of a selector, a plane or an axis.
fn carry(v: &mut Value, m: DMat4) {
    let Some(o) = v.as_object_mut() else { return };
    // Its outline is measured in the face's own axes, which a turn gives new ones.
    let turned = !m.x_axis.abs_diff_eq(glam::DVec4::X, 1e-9) || !m.y_axis.abs_diff_eq(glam::DVec4::Y, 1e-9);
    if turned || m.w_axis.truncate().length() > 1e-9 {
        o.remove("extent");
    }
    for (k, v) in o {
        match k.as_str() {
            "point" | "mid" | "center" | "centroid" | "origin" => point(v, m),
            "dir" | "normal" | "xdir" | "zdir" => {
                if let Some(d) = vec3(v) {
                    *v = r6(m.transform_vector3(d));
                }
            }
            _ if v.is_object() => carry(v, m),
            _ => {}
        }
    }
}

fn point(v: &mut Value, m: DMat4) {
    match vec3(v) {
        Some(p) => *v = r6(m.transform_point3(p)),
        None => v.as_array_mut().into_iter().flatten().for_each(|v| point(v, m)),
    }
}

fn vec3(v: &Value) -> Option<DVec3> {
    let a = v.as_array().filter(|a| a.len() == 3)?;
    Some(DVec3::new(a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?))
}

fn r6(v: DVec3) -> Value {
    json!(v.to_array().map(|c| (c * 1e6).round() / 1e6 + 0.0))
}

fn spec(p: &Plane) -> Value {
    json!({"origin": r6(p.origin), "normal": r6(p.n), "xdir": r6(p.u)})
}

fn matrix(p: &Plane) -> DMat4 {
    DMat4::from_cols(p.u.extend(0.0), p.v.extend(0.0), p.n.extend(0.0), p.origin.extend(1.0))
}

fn frame(p: &Plane, m: DMat4) -> Plane {
    let turn = |v: DVec3| m.transform_vector3(v);
    Plane { origin: m.transform_point3(p.origin), u: turn(p.u), v: turn(p.v), n: turn(p.n) }
}
