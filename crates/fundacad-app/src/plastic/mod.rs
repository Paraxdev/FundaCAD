//! Plastic editing: a face pushed in the viewport edits the feature parameter behind it, or press pulls it when that
//! feature does not push.

use fundacad_client::Doc;
use glam::Vec3;
use serde_json::{json, Value};

pub mod pin;

const SNAP: f64 = 0.1;
/// Steps of SNAP per mm, dividing by it keeps snapped values exact tenths in the file.
const PER_MM: f64 = 10.0;
const ALIGNED: f32 = 0.999;

/// A number in the document: a feature's own field, or the parameter it reads.
#[derive(Clone, Debug, PartialEq)]
pub enum Driver {
    Field {
        feature: String,
        field: String,
    },
    /// Every feature bound to the parameter follows.
    Param(String),
    /// A field that reads a pinned parameter times `scale`, see [`pin`].
    Pinned {
        name: String,
        scale: f64,
    },
}

impl Driver {
    fn set(&self, doc: &mut Doc, value: f64) -> Result<(), String> {
        match self {
            Driver::Field { feature, field } => {
                let f = features_mut(doc)
                    .and_then(|fs| fs.iter_mut().find(|f| id(f) == Some(feature)))
                    .and_then(Value::as_object_mut)
                    .ok_or_else(|| format!("{feature} is gone"))?;
                f.insert(field.clone(), Value::from(value));
                Ok(())
            }
            Driver::Param(name) => fundacad_client::set_param(doc, name, value),
            Driver::Pinned { name, scale } => fundacad_client::set_param(doc, name, value / scale),
        }
    }

    /// The parameter it writes, if any.
    pub fn param(&self) -> Option<&str> {
        match self {
            Driver::Field { .. } => None,
            Driver::Param(name) | Driver::Pinned { name, .. } => Some(name),
        }
    }
}

/// The move that places a primitive, shifted by half its growth so the opposite face stays put.
#[derive(Clone, Debug, PartialEq)]
pub struct Shift {
    pub driver: Driver,
    pub start: f64,
    /// Offset change per unit of the grip's value.
    pub per_value: f64,
}

/// The press-pull a grip makes or edits. Its distance crosses zero, the sign picks join or cut.
#[derive(Clone, Debug, PartialEq)]
pub struct PressPull {
    /// The feature before the drag, put back at `index` whenever the value leaves zero.
    pub feature: Value,
    pub index: usize,
    /// Made by this grip, so a value of zero takes it out of the timeline again.
    pub new: bool,
}

/// What a pushed face edits.
#[derive(Clone, Debug, PartialEq)]
pub struct Grip {
    /// The feature that made the face.
    pub feature: String,
    pub driver: Driver,
    pub start: f64,
    /// Value change per mm the face moves outward. Negative for an extrude with a negative distance.
    pub rate: f64,
    pub shift: Option<Shift>,
    /// A point the face's opposite moves away from by as much as the face, for symmetric growth.
    pub mirror: Option<Vec3>,
    pub press_pull: Option<PressPull>,
    /// The press-pull that cuts on once a join extrude's cap is pushed in past its sketch plane.
    pub through: Option<Box<Grip>>,
}

impl Grip {
    /// The value after pushing the face `travel` mm outward, snapped. It stops short of zero unless the grip is a
    /// press-pull or cuts on through one, and only a new press-pull stops at zero.
    pub fn value(&self, travel: f32) -> f64 {
        let raw = self.start + self.rate * travel as f64;
        let v = (raw * PER_MM).round() / PER_MM;
        if let Some(pp) = &self.press_pull {
            return match (v.abs() < SNAP * 0.5, pp.new) {
                (false, _) => v,
                (true, true) => 0.0,
                (true, false) => SNAP.copysign(raw),
            };
        }
        let sign = self.sign();
        match self.through.is_some() && v * sign <= -SNAP {
            true => v,
            false if v * sign < SNAP => sign * SNAP,
            false => v,
        }
    }

    fn sign(&self) -> f64 {
        if self.start < 0.0 {
            -1.0
        } else {
            1.0
        }
    }

    /// How far the face has moved outward at `value`.
    pub fn travel(&self, value: f64) -> f32 {
        ((value - self.start) / self.rate) as f32
    }

    pub fn label(&self) -> String {
        match &self.driver {
            Driver::Field { feature, field } => format!("{feature} {field}"),
            Driver::Param(name) | Driver::Pinned { name, .. } => name.clone(),
        }
    }

