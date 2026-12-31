//! What a typed edge length writes: the sketch dimension that holds it, the size of the feature behind the wall at the
//! moving end, or a press-pull of that wall.

use std::collections::HashMap;

use fundacad_client::Doc;
use glam::{DMat4, DVec2, Vec3};
use serde_json::{json, Value};

use super::drag;
use super::edge_ends::{Circle, End, Found};
use super::move_preview;
use super::scene::SceneBody;
use crate::i18n::{self, tr};
use crate::plastic::{self, Driver, Grip, Motion, Shape};
use crate::sketch::dims::{self, Look};
use crate::sketch::{solve, Editor};

/// How far a point read off the mesh may sit from the sketch's own number.
const NEAR: f64 = 2e-3;

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub doc: Doc,
    /// Which of a straight edge's two ends move.
    pub moves: [bool; 2],
    /// The feature that is written.
    pub feature: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Stop {
    Why(String),
    /// An expression holds the size, and nobody has said which of its parameters gives way.
    Ask {
        target: String,
        names: Vec<String>,
    },
}

impl From<String> for Stop {
    fn from(why: String) -> Self {
        Stop::Why(why)
    }
}

/// `v` without the noise of a size read off the mesh, whose numbers are as large as `scale`.
fn tidy(v: f64, scale: f64) -> f64 {
    let round = (v * 1e4).round() / 1e4;
    let noise = (v.abs() + scale.abs()) * 3e-7;
    if (v - round).abs() <= noise {
        round + 0.0
    } else {
        v
    }
}

/// `doc` with every sketch as its parameters say, since writing a parameter only reaches the features it drives.
fn carried_out(doc: &mut Doc) {
    // `recompute` writes the table anew and leaves out a parameter that has no definition.
    let defined = |name: &String| doc.get("paramDefs").is_some_and(|d| d.get(name).is_some());
    let mut loose = doc.get("parameters").and_then(Value::as_object).cloned().unwrap_or_default();
    loose.retain(|name, _| !defined(name));
    fundacad_core::params::edit::recompute(doc);
    if let Some(now) = doc.get_mut("parameters").and_then(Value::as_object_mut) {
        now.extend(loose);
    }
    solve::resolve_sketches(doc);
}

struct Made {
    sketch: String,
    /// Takes the body from where it shows back to where the sketch's extrude made it.
    back: DMat4,
}

struct Ask<'a> {
    doc: &'a Doc,
    /// The parameter chosen for each expression, by target.
    picks: &'a HashMap<String, String>,
    body: &'a SceneBody,
}

/// The document with the edge at `wanted` mm, `end` of a straight one moving. Nothing is built yet.
pub fn plan(
    doc: &Doc,
    picks: &HashMap<String, String>,
    body: &SceneBody,
    found: &Found,
    end: usize,
    wanted: f64,
) -> Result<Plan, Stop> {
    let ask = Ask { doc, picks, body };
    match found {
        Found::Line { ends, length } => ask.line(ends, end, *length as f64, wanted),
        Found::Round(c) => ask.round(c, wanted),
    }
}