    /// Whether dragging adds a press-pull rather than editing a feature already there.
    pub fn adds(&self) -> bool {
        self.press_pull.as_ref().is_some_and(|p| p.new)
    }

    pub fn apply(&self, doc: &mut Doc, value: f64) -> Result<(), String> {
        if let Some(pp) = &self.press_pull {
            let fs = features_mut(doc).ok_or("the document has no features")?;
            let at = fs.iter().position(|f| id(f) == Some(&self.feature));
            match at {
                Some(i) if value == 0.0 && pp.new => {
                    fs.remove(i);
                    shift_rollback(doc, i, false);
                    return Ok(());
                }
                None if value == 0.0 && pp.new => return Ok(()),
                None => {
                    let i = pp.index.min(fs.len());
                    fs.insert(i, pp.feature.clone());
                    shift_rollback(doc, i, true);
                }
                Some(_) => {}
            }
            // A set mode keeps its operation, so the face stops where it starts to cut or add instead of crossing it.
            let (value, op) = match pp.feature.get("mode").and_then(Value::as_str) {
                Some("cut") => (value.min(0.0), "cut"),
                Some("join") => (value.max(0.0), "join"),
                _ => (value, if value < 0.0 { "cut" } else { "join" }),
            };
            self.driver.set(doc, value)?;
            let f = features_mut(doc).and_then(|fs| fs.iter_mut().find(|f| id(f) == Some(&self.feature)));
            if let Some(f) = f.and_then(Value::as_object_mut).filter(|f| f.contains_key("operation")) {
                f.insert("operation".into(), Value::from(op));
            }
            return Ok(());
        }
        if let Some(through) = &self.through {
            let past = value * self.sign() < 0.0;
            let depth = (self.travel(value) as f64 * PER_MM).round() / PER_MM;
            through.apply(doc, if past { depth } else { 0.0 })?;
            return self.driver.set(doc, if past { self.start } else { value });
        }
        self.driver.set(doc, value)?;
        if let Some(s) = &self.shift {
            s.driver.set(doc, s.start + s.per_value * (value - self.start))?;
        }
        Ok(())
    }
}

/// A body by id, with the feature that owns each of its faces.
#[derive(Clone, Copy, Debug)]
pub struct Faces<'a> {
    pub id: &'a str,
    pub owners: &'a [Option<String>],
}

impl Faces<'_> {
    /// Whether feature `f` built into this body: the body or targets it names, else a face of the body it owns.
    fn made_by(&self, f: &Value) -> bool {
        let named = match (f.get("body"), f.get("targets")) {
            (Some(Value::String(b)), _) => Some(vec![b.as_str()]),
            (_, Some(Value::Array(t))) if !t.is_empty() => Some(t.iter().filter_map(Value::as_str).collect()),
            _ => None,
        };
        match named {
            Some(bodies) => bodies.contains(&self.id),
            None => self.owners.iter().flatten().any(|o| Some(o.as_str()) == id(f)),
        }
    }
}

/// The grip for a face of `body` picked at `at`: the value of `owner` where that pushes, otherwise a new press-pull
/// when the face is `flat`.
pub fn pick(doc: &Doc, owner: Option<&str>, body: Faces, normal: Vec3, at: Vec3, flat: bool) -> Result<Grip, String> {
    let refused = match owner {
        Some(owner) => match grip(doc, owner, body, normal, at) {
            Ok(g) => return Ok(g),
            Err(why) => why,
        },
        None => "this face has no feature behind it".into(),
    };
    if !flat {
        return Err(format!("{refused}, and a curved face does not press pull yet"));
    }
    press_pull(doc, body.id, normal, at)
}

/// A press-pull of the flat face of `body` facing `normal` through `at`, added at the rollback marker.
pub fn press_pull(doc: &Doc, body: &str, normal: Vec3, at: Vec3) -> Result<Grip, String> {
    let features = doc.get("features").and_then(Value::as_array).ok_or("the document has no features")?;
    let taken = |n: &usize| features.iter().any(|f| id(f) == Some(format!("pp{n}").as_str()));
    let name = format!("pp{}", (1..).find(|n| !taken(n)).unwrap_or(1));
    let rollback = doc.get("rollback").and_then(Value::as_f64).map(|r| r.max(0.0) as usize);
    let index = rollback.map_or(features.len(), |r| r.min(features.len()));
    let round = |v: f32, places: f64| ((v as f64) * places).round() / places;
    let normal = normal.normalize_or_zero();
    let feature = json!({
        "id": name,
        "type": "press-pull",
        "face": {
            "kind": "face",
            "by": "tracked",
            "point": [round(at.x, 1e4), round(at.y, 1e4), round(at.z, 1e4)],
            "normal": [round(normal.x, 1e6), round(normal.y, 1e6), round(normal.z, 1e6)],
        },
        "distance": 0.0,
        "operation": "join",
        "body": body,
        "keepBlends": true,
    });
    Ok(Grip {
        driver: Driver::Field { feature: name.clone(), field: "distance".into() },
        feature: name,
        start: 0.0,
        rate: 1.0,
        shift: None,
        mirror: None,
        press_pull: Some(PressPull { feature, index, new: true }),
        through: None,
    })
}

/// The grip for a face of `owner` in `body` with outward `normal`, picked at `at`. A face `owner` only trimmed, as a
/// fillet trims the caps it rounds, grips the earlier feature of the body whose face lies where the picked one does.
pub fn grip(doc: &Doc, owner: &str, body: Faces, normal: Vec3, at: Vec3) -> Result<Grip, String> {
    let features = doc.get("features").and_then(Value::as_array).ok_or("the document has no features")?;
    let index = features.iter().position(|f| id(f) == Some(owner)).ok_or_else(|| format!("no feature {owner}"))?;
    let refused = match made(doc, features, index, body.id, normal, at) {
        Ok(g) => return Ok(g),
        Err(why) => why,
    };
    if !trims(features, index, normal) {
        return Err(refused);
    }
    earlier(doc, features, index, body, normal, at).ok_or(refused)
}

fn kind(f: &Value) -> &str {
    f.get("type").and_then(Value::as_str).unwrap_or("?")
}

/// Whether feature `index` may own the face only by trimming an earlier one: not a face a pushable feature made itself,
/// so an extrude's own wall, square to its sketch, or a primitive's face never hands over to another feature.
fn trims(features: &[Value], index: usize, normal: Vec3) -> bool {
    let f = &features[index];
    match kind(f) {
        "box" | "cylinder" | "press-pull" => false,
        "extrude" => {
            let sketch = f.get("sketch").and_then(Value::as_str);
            let axis = sketch.and_then(|s| features.iter().find(|f| id(f) == Some(s))).and_then(sketch_axis);
            axis.is_some_and(|axis| normal.dot(axis).abs() > 1.0 - ALIGNED)
        }
        _ => true,
    }
}

/// The latest feature of `body` before `index` whose own face lies on the plane of the picked one. A feature that
/// moves, copies or reshapes bodies in between ends the search, the faces before it sat elsewhere.
fn earlier(doc: &Doc, features: &[Value], index: usize, body: Faces, normal: Vec3, at: Vec3) -> Option<Grip> {
    const ENDS: [&str; 13] = [
        "scale",
        "mirror",
        "patternRect",
        "patternLinear",
        "patternCircular",
        "shell",
        "split",
        "separate",
        "boolean",
        "duplicate",
        "joint",
        "mechanism",
        "offsetFace",
    ];
    let suppressed: Vec<&str> =
        doc.get("suppressed").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    let live = |f: &Value| !id(f).is_some_and(|i| suppressed.contains(&i));
    let moves = |f: &Value| {
        kind(f) == "move"
            && f.get("bodies").and_then(Value::as_array).is_none_or(|b| b.iter().any(|b| b.as_str() == Some(body.id)))
    };
    let fits = |i: usize| {
        let f = &features[i];
        (live(f) && body.made_by(f))
            .then(|| made(doc, features, i, body.id, normal, at).ok())
            .flatten()
            .filter(|g| lies_on(features, i, g, normal, at))
    };
    for i in (0..index).rev() {
        let f = &features[i];
        if !live(f) {
            continue;
        }
        if moves(f) {
            let placed = i.checked_sub(1).filter(|&p| matches!(kind(&features[p]), "box" | "cylinder"));
            return placed.and_then(fits);
        }
        if ENDS.contains(&kind(f)) {
            return None;
        }
        if !matches!(kind(f), "extrude" | "box" | "cylinder" | "press-pull") {
            continue;
        }
        if let Some(g) = fits(i) {
            return Some(g);
        }
    }
    None
}