impl Ask<'_> {
    fn line(&self, ends: &[End; 2], end: usize, length: f64, wanted: f64) -> Result<Plan, Stop> {
        let delta = wanted - length;
        let wall = ends[end].wall.ok_or_else(|| i18n::t("viewport.edgeLen.end"))?;
        for made in self.sketches(wall.face) {
            if let Some(done) = self.line_dim(&made, ends, end, delta) {
                return done;
            }
        }
        let faces = plastic::Faces { id: &self.body.source.id, owners: &self.body.source.face_owners };
        let owner = self.body.owner(wall.face);
        let offset = delta * wall.cos as f64;
        let press = || plastic::press_pull(self.doc, faces.id, wall.normal, wall.at);
        let mut grip = plastic::pick(self.doc, owner, faces, wall.normal, wall.at, Shape::Flat)?;
        if grip.motion != Motion::Slide {
            grip = press()?;
        }
        let mut grip = grip.from_middle(wall.normal, wall.at);
        let other = ends[1 - end].wall;
        let both = grip.mirror.zip(other).is_some_and(|(m, o)| {
            let far = |at: Vec3| (at - m).dot(wall.normal) as f64;
            o.normal.dot(wall.normal) < -0.999 && (far(wall.at) + far(o.at)).abs() < NEAR
        });
        let share = if both { 0.5 } else { 1.0 };
        let value = |g: &Grip, share: f64| tidy(g.start + g.rate * offset * share, length + g.start);
        let mut v = value(&grip, share);
        let mut moves = [true; 2];
        moves[1 - end] = both;
        let fits = match &grip.press_pull {
            Some(_) => grip.adds() || grip.clamp(v, v) == v,
            None => v * grip.start.signum() > 1e-4,
        };
        if !fits {
            grip = press()?;
            v = value(&grip, 1.0);
            moves[1 - end] = false;
        }
        self.write(grip, v, moves)
    }

    fn round(&self, c: &Circle, wanted: f64) -> Result<Plan, Stop> {
        let radius = if c.closed { wanted / 2.0 } else { wanted };
        let grown = radius - c.radius as f64;
        for made in self.sketches(c.face) {
            if let Some(done) = self.circle_dim(&made, c, grown) {
                return done;
            }
        }
        let faces = plastic::Faces { id: &self.body.source.id, owners: &self.body.source.face_owners };
        let shape = drag::shape(self.body, c.face, c.normal, c.at);
        let mut grip = plastic::pick(self.doc, self.body.owner(c.face), faces, c.normal, c.at, shape)?;
        let kind = crate::tools::feature(self.doc, &grip.feature).and_then(|f| f.get("type")?.as_str());
        let v = if kind == Some("fillet") && grip.press_pull.is_none() {
            grip.start + grown
        } else {
            let hub = c.center + c.axis * (c.at - c.center).dot(c.axis);
            let out = (c.at - hub).normalize_or_zero();
            grip.start + grip.rate * grown * c.normal.dot(out) as f64
        };
        let v = tidy(v, c.radius as f64 * 4.0 + grip.start);
        if let Some(pp) = grip.press_pull.as_mut().filter(|pp| pp.new) {
            if drag::runs_smooth(self.body, c.face, c.normal, c.at) {
                pp.feature["followTangent"] = json!(true);
            }
        }
        let fits = match &grip.press_pull {
            Some(_) => v == 0.0 || grip.clamp(v, v) == v,
            None => v * grip.start.signum() > 1e-4 || grip.start == 0.0 && v > 0.0,
        };
        if !fits {
            return Err(i18n::t("viewport.edgeLen.tooFar").into());
        }
        self.write(grip, v, [true; 2])
    }

    fn write(&self, mut grip: Grip, value: f64, moves: [bool; 2]) -> Result<Plan, Stop> {
        self.settle(&mut grip)?;
        let mut doc = self.doc.clone();
        grip.apply(&mut doc, value)?;
        if grip.driver.param().is_some() {
            carried_out(&mut doc);
        }
        Ok(Plan { doc, moves, feature: grip.feature })
    }

    /// Gives an expression the parameter chosen for it, or asks.
    fn settle(&self, grip: &mut Grip) -> Result<(), Stop> {
        let Some((target, names)) = grip.ask().map(|(t, n)| (t.to_string(), n.to_vec())) else { return Ok(()) };
        match self.picks.get(&target) {
            Some(name) if grip.choose(name) => Ok(()),
            _ => Err(Stop::Ask { target, names }),
        }
    }

    /// The sketches whose extrude may have made `face`, also one a later fillet, chamfer or hole only trimmed.
    fn sketches(&self, face: u32) -> Vec<Made> {
        let Some(owner) = self.body.owner(face) else { return Vec::new() };
        let features = crate::tools::features(self.doc);
        let of = |f: &Value, k: &str| f.get(k).and_then(Value::as_str).map(str::to_string);
        let made = |i: usize| {
            let f = &features[i];
            let sketch = (of(f, "type").as_deref() == Some("extrude")).then(|| of(f, "sketch")).flatten()?;
            Some(Made { sketch, back: self.placed_after(i)?.inverse() })
        };
        let Some(at) = features.iter().position(|f| of(f, "id").as_deref() == Some(owner)) else { return Vec::new() };
        match of(&features[at], "type").as_deref() {
            Some("extrude") => made(at).into_iter().collect(),
            Some("fillet" | "chamfer" | "hole") => (0..at).rev().filter_map(made).collect(),
            _ => Vec::new(),
        }
    }

    /// What the Move steps after feature `at` did to the body, None when one of their numbers does not read.
    fn placed_after(&self, at: usize) -> Option<DMat4> {
        let features = crate::tools::features(self.doc);
        let of = |f: &Value, k: &str| f.get(k).and_then(Value::as_str).map(str::to_string);
        let off = self.doc.get("suppressed").and_then(Value::as_array);
        let live = |f: &Value| off.is_none_or(|l| !l.iter().any(|id| Some(id) == f.get("id")));
        let marker = self.doc.get("rollback").and_then(Value::as_f64).map_or(features.len(), |r| r.max(0.0) as usize);
        let mut placed = DMat4::IDENTITY;
        // A move that lists no body takes the one made last.
        let mut last = true;
        for f in features.iter().take(marker).skip(at + 1).filter(|f| live(f)) {
            let kind = of(f, "type").unwrap_or_default();
            if kind != "move" {
                last &= !makes_a_body(&kind, of(f, "operation").as_deref());
                continue;
            }
            let bodies = move_preview::bodies(f);
            if if bodies.is_empty() { last } else { bodies.contains(&self.body.source.id) } {
                placed = move_preview::placement(&self.numbers(f)?) * placed;
            }
        }
        Some(placed)
    }

    /// Move `f` with its parameters read.
    fn numbers(&self, f: &Value) -> Option<Value> {
        let mut out = f.clone();
        for k in ["dx", "dy", "dz", "rx", "ry", "rz"] {
            if let Some(name) = f.get(k).and_then(Value::as_str) {
                out[k] = self.doc.get("parameters")?.get(name).filter(|v| v.is_number())?.clone();
            }
        }
        Some(out)
    }

    /// Writes the dimension of `sketch` that spans the edge between its walls, None when none does.
    fn line_dim(&self, made: &Made, ends: &[End; 2], end: usize, delta: f64) -> Option<Result<Plan, Stop>> {
        let sketch = made.sketch.as_str();
        let ed = Editor::open(self.doc, sketch)?;
        let p = &ed.plane;
        let flat = |v: glam::DVec3| DVec2::new(v.dot(p.u), v.dot(p.v));
        let out = made.back.transform_vector3(ends[end].out.as_dvec3());
        if out.dot(p.n).abs() > 1e-4 {
            return None;
        }
        // A turned mesh gives an edge along an axis a trace of the other one.
        let along = flat(out).try_normalize()?;
        let out = DVec2::from_array(along.to_array().map(|c| if c.abs() < 1e-6 { 0.0 } else { c }));
        let corner =
            |e: &End| flat(made.back.transform_point3(e.wall.map_or(e.at, |w| w.corner).as_dvec3()) - p.origin);
        let (here, there) = (corner(&ends[end]), corner(&ends[1 - end]));
        let span = |d: &dims::Dim| {
            let (a, b) = (d.from.dot(out), d.to.dot(out));
            (a.min(b), a.max(b))
        };
        let fits = |d: &dims::Dim| {
            let (lo, hi) = span(d);
            matches!(d.look, Look::Linear { .. })
                && !d.driven
                && !d.angle
                && !dims::is_line_length(&d.key)
                && (d.to - d.from).perp_dot(out).abs() < NEAR
                && (d.value - (hi - lo)).abs() < NEAR
                && (lo - there.dot(out)).abs() < NEAR
                && (hi - here.dot(out)).abs() < NEAR
        };
        let off = |d: &dims::Dim| (d.from - here).perp_dot(out).abs();
        let dim = ed.dims(0.0).into_iter().filter(fits).min_by(|a, b| off(a).total_cmp(&off(b)))?;
        let (lo, hi) = span(&dim);
        let value = tidy(dim.value + delta, dim.value + here.length());
        let written = |doc: &Doc| {
            let d = Editor::open(doc, sketch)?.dims(0.0).into_iter().find(|d| d.key == dim.key)?;
            Some(span(&d))
        };
        let result = self.set(sketch, &dim, value).map(|mut doc| {
            let mut now = written(&doc).unwrap_or((lo, hi + delta));
            if (now.0 - lo).abs() > 1e-6 {
                let back = shifted(&doc, sketch, &dim.key, out * (lo - now.0));
                let held = back.and_then(|d| Some((written(&d)?, d)));
                if let Some((span, moved)) = held.filter(|(s, _)| (s.0 - lo).abs() < 1e-6) {
                    (doc, now) = (moved, span);
                }
            }
            let mut moves = [false; 2];
            moves[end] = (now.1 - hi).abs() > 1e-6;
            moves[1 - end] = (now.0 - lo).abs() > 1e-6;
            Plan { doc, moves, feature: sketch.to_string() }
        });
        Some(result)
    }

    fn circle_dim(&self, made: &Made, c: &Circle, grown: f64) -> Option<Result<Plan, Stop>> {
        let sketch = made.sketch.as_str();
        let ed = Editor::open(self.doc, sketch)?;
        let p = &ed.plane;
        if made.back.transform_vector3(c.axis.as_dvec3()).dot(p.n).abs() < 0.9999 {
            return None;
        }
        let at = made.back.transform_point3(c.center.as_dvec3()) - p.origin;
        let center = DVec2::new(at.dot(p.u), at.dot(p.v));
        let times = |d: &dims::Dim| if d.diameter { 2.0 } else { 1.0 };
        let fits = |d: &dims::Dim| {
            let middle = match d.look {
                Look::Diameter => (d.from + d.to) / 2.0,
                Look::Radius => d.from,
                _ => return false,
            };
            !d.driven && middle.distance(center) < NEAR && (d.value - c.wall_radius as f64 * times(d)).abs() < NEAR
        };
        let dim = ed.dims(0.0).into_iter().find(fits)?;
        let value = tidy(dim.value + grown * times(&dim), dim.value);
        let done = self.set(sketch, &dim, value);
        Some(done.map(|doc| Plan { doc, moves: [true; 2], feature: sketch.to_string() }))
    }

    /// The document with the sketch dimension at `value`, through the parameter that drives it when one does.
    fn set(&self, sketch: &str, dim: &dims::Dim, value: f64) -> Result<Doc, Stop> {
        if value <= 0.0 {
            return Err(tr!("sketch.problem.notSize", value = value).into());
        }
        let mut doc = self.doc.clone();
        let mut parts = dim.key.splitn(3, '.');
        let (list, id, field) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        let halved = list == "entities" && field == "diameter";
        let stored = if halved { "radius" } else { field };
        let raw = entry(self.doc, sketch, list, id).and_then(|e| e.get(stored));
        match plastic::sketch_driver(self.doc, sketch, list, id, stored, raw) {
            Some(driver) => {
                let (driver, start) = driver?;
                let mut grip = sized(sketch, driver, start);
                self.settle(&mut grip)?;
                grip.apply(&mut doc, if halved { value / 2.0 } else { value })?;
                carried_out(&mut doc);
            }
            None => {
                let mut ed = Editor::open(self.doc, sketch).ok_or("the sketch is gone".to_string())?;
                ed.set_dim(&dim.key, value)?;
                crate::sketch::write(&mut doc, sketch, &ed.entities, &ed.constraints)?;
            }
        }
        Ok(doc)
    }
}