/// Whether the face of feature `index` that `g` pushes lies on the plane through `at` facing `normal`.
fn lies_on(features: &[Value], index: usize, g: &Grip, normal: Vec3, at: Vec3) -> bool {
    const TOL: f64 = 0.01;
    let f = &features[index];
    let close = |a: f64, b: f64| (a - b).abs() <= TOL;
    match f.get("type").and_then(Value::as_str) {
        Some("extrude") => {
            let sketch = f.get("sketch").and_then(Value::as_str);
            let plane = sketch.and_then(|s| features.iter().find(|f| id(f) == Some(s))).and_then(sketch_plane);
            let symmetric = f.get("symmetric").and_then(Value::as_bool) == Some(true);
            plane.is_some_and(|(origin, axis)| {
                let offset = (at - origin).dot(axis) as f64;
                let side = normal.dot(axis).signum() as f64;
                match symmetric {
                    true => close(offset, side * g.start.abs()),
                    false => close(offset, g.start) && side * g.start > 0.0,
                }
            })
        }
        Some("box" | "cylinder") => {
            let along = normal.dot(Vec3::X).abs().max(normal.dot(Vec3::Y).abs()).max(normal.dot(Vec3::Z).abs());
            let k = [Vec3::X, Vec3::Y, Vec3::Z].into_iter().position(|a| normal.dot(a).abs() == along).unwrap_or(2);
            let centre = g.shift.as_ref().map_or(0.0, |s| s.start);
            close(at[k] as f64 - centre, normal[k].signum() as f64 * g.start * 0.5)
        }
        Some("press-pull") => {
            let point = f.get("face").and_then(|face| face.get("point")).and_then(Value::as_array);
            let point = point.and_then(|a| {
                let n = |i: usize| a.get(i).and_then(Value::as_f64).map(|x| x as f32);
                Some(Vec3::new(n(0)?, n(1)?, n(2)?))
            });
            point.is_some_and(|p| close((at - p).dot(normal) as f64, g.start))
        }
        _ => false,
    }
}

/// The grip for a face feature `index` made itself.
fn made(doc: &Doc, features: &[Value], index: usize, body: &str, normal: Vec3, at: Vec3) -> Result<Grip, String> {
    let f = &features[index];
    let owner = id(f).unwrap_or("?");
    match f.get("type").and_then(Value::as_str).unwrap_or("?") {
        "extrude" => extrude(doc, features, f, owner, body, normal, at),
        "box" => primitive(doc, &features[index..], owner, body, normal, at),
        "cylinder" => primitive(doc, &features[index..], owner, body, normal, at),
        "press-pull" => pressed(doc, f, index, owner, normal),
        kind => Err(format!("{kind} faces do not push yet")),
    }
}

/// The pushed face of a press-pull moves on with its distance, its walls do not.
fn pressed(doc: &Doc, f: &Value, index: usize, owner: &str, normal: Vec3) -> Result<Grip, String> {
    if ["upTo", "upToPlane", "upToPoint"].iter().any(|k| f.get(*k).is_some_and(|v| !v.is_null())) {
        return Err("an up to press pull does not push yet".into());
    }
    if f.get("direction").and_then(Value::as_str) == Some("axis") {
        return Err("a press pull along an axis does not push yet".into());
    }
    if f.get("mode").and_then(Value::as_str).is_some_and(|m| !["", "auto", "cut", "join"].contains(&m)) {
        return Err("a press pull with a set mode does not push yet".into());
    }
    if f.get("taper").is_some_and(|t| !t.is_null() && t.as_f64() != Some(0.0)) {
        return Err("a tapered press pull does not push yet".into());
    }
    let face = f.get("face").ok_or_else(|| format!("{owner} has no face"))?;
    let facing = match face.get("by").and_then(Value::as_str) {
        Some("tracked") => face.get("normal"),
        Some("normal") => face.get("dir"),
        _ => None,
    };
    let facing = facing
        .and_then(Value::as_array)
        .and_then(|a| {
            let n = |i: usize| a.get(i).and_then(Value::as_f64).map(|x| x as f32);
            Vec3::new(n(0)?, n(1)?, n(2)?).try_normalize()
        })
        .ok_or("a press pull of a face picked by point or of many faces does not push yet")?;
    if normal.dot(facing) < ALIGNED {
        return Err(format!("this is a wall of {owner}, push its face"));
    }
    let (driver, start) = number(doc, owner, "distance", f.get("distance"))?;
    let press_pull = Some(PressPull { feature: f.clone(), index, new: false });
    Ok(Grip { feature: owner.into(), driver, start, rate: 1.0, shift: None, mirror: None, press_pull, through: None })
}

/// Only the far cap of an extrude pushes, or either cap of a symmetric one.
fn extrude(
    doc: &Doc,
    features: &[Value],
    f: &Value,
    owner: &str,
    body: &str,
    normal: Vec3,
    at: Vec3,
) -> Result<Grip, String> {
    let operation = f.get("operation").and_then(Value::as_str).unwrap_or("new");
    if operation != "new" && operation != "join" {
        return Err(format!("faces of a {operation} extrude do not push yet"));
    }
    let text = |k: &str| f.get(k).and_then(Value::as_str);
    if text("startType").is_some_and(|t| t != "sketch") {
        return Err("an extrude with a moved start does not push yet".into());
    }
    if text("endType").is_some_and(|t| t != "distance") {
        return Err("an up to extrude does not push yet".into());
    }
    if f.get("taper").is_some_and(|t| !t.is_null() && t.as_f64() != Some(0.0)) {
        return Err("a tapered extrude does not push yet".into());
    }
    if f.get("twoSided").and_then(Value::as_bool) == Some(true) {
        return Err("a two sided extrude does not push yet".into());
    }
    let symmetric = f.get("symmetric").and_then(Value::as_bool) == Some(true);
    let (driver, start) = number(doc, owner, "distance", f.get("distance"))?;
    let sketch = f.get("sketch").and_then(Value::as_str);
    let sketch = sketch.and_then(|s| features.iter().find(|f| id(f) == Some(s)));
    let plane = sketch.and_then(sketch_plane);
    let axis = sketch.and_then(sketch_axis);
    if axis.is_some_and(|axis| normal.dot(axis).abs() < ALIGNED) {
        return Err("a wall of an extrude does not push yet, push an end".into());
    }
    let near = |(origin, axis): (Vec3, Vec3)| (((at - origin).dot(axis)) as f64).abs() < start.abs() * 0.5;
    let on_sketch = match plane {
        Some(p) => near(p),
        None => {
            axis.is_some_and(|axis| (normal.dot(axis) as f64) * start < 0.0)
                || sketch.and_then(plane_def).is_some_and(near)
        }
    };
    if !symmetric && on_sketch {
        return Err("this end sits on the sketch, push the far end".into());
    }
    let mirror = match (symmetric, plane) {
        (false, _) => None,
        (true, Some((origin, _))) => Some(origin),
        (true, None) => return Err("a symmetric extrude on a face does not push yet".into()),
    };
    let rate = if start < 0.0 { -1.0 } else { 1.0 };
    // FundaCAD 1 cuts a face pushed in past where its extrude starts, a join extrude has a body below to pocket.
    let through = match (operation, symmetric) {
        ("join", false) => {
            let mut pp = press_pull(doc, body, normal, at)?;
            // An offset of the cap moves it no further than the boss is tall, a cut prism goes on into the body.
            if let Some(p) = pp.press_pull.as_mut() {
                p.feature["mode"] = json!("cut");
            }
            Some(Box::new(pp))
        }
        _ => None,
    };
    Ok(Grip { feature: owner.into(), driver, start, rate, shift: None, mirror, press_pull: None, through })
}