fn makes_a_body(kind: &str, operation: Option<&str>) -> bool {
    match kind {
        "extrude" | "revolve" | "sweep" | "pipe" | "loft" | "box" | "cylinder" | "cone" | "sphere" | "torus" => {
            operation.is_none_or(|o| o == "new")
        }
        "import" | "duplicate" | "mirror" | "split" | "separate" => true,
        _ => kind.starts_with("pattern"),
    }
}

fn sized(feature: &str, driver: Driver, start: f64) -> Grip {
    Grip {
        feature: feature.into(),
        driver,
        start,
        rate: 1.0,
        shift: None,
        mirror: None,
        press_pull: None,
        through: None,
        motion: Motion::Slide,
    }
}

fn entry<'a>(doc: &'a Doc, sketch: &str, list: &str, id: &str) -> Option<&'a Value> {
    let items = crate::tools::feature(doc, sketch)?.get(list)?.as_array()?;
    items.iter().find(|e| e.get("id").and_then(Value::as_str) == Some(id))
}

/// The document with the rectangle `key` belongs to moved by `by`, since a rectangle grows from its middle.
fn shifted(doc: &Doc, sketch: &str, key: &str, by: DVec2) -> Option<Doc> {
    let mut parts = key.splitn(3, '.');
    let (list, id) = (parts.next()?, parts.next()?);
    let item = entry(doc, sketch, list, id)?;
    let rect = match list {
        "entities" => id.to_string(),
        _ => item.get("line")?.as_str()?.split_once('~')?.0.to_string(),
    };
    if entry(doc, sketch, "entities", &rect)?.get("type")?.as_str()? != "rectangle" {
        return None;
    }
    let mut doc = doc.clone();
    let f = doc.get_mut("features")?.as_array_mut()?.iter_mut().find(|f| f["id"] == sketch)?;
    let e = f.get_mut("entities")?.as_array_mut()?.iter_mut().find(|e| e["id"] == rect.as_str())?;
    for (k, d) in [("x", by.x), ("y", by.y)] {
        let v = e.get(k)?.as_f64()?;
        if d != 0.0 {
            e[k] = json!(tidy(v + d, 0.0));
        }
    }
    solve::resolve_feature(&mut doc, sketch, None);
    Some(doc)
}