/// A box or cylinder centred on the origin. The face grows the size along its axis, and the move right after the
/// primitive shifts by half of it so the opposite face stays. With no move the primitive grows from its centre.
fn primitive(doc: &Doc, from: &[Value], owner: &str, body: &str, normal: Vec3, at: Vec3) -> Result<Grip, String> {
    let f = &from[0];
    let cylinder = f.get("type").and_then(Value::as_str) == Some("cylinder");
    let (k, axis) = [Vec3::X, Vec3::Y, Vec3::Z]
        .into_iter()
        .enumerate()
        .find(|(_, a)| normal.dot(*a).abs() >= ALIGNED)
        .ok_or("this face is not square to the axes, a rotated primitive does not push yet")?;
    let field = match (cylinder, k) {
        (true, 2) => "height",
        (true, _) => return Err("the side of a cylinder does not push yet, push an end".into()),
        (false, 0) => "length",
        (false, 1) => "width",
        (false, _) => "height",
    };
    let (driver, start) = number(doc, owner, field, f.get(field))?;
    if start <= 0.0 {
        return Err(format!("{owner} has no {field}"));
    }
    let applies = |m: &Value| match m.get("bodies").and_then(Value::as_array) {
        None => true,
        Some(b) => b.iter().any(|b| b.as_str() == Some(body)),
    };
    let moves = || from[1..].iter().filter(|m| m.get("type").and_then(Value::as_str) == Some("move"));
    if moves().any(|m| applies(m) && rotates(doc, m)) {
        return Err(format!("{owner} is rotated by a move, a rotated primitive does not push yet"));
    }
    let placing = from.get(1).filter(|m| m.get("type").and_then(Value::as_str) == Some("move"));
    let shift = match placing {
        None => None,
        Some(m) => {
            let only_this =
                m.get("bodies").and_then(Value::as_array).is_none_or(|b| b.len() == 1 && b[0].as_str() == Some(body));
            if !only_this {
                return Err(format!("the move after {owner} places other bodies too"));
            }
            let move_id = id(m).unwrap_or("?");
            let offset = ["dx", "dy", "dz"][k];
            let per_value = 0.5 * normal.dot(axis).signum() as f64;
            let follows = driver.param().zip(bound(doc, move_id, offset)).and_then(|(name, (_, def))| {
                let expr = def.get("expr").and_then(Value::as_str)?;
                let at = |v: f64| fundacad_core::params::eval_expr(expr, &[(name, v)][..]).ok();
                let scale = match &driver {
                    Driver::Pinned { scale, .. } => *scale,
                    _ => 1.0,
                };
                let (a, b, c) = (at(0.0)?, at(1.0)?, at(2.0)?);
                if (b - a).abs() < 1e-12 && (c - b).abs() < 1e-12 {
                    return None;
                }
                Some((name, (b - a) / scale, ((c - b) - (b - a)).abs() < 1e-9))
            });
            match follows {
                Some((name, _, false)) => {
                    return Err(format!("the move after {owner} follows {name} in a way a drag cannot keep"))
                }
                // A pin wrote the move as an expression of the size, so the face it was pinned from moves alone.
                Some((_, slope, true)) if (slope - per_value).abs() < 1e-9 => None,
                Some((name, ..)) => return Err(format!("{name} grows {owner} on its other side, push that face")),
                None => {
                    let (driver, start) = number(doc, move_id, offset, m.get(offset).or(Some(&Value::from(0))))?;
                    if let Some(name) = driver.param() {
                        if uses(doc, name) > 1 {
                            return Err(format!("{name} places {owner} and other features too"));
                        }
                    }
                    Some(Shift { driver, start, per_value })
                }
            }
        }
    };
    let (rate, mirror) = match (shift.is_some(), placing.is_some()) {
        (true, _) | (false, true) => (1.0, None),
        (false, false) => (2.0, Some(at - normal * (start as f32 * 0.5))),
    };
    Ok(Grip { feature: owner.into(), driver, start, rate, shift, mirror, press_pull: None, through: None })
}

/// The model parameter bound to `feature`'s `field`, by name.
fn bound<'a>(doc: &'a Doc, feature: &str, field: &str) -> Option<(&'a String, &'a Value)> {
    doc.get("paramDefs")?.as_object()?.iter().find(|(_, d)| {
        let t = |k: &str| d.get("target").and_then(|t| t.get(k)).and_then(Value::as_str);
        t("kind") == Some("feature") && t("feature") == Some(feature) && t("field") == Some(field)
    })
}

fn plain(expr: &str) -> bool {
    expr.trim().parse::<f64>().is_ok_and(f64::is_finite)
}

/// A field read as a literal or through a parameter. A field bound to a model parameter writes that parameter, or the
/// pinned parameter it reads, so the next recompute does not undo the edit.
fn number(doc: &Doc, feature: &str, field: &str, v: Option<&Value>) -> Result<(Driver, f64), String> {
    if let Some((model, def)) = bound(doc, feature, field) {
        let expr = def.get("expr").and_then(Value::as_str).unwrap_or_default();
        let defs = doc.get("paramDefs").and_then(Value::as_object);
        let value = |d: &Value| d.get("value").and_then(Value::as_f64).unwrap_or(0.0);
        if plain(expr) {
            return Ok((Driver::Param(model.clone()), value(def)));
        }
        let pinned = pin::read(expr).and_then(|(name, scale)| {
            let d = defs?.get(name)?;
            plain(d.get("expr")?.as_str()?).then(|| (Driver::Pinned { name: name.into(), scale }, value(d) * scale))
        });
        return pinned.ok_or_else(|| format!("{feature} {field} follows {expr}, change it in Parameters"));
    }
    match v {
        Some(Value::Number(n)) => {
            let driver = Driver::Field { feature: feature.into(), field: field.into() };
            Ok((driver, n.as_f64().unwrap_or(0.0)))
        }
        Some(Value::String(name)) => {
            let expr = doc.get("paramDefs").and_then(|d| d.get(name)).and_then(|d| d.get("expr")?.as_str());
            if let Some(expr) = expr.filter(|e| !plain(e)) {
                return Err(format!("{name} is {expr}, change it in Parameters"));
            }
            let v = doc.get("parameters").and_then(|p| p.get(name)).and_then(Value::as_f64);
            Ok((Driver::Param(name.clone()), v.ok_or_else(|| format!("no parameter {name}"))?))
        }
        _ => Err(format!("{feature} has no {field}")),
    }
}

fn rotates(doc: &Doc, m: &Value) -> bool {
    ["rx", "ry", "rz"].iter().any(|k| match m.get(*k) {
        None | Some(Value::Null) => false,
        Some(v) => number(doc, "", k, Some(v)).map_or(true, |(_, a)| a != 0.0),
    })
}

/// How many feature fields read the parameter `name`.
fn uses(doc: &Doc, name: &str) -> usize {
    fn count(v: &Value, name: &str) -> usize {
        match v {
            Value::String(s) => usize::from(s == name),
            Value::Array(a) => a.iter().map(|v| count(v, name)).sum(),
            Value::Object(o) => o.iter().filter(|(k, _)| *k != "id").map(|(_, v)| count(v, name)).sum(),
            _ => 0,
        }
    }
    doc.get("features").map_or(0, |f| count(f, name))
}

/// Origin and unit normal of a sketch drawn on a world plane or a given one. None for a datum or a face.
fn sketch_plane(sketch: &Value) -> Option<(Vec3, Vec3)> {
    if sketch.get("face").is_some() {
        return None;
    }
    plane_def(sketch)
}

/// The normal of a sketch's plane. A sketch that follows a face keeps the plane it was drawn on, whose origin may have
/// moved with the face since but whose normal still tells a wall from a cap.
fn sketch_axis(sketch: &Value) -> Option<Vec3> {
    plane_def(sketch).map(|(_, axis)| axis)
}

fn plane_def(sketch: &Value) -> Option<(Vec3, Vec3)> {
    if sketch.get("planeId").is_some() {
        return None;
    }
    match sketch.get("plane")? {
        Value::String(s) => match s.as_str() {
            "XY" => Some((Vec3::ZERO, Vec3::Z)),
            "XZ" => Some((Vec3::ZERO, -Vec3::Y)),
            "YZ" => Some((Vec3::ZERO, Vec3::X)),
            _ => None,
        },
        plane => {
            let v = |k: &str| {
                let a = plane.get(k)?.as_array()?;
                let n = |i: usize| a.get(i).and_then(Value::as_f64).map(|x| x as f32);
                Some(Vec3::new(n(0)?, n(1)?, n(2)?))
            };
            Some((v("origin")?, v("normal")?.try_normalize()?))
        }
    }
}

/// Keeps the rollback marker after the same features once one is put in or taken out at `index`.
fn shift_rollback(doc: &mut Doc, index: usize, inserted: bool) {
    let Some(marker) = doc.get("rollback").filter(|v| v.is_number()) else { return };
    let whole = marker.is_u64();
    let r = marker.as_f64().unwrap_or(0.0).max(0.0) as usize;
    let r = match inserted {
        true if index <= r => r + 1,
        false if index < r => r - 1,
        _ => return,
    };
    // Written back as the kind of number it was, so taking the press-pull out again gives an equal document.
    doc.insert("rollback".into(), if whole { Value::from(r) } else { Value::from(r as f64) });
}

fn id(f: &Value) -> Option<&str> {
    f.get("id").and_then(Value::as_str)
}

fn features_mut(doc: &mut Doc) -> Option<&mut Vec<Value>> {
    doc.get_mut("features").and_then(Value::as_array_mut)
}

#[cfg(test)]
#[path = "plastic_edit_tests.rs"]
mod tests;
