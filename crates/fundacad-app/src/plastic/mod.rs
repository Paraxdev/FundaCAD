//! Plastic editing: a face pushed in the viewport edits the feature parameter behind it, or press pulls it when that
//! feature does not push.

use fundacad_client::Doc;
use glam::Vec3;
use serde_json::{json, Value};

pub mod free;
pub mod pin;
pub mod snap;

const SNAP: f64 = 0.1;
/// Steps of SNAP per mm, dividing by it keeps snapped values exact tenths in the file.
const PER_MM: f64 = 10.0;
/// The least distance a press-pull crossing zero keeps.
const LEAST: f64 = 0.01;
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
    /// `name` is solved for the value wanted of `target`, an expression that rests on it.
    Free {
        name: String,
        target: String,
        /// Not empty while nobody has said which to change.
        choices: Vec<String>,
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
            Driver::Free { name, target, .. } => {
                let x = free::solve(doc, target, name, value)?;
                fundacad_client::set_param(doc, name, x)
            }
        }
    }

    /// The parameter it writes, if any.
    pub fn param(&self) -> Option<&str> {
        match self {
            Driver::Field { .. } => None,
            Driver::Param(name) | Driver::Pinned { name, .. } | Driver::Free { name, .. } => Some(name),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Flat,
    /// Fitted by a cylinder about `axis`, or a sphere when there is none. `convex` when the solid is inside it.
    Round {
        axis: Option<Vec3>,
        radius: f32,
        convex: bool,
    },
    Curved {
        convex: bool,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Motion {
    /// The mesh can stretch it and it snaps to planes.
    #[default]
    Slide,
    Radial,
    /// The value is in degrees.
    Turn,
}

/// The move that places a primitive, shifted by half its growth so the opposite face stays put.
#[derive(Clone, Debug, PartialEq)]
pub struct Shift {
    pub driver: Driver,
    pub start: f64,
    /// Offset change per unit of the grip's value.
    pub per_value: f64,
    /// The move itself and its place, when the primitive had none. It is there only while the value is off its start.
    pub new: Option<(usize, Value)>,
}

/// The press-pull a grip makes or edits. Its distance crosses zero, the sign picks join or cut.
#[derive(Clone, Debug, PartialEq)]
pub struct PressPull {
    /// The feature before the drag, put back at `index` whenever the value leaves zero.
    pub feature: Value,
    pub index: usize,
    /// Made by this grip, so a value of zero takes it out of the timeline again.
    pub new: bool,
    /// The distance that leaves a round face its smallest radius, the value goes no further to that side.
    pub stop: Option<f64>,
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
    pub motion: Motion,
}

impl Grip {
    /// The value after pushing the face `travel` mm outward, snapped. It stops short of zero unless the grip is a
    /// press-pull or cuts on through one, and only a new press-pull stops at zero.
    pub fn value(&self, travel: f32) -> f64 {
        let raw = self.raw(travel);
        self.clamp((raw * PER_MM).round() / PER_MM, raw)
    }

    pub fn raw(&self, travel: f32) -> f64 {
        self.start + self.rate * travel as f64
    }

    /// `v`, snapped from `raw`, kept to what the grip allows: short of zero unless it crosses into a press-pull, and
    /// a revolve short of a whole turn, which would leave no end to drag.
    pub fn clamp(&self, v: f64, raw: f64) -> f64 {
        let v = match self.motion {
            Motion::Turn => v.clamp(-359.9, 359.9),
            _ => v,
        };
        if let Some(pp) = &self.press_pull {
            let v = match pp.stop {
                Some(s) if s < 0.0 => v.max(s),
                Some(s) => v.min(s),
                None => v,
            };
            return match (v.abs() < LEAST * 0.5, pp.new) {
                (false, _) => v,
                (true, true) => 0.0,
                (true, false) => LEAST.copysign(raw),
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
            Driver::Free { target, choices, .. } if !choices.is_empty() => target.clone(),
            Driver::Free { name, .. } => name.clone(),
        }
    }

    pub fn ask(&self) -> Option<(&str, &[String])> {
        match &self.driver {
            Driver::Free { target, choices, .. } if !choices.is_empty() => Some((target, choices)),
            _ => None,
        }
    }

    pub fn choose(&mut self, name: &str) -> bool {
        match &mut self.driver {
            Driver::Free { name: n, choices, .. } if choices.iter().any(|c| c == name) => {
                *n = name.to_string();
                choices.clear();
                true
            }
            _ => false,
        }
    }

    /// The grip growing its primitive both ways from the middle, as typing the size does, when no move places it yet.
    /// `normal` and `at` are the face's.
    pub fn from_middle(mut self, normal: Vec3, at: Vec3) -> Self {
        if self.shift.take_if(|s| s.new.is_some()).is_some() {
            self.rate *= 2.0;
            self.mirror = Some(at - normal * (self.start as f32 * 0.5));
        }
        self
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
            if let Some((index, feature)) = &s.new {
                let fs = features_mut(doc).ok_or("the document has no features")?;
                let at = fs.iter().position(|f| id(f) == id(feature));
                match at {
                    Some(i) if value == self.start => {
                        fs.remove(i);
                        shift_rollback(doc, i, false);
                        return Ok(());
                    }
                    None if value == self.start => return Ok(()),
                    None => {
                        let i = (*index).min(fs.len());
                        fs.insert(i, feature.clone());
                        shift_rollback(doc, i, true);
                    }
                    Some(_) => {}
                }
            }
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
    /// A point of each face as built, empty where that is not known.
    pub spots: &'a [Option<Vec3>],
}

impl Faces<'_> {
    /// How far along `dir` the faces `owner` made lie.
    fn reach(&self, owner: &str, dir: Vec3) -> Option<f32> {
        let faces = self.owners.iter().zip(self.spots).filter(|(o, _)| o.as_deref() == Some(owner));
        faces.filter_map(|(_, at)| at.map(|at| at.dot(dir))).reduce(f32::max)
    }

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

/// The grip for a face of `body` picked at `at`: the value of `owner` where that pushes, otherwise a new press-pull.
pub fn pick(doc: &Doc, owner: Option<&str>, body: Faces, normal: Vec3, at: Vec3, shape: Shape) -> Result<Grip, String> {
    if let Some(Ok(g)) = owner.map(|owner| grip_shaped(doc, owner, body, normal, at, shape)) {
        return Ok(g);
    }
    match shape {
        Shape::Flat => press_pull(doc, body.id, normal, at),
        _ => press_pull_curved(doc, body.id, at, shape),
    }
}

/// [`pick`] for a drag, where only the face held may move. A primitive that joins or cuts has no move of its own to
/// make up for growing from its middle, so its flat faces press-pull.
pub fn pull(doc: &Doc, owner: Option<&str>, body: Faces, normal: Vec3, at: Vec3, shape: Shape) -> Result<Grip, String> {
    let g = pick(doc, owner, body, normal, at, shape)?;
    match shape == Shape::Flat && g.motion == Motion::Slide && g.rate.abs() == 2.0 {
        true => press_pull(doc, body.id, normal, at),
        false => Ok(g),
    }
}

/// A press-pull of the flat face of `body` facing `normal` through `at`, added at the rollback marker.
pub fn press_pull(doc: &Doc, body: &str, normal: Vec3, at: Vec3) -> Result<Grip, String> {
    let normal = normal.normalize_or_zero();
    let face = json!({
        "kind": "face",
        "by": "tracked",
        "point": rounded(at, 1e4),
        "normal": rounded(normal, 1e6),
    });
    let mut g = added(doc, body, face)?;
    if let Some(pp) = g.press_pull.as_mut() {
        // An offset of a curved face has no use for it, the engine carries blends around a flat one.
        pp.feature["keepBlends"] = json!(true);
        pp.feature["liftBlends"] = json!(true);
        pp.feature["readBlends"] = json!(true);
        pp.feature["allowFacets"] = json!(true);
    }
    Ok(g)
}

/// A press-pull of a curved face, which a cylinder or sphere takes as a new radius and any other as an offset.
fn press_pull_curved(doc: &Doc, body: &str, at: Vec3, shape: Shape) -> Result<Grip, String> {
    let face = json!({"kind": "face", "by": "nearest", "point": rounded(at, 1e4), "body": body});
    let mut g = added(doc, body, face)?;
    g.motion = Motion::Radial;
    if let (Some(pp), Shape::Round { radius, convex, .. }) = (g.press_pull.as_mut(), shape) {
        pp.stop = Some(collapse(radius, convex));
    }
    Ok(g)
}

/// The distance that leaves a round face of `radius` the smallest radius a drag makes.
fn collapse(radius: f32, convex: bool) -> f64 {
    let most = (radius as f64 * (1.0 - crate::viewport::COLLAPSE_FRACTION) * 1e3).floor() / 1e3;
    if convex {
        -most
    } else {
        most
    }
}

fn rounded(v: Vec3, places: f64) -> [f64; 3] {
    v.to_array().map(|c| (c as f64 * places).round() / places + 0.0)
}

/// A new press-pull of `face` at the rollback marker.
fn added(doc: &Doc, body: &str, face: Value) -> Result<Grip, String> {
    let features = doc.get("features").and_then(Value::as_array).ok_or("the document has no features")?;
    let taken = |n: &usize| features.iter().any(|f| id(f) == Some(format!("pp{n}").as_str()));
    let name = format!("pp{}", (1..).find(|n| !taken(n)).unwrap_or(1));
    let rollback = doc.get("rollback").and_then(Value::as_f64).map(|r| r.max(0.0) as usize);
    let index = rollback.map_or(features.len(), |r| r.min(features.len()));
    let feature = json!({
        "id": name,
        "type": "press-pull",
        "face": face,
        "distance": 0.0,
        "operation": "join",
        "body": body,
    });
    Ok(Grip {
        driver: Driver::Field { feature: name.clone(), field: "distance".into() },
        feature: name,
        start: 0.0,
        rate: 1.0,
        shift: None,
        mirror: None,
        press_pull: Some(PressPull { feature, index, new: true, stop: None }),
        through: None,
        motion: Motion::Slide,
    })
}

/// The grip for a face of `owner` in `body` with outward `normal`, picked at `at`. A face `owner` only trimmed, as a
/// fillet trims the caps it rounds, grips the earlier feature of the body whose face lies where the picked one does.
pub fn grip(doc: &Doc, owner: &str, body: Faces, normal: Vec3, at: Vec3) -> Result<Grip, String> {
    grip_shaped(doc, owner, body, normal, at, Shape::Flat)
}

/// A flat face a hole owns is first looked for among the faces it only cut through, before it is taken for a floor.
pub fn grip_shaped(doc: &Doc, owner: &str, body: Faces, normal: Vec3, at: Vec3, shape: Shape) -> Result<Grip, String> {
    let features = doc.get("features").and_then(Value::as_array).ok_or("the document has no features")?;
    let index = features.iter().position(|f| id(f) == Some(owner)).ok_or_else(|| format!("no feature {owner}"))?;
    let flat = shape == Shape::Flat;
    if flat && kind(&features[index]) == "hole" {
        if let Some(g) = earlier(doc, features, index, body, normal, at) {
            return Ok(g);
        }
    }
    let refused = match made(doc, features, index, body, normal, at, shape) {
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
        "box" | "cylinder" | "cone" | "sphere" | "torus" | "revolve" | "press-pull" => false,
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
    const ENDS: [&str; 14] = [
        "scale",
        "mirror",
        "patternRect",
        "patternLinear",
        "patternCircular",
        "patternPath",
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
            .then(|| made(doc, features, i, body, normal, at, Shape::Flat).ok())
            .flatten()
            .filter(|g| lies_on(features, i, g, normal, at))
    };
    for i in (0..index).rev() {
        let f = &features[i];
        if !live(f) {
            continue;
        }
        if moves(f) {
            let placed = i.checked_sub(1).filter(|&p| matches!(kind(&features[p]), "box" | "cylinder" | "cone"));
            return placed.and_then(fits);
        }
        if ENDS.contains(&kind(f)) {
            return None;
        }
        if !matches!(kind(f), "extrude" | "box" | "cylinder" | "cone" | "press-pull") {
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
        Some("box" | "cylinder" | "cone") => {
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
fn made(
    doc: &Doc,
    features: &[Value],
    index: usize,
    body: Faces,
    normal: Vec3,
    at: Vec3,
    shape: Shape,
) -> Result<Grip, String> {
    let f = &features[index];
    let owner = id(f).unwrap_or("?");
    match f.get("type").and_then(Value::as_str).unwrap_or("?") {
        "extrude" => extrude(doc, features, f, owner, body, normal, at),
        "box" | "cylinder" | "cone" | "sphere" | "torus" => {
            primitive(doc, &features[index..], owner, body.id, normal, at, shape)
        }
        "press-pull" => pressed(doc, f, index, owner, normal, at, shape),
        "revolve" => revolve(doc, f, owner, normal, at, shape),
        "hole" => hole(doc, f, owner, normal, at, shape),
        "fillet" => fillet(doc, f, owner, shape),
        kind => Err(format!("{kind} faces do not push yet")),
    }
}

/// The pushed face of a press-pull moves on with its distance, its walls do not.
fn pressed(
    doc: &Doc,
    f: &Value,
    index: usize,
    owner: &str,
    normal: Vec3,
    at: Vec3,
    shape: Shape,
) -> Result<Grip, String> {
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
    if let (Shape::Round { axis, radius, convex }, Some("nearest")) = (shape, face.get("by").and_then(Value::as_str)) {
        let (driver, start) = number(doc, owner, "distance", f.get("distance"))?;
        let first = radius as f64 - if convex { start } else { -start };
        let point = face.get("point").and_then(vec3).ok_or_else(|| format!("{owner} has no face"))?;
        let center = at - normal * if convex { radius } else { -radius };
        let from = point - center;
        let from = axis.map_or(from, |a| from - a * from.dot(a)).length() as f64;
        // A push of a disc raises a round wall about the point too, but that point sits on the axis.
        // The loose fit is for picks on the mesh, which cuts the corners of a round.
        if from < 1e-2 || (from - first).abs() > 0.02 + first.abs() * 0.02 {
            return Err(format!("this is not the round face {owner} resizes"));
        }
        let stop = Some(collapse(first as f32, convex));
        return Ok(Grip {
            feature: owner.into(),
            driver,
            start,
            rate: 1.0,
            shift: None,
            mirror: None,
            press_pull: Some(PressPull { feature: f.clone(), index, new: false, stop }),
            through: None,
            motion: Motion::Radial,
        });
    }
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
    let press_pull = Some(PressPull { feature: f.clone(), index, new: false, stop: None });
    let motion = Motion::Slide;
    Ok(Grip {
        feature: owner.into(),
        driver,
        start,
        rate: 1.0,
        shift: None,
        mirror: None,
        press_pull,
        through: None,
        motion,
    })
}

/// Only the far cap of an extrude pushes, or either cap of a symmetric one.
fn extrude(
    doc: &Doc,
    features: &[Value],
    f: &Value,
    owner: &str,
    body: Faces,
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
            let out = axis.map(|axis| if start < 0.0 { -axis } else { axis });
            // The plane kept in the sketch is where the face was drawn on, the far end is where the faces are now.
            let far = out.and_then(|out| Some(at.dot(out) < body.reach(owner, out)? - 0.01));
            out.is_some_and(|out| normal.dot(out) < 0.0)
                || far.unwrap_or_else(|| sketch.and_then(plane_def).is_some_and(near))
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
            let mut pp = press_pull(doc, body.id, normal, at)?;
            // An offset of the cap moves it no further than the boss is tall, a cut prism goes on into the body.
            if let Some(p) = pp.press_pull.as_mut() {
                p.feature["mode"] = json!("cut");
            }
            Some(Box::new(pp))
        }
        _ => None,
    };
    let motion = Motion::Slide;
    Ok(Grip { feature: owner.into(), driver, start, rate, shift: None, mirror, press_pull: None, through, motion })
}

/// A primitive centred on the origin. A flat face grows the size along its axis, and the move right after the
/// primitive shifts by half of it so the opposite face stays. A primitive with no move gets one for that, unless it
/// joins or cuts a body the move would take along. A round face grows its radius.
fn primitive(
    doc: &Doc,
    from: &[Value],
    owner: &str,
    body: &str,
    normal: Vec3,
    at: Vec3,
    shape: Shape,
) -> Result<Grip, String> {
    let f = &from[0];
    // A cut primitive's faces on the body face into it, so they move the other way.
    let operation = f.get("operation").and_then(Value::as_str).unwrap_or("new");
    let cut = match operation {
        "new" | "join" => false,
        "cut" => true,
        op => return Err(format!("faces of a {op} {} do not push yet", kind(f))),
    };
    let (normal, turn) = if cut { (-normal, -1.0) } else { (normal, 1.0) };
    let applies = |m: &Value| match m.get("bodies").and_then(Value::as_array) {
        None => true,
        Some(b) => b.iter().any(|b| b.as_str() == Some(body)),
    };
    let moves = || from[1..].iter().filter(|m| m.get("type").and_then(Value::as_str) == Some("move"));
    if moves().any(|m| applies(m) && rotates(doc, m)) {
        return Err(format!("{owner} is rotated by a move, a rotated primitive does not push yet"));
    }
    let placing = from.get(1).filter(|m| m.get("type").and_then(Value::as_str) == Some("move"));
    if shape != Shape::Flat {
        return round_side(doc, f, placing, owner, normal, at).map(|g| Grip { rate: g.rate * turn, ..g });
    }
    // After a join or cut the move belongs to the whole body.
    let placing = placing.filter(|_| operation == "new");
    let (k, axis) = [Vec3::X, Vec3::Y, Vec3::Z]
        .into_iter()
        .enumerate()
        .find(|(_, a)| normal.dot(*a).abs() >= ALIGNED)
        .ok_or("this face is not square to the axes, a rotated primitive does not push yet")?;
    let field = match (kind(f), k) {
        ("box", 0) => "length",
        ("box", 1) => "width",
        ("box", _) | ("cylinder" | "cone", 2) => "height",
        _ => return Err(format!("{owner} has no flat face facing this way")),
    };
    let (driver, start) = number(doc, owner, field, f.get(field))?;
    if start <= 0.0 {
        return Err(format!("{owner} has no {field}"));
    }
    let per_value = 0.5 * normal.dot(axis).signum() as f64;
    let offset = ["dx", "dy", "dz"][k];
    let shift = match placing {
        None if operation == "new" && still_named(doc, owner, body) => {
            let features = doc.get("features").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
            let index = features.iter().position(|f| id(f) == Some(owner)).map_or(features.len(), |i| i + 1);
            let move_id = crate::tools::next_id(doc);
            let feature = json!({
                "id": move_id, "type": "move", "bodies": [body],
                "dx": 0.0, "dy": 0.0, "dz": 0.0, "rx": 0.0, "ry": 0.0, "rz": 0.0,
            });
            let driver = Driver::Field { feature: move_id, field: offset.into() };
            Some(Shift { driver, start: 0.0, per_value, new: Some((index, feature)) })
        }
        None => None,
        Some(m) => {
            let only_this =
                m.get("bodies").and_then(Value::as_array).is_none_or(|b| b.len() == 1 && b[0].as_str() == Some(body));
            if !only_this {
                return Err(format!("the move after {owner} places other bodies too"));
            }
            let move_id = id(m).unwrap_or("?");
            let follows = driver.param().zip(bound(doc, move_id, offset)).and_then(|(name, (_, def))| {
                let expr = def.get("expr").and_then(Value::as_str)?;
                let at = |v: f64| fundacad_core::params::eval_expr(expr, &[(name, v)][..]).ok();
                let scale = match &driver {
                    Driver::Pinned { scale, .. } => *scale,
                    Driver::Free { target, .. } => free::slope(doc, target, name)?,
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
                    Some(Shift { driver, start, per_value, new: None })
                }
            }
        }
    };
    let (rate, mirror) = match (shift.is_some(), placing.is_some()) {
        (true, _) | (false, true) => (1.0, None),
        (false, false) => (2.0, Some(at - normal * (start as f32 * 0.5))),
    };
    let (rate, motion) = (rate * turn, Motion::Slide);
    Ok(Grip { feature: owner.into(), driver, start, rate, shift, mirror, press_pull: None, through: None, motion })
}

/// Whether `body` is what the step `owner` itself made. A face can sit on a copy or on a body its own was joined to,
/// and a move right after `owner` cannot name that one.
fn still_named(doc: &Doc, owner: &str, body: &str) -> bool {
    let ids = doc.get("bodyIds").and_then(Value::as_object).into_iter().flatten();
    let mut made = ids.filter(|(k, _)| fundacad_core::step_uses::maker(k) == Some(owner)).peekable();
    made.peek().is_none() || made.any(|(_, b)| b.as_str() == Some(body))
}

/// A cone's side grows the radius of the end nearer the pick, at the rate that keeps the picked point under the cursor.
fn round_side(
    doc: &Doc,
    f: &Value,
    placing: Option<&Value>,
    owner: &str,
    normal: Vec3,
    at: Vec3,
) -> Result<Grip, String> {
    let side = normal.dot(Vec3::Z).abs() < 1.0 - ALIGNED;
    let (field, rate) = match kind(f) {
        "sphere" => ("radius", 1.0),
        "torus" => ("minorRadius", 1.0),
        "cylinder" if side => ("radius", 1.0),
        "cone" => {
            let (_, h) = number(doc, owner, "height", f.get("height"))?;
            let (_, rb) = number(doc, owner, "bottomRadius", f.get("bottomRadius"))?;
            let (_, rt) = number(doc, owner, "topRadius", f.get("topRadius"))?;
            let dz = match placing {
                Some(m) => number(doc, id(m).unwrap_or("?"), "dz", m.get("dz").or(Some(&Value::from(0))))?.1,
                None => 0.0,
            };
            if h <= 0.0 {
                return Err(format!("{owner} has no height"));
            }
            let s = ((at.z as f64 - dz) / h + 0.5).clamp(0.0, 1.0);
            let cos = h / (h * h + (rb - rt).powi(2)).sqrt();
            match s < 0.5 {
                true => ("bottomRadius", 1.0 / ((1.0 - s) * cos)),
                false => ("topRadius", 1.0 / (s * cos)),
            }
        }
        _ => return Err(format!("this face of {owner} does not push yet")),
    };
    let (driver, start) = number(doc, owner, field, f.get(field))?;
    if start < 0.0 || (start == 0.0 && kind(f) != "cone") {
        return Err(format!("{owner} has no {field}"));
    }
    Ok(Grip {
        feature: owner.into(),
        driver,
        start,
        rate,
        shift: None,
        mirror: None,
        press_pull: None,
        through: None,
        motion: Motion::Radial,
    })
}

fn revolve(doc: &Doc, f: &Value, owner: &str, normal: Vec3, at: Vec3, shape: Shape) -> Result<Grip, String> {
    if shape != Shape::Flat {
        return Err("the round faces of a revolve follow its sketch, push an end".into());
    }
    let operation = f.get("operation").and_then(Value::as_str).unwrap_or("new");
    if operation != "new" && operation != "join" {
        return Err(format!("faces of a {operation} revolve do not push yet"));
    }
    if f.get("pitch").is_some_and(|p| !p.is_null() && p.as_f64() != Some(0.0)) {
        return Err("a helical revolve does not push yet".into());
    }
    let (origin, axis) = revolve_axis(f).ok_or("a revolve about a picked edge does not push yet")?;
    let (driver, start) = number(doc, owner, "angle", f.get("angle"))?;
    if start.abs() >= 360.0 || start == 0.0 {
        return Err(format!("{owner} turns a whole way round and has no end to push"));
    }
    let v = at - origin;
    let radial = v - axis * v.dot(axis);
    let r = radial.length();
    if r < 1e-3 {
        return Err("this point sits on the axis of the revolve".into());
    }
    let along = normal.dot(axis.cross(radial / r));
    if along.abs() < ALIGNED {
        return Err("only the ends of a revolve push, its other faces follow the sketch".into());
    }
    if (along as f64) * start < 0.0 {
        return Err("this end sits on the sketch, push the far end".into());
    }
    Ok(Grip {
        feature: owner.into(),
        driver,
        start,
        rate: start.signum() * 180.0 / (std::f64::consts::PI * r as f64),
        shift: None,
        mirror: None,
        press_pull: None,
        through: None,
        motion: Motion::Turn,
    })
}

fn revolve_axis(f: &Value) -> Option<(Vec3, Vec3)> {
    match f.get("axis")? {
        Value::String(s) => match s.as_str() {
            "X" => Some((Vec3::ZERO, Vec3::X)),
            "Y" => Some((Vec3::ZERO, Vec3::Y)),
            "Z" => Some((Vec3::ZERO, Vec3::Z)),
            _ => None,
        },
        line => Some((vec3(line.get("origin")?)?, vec3(line.get("dir")?)?.try_normalize()?)),
    }
}

fn vec3(v: &Value) -> Option<Vec3> {
    let a = v.as_array()?;
    let n = |i: usize| a.get(i).and_then(Value::as_f64).map(|x| x as f32);
    Some(Vec3::new(n(0)?, n(1)?, n(2)?))
}

fn hole(doc: &Doc, f: &Value, owner: &str, normal: Vec3, at: Vec3, shape: Shape) -> Result<Grip, String> {
    let ty = f.get("holeType").and_then(Value::as_str).filter(|t| !t.is_empty()).unwrap_or("simple");
    if ty == "insert" {
        return Err("an insert hole does not push yet".into());
    }
    let explicit = |field: &str| {
        let v = f.get(field).filter(|v| !v.is_null());
        match v {
            Some(v) => number(doc, owner, field, Some(v)),
            None => Err(format!("the {field} of {owner} comes from its size, set it in the Hole to drag it")),
        }
    };
    let (field, rate, motion) = match shape {
        Shape::Flat => {
            if f.get("extent").and_then(Value::as_str) == Some("through") {
                return Err(format!("{owner} goes through and has no floor"));
            }
            let mut floors = vec!["depth"];
            if ty == "counterbore" {
                floors.push("cbDepth");
            }
            let tops: Vec<Vec3> =
                f.get("points").and_then(Value::as_array).into_iter().flatten().filter_map(vec3).collect();
            let field = match tops.is_empty() {
                true if floors.len() == 1 => "depth",
                true => return Err(format!("the floors of {owner} cannot be told apart, edit it in the Hole")),
                false => {
                    let sits = |field: &str| {
                        let d = explicit(field).map(|(_, d)| d).unwrap_or(f64::NAN);
                        tops.iter().any(|p| (((*p - at).dot(normal)) as f64 - d).abs() <= 0.01 + d.abs() * 1e-3)
                    };
                    floors
                        .iter()
                        .copied()
                        .find(|f| sits(f))
                        .ok_or_else(|| format!("this face of {owner} does not push yet"))?
                }
            };
            (field, -1.0, Motion::Slide)
        }
        Shape::Round { axis: Some(_), radius, .. } => {
            let fields: &[&str] = if ty == "counterbore" { &["diameter", "cbDiameter"] } else { &["diameter"] };
            let want = 2.0 * radius as f64;
            let mut nearest: Option<(&str, f64)> = None;
            let mut unset = None;
            for field in fields {
                match explicit(field) {
                    Ok((_, d)) if (d - want).abs() <= d.abs() * 0.01 + 0.01 => {
                        if nearest.is_none_or(|(_, off)| (d - want).abs() < off) {
                            nearest = Some((field, (d - want).abs()));
                        }
                    }
                    Ok(_) => {}
                    Err(why) => unset = unset.or(Some(why)),
                }
            }
            let field = match (nearest, unset) {
                (Some((field, _)), _) => field,
                (None, Some(why)) => return Err(why),
                (None, None) => return Err(format!("this wall of {owner} does not sit at a diameter it sets")),
            };
            (field, -2.0, Motion::Radial)
        }
        _ => return Err(format!("this face of {owner} does not push yet, drag its wall or floor")),
    };
    let (driver, start) = explicit(field)?;
    if start <= 0.0 {
        return Err(format!("{owner} has no {field}"));
    }
    Ok(Grip {
        feature: owner.into(),
        driver,
        start,
        rate,
        shift: None,
        mirror: None,
        press_pull: None,
        through: None,
        motion,
    })
}

/// Taken as a quarter round on a square edge, the face's middle stays under the cursor.
fn fillet(doc: &Doc, f: &Value, owner: &str, shape: Shape) -> Result<Grip, String> {
    let convex = match shape {
        Shape::Flat => return Err("fillet faces do not push yet".into()),
        Shape::Round { convex, .. } | Shape::Curved { convex } => convex,
    };
    let (driver, start) = number(doc, owner, "radius", f.get("radius"))?;
    if start <= 0.0 {
        return Err(format!("{owner} has no radius"));
    }
    let rate = 1.0 / (std::f64::consts::SQRT_2 - 1.0);
    Ok(Grip {
        feature: owner.into(),
        driver,
        start,
        rate: if convex { -rate } else { rate },
        shift: None,
        mirror: None,
        press_pull: None,
        through: None,
        motion: Motion::Radial,
    })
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
        return bound_number(doc, model, def);
    }
    read_number(doc, feature, field, v)
}

fn bound_number(doc: &Doc, model: &str, def: &Value) -> Result<(Driver, f64), String> {
    let expr = def.get("expr").and_then(Value::as_str).unwrap_or_default();
    let defs = doc.get("paramDefs").and_then(Value::as_object);
    let value = |d: &Value| d.get("value").and_then(Value::as_f64).unwrap_or(0.0);
    if plain(expr) {
        return Ok((Driver::Param(model.into()), value(def)));
    }
    let pinned = pin::read(expr).and_then(|(name, scale)| {
        let d = defs?.get(name)?;
        plain(d.get("expr")?.as_str()?).then(|| (Driver::Pinned { name: name.into(), scale }, value(d) * scale))
    });
    if let Some(p) = pinned {
        return Ok(p);
    }
    free::driver(doc, model, expr).map(|d| (d, value(def)))
}

/// What drives the number `field` of a sketch's `list` ("entities" or "constraints") entry `item`, None when it is a
/// plain number no parameter writes.
pub fn sketch_driver(
    doc: &Doc,
    sketch: &str,
    list: &str,
    item: &str,
    field: &str,
    raw: Option<&Value>,
) -> Option<Result<(Driver, f64), String>> {
    let kind = if list == "entities" { "entity" } else { "constraint" };
    let bound = doc.get("paramDefs").and_then(Value::as_object).into_iter().flatten().find(|(_, d)| {
        let t = |k: &str| d.get("target").and_then(|t| t.get(k)).and_then(Value::as_str);
        t("kind") == Some(kind)
            && t("sketch") == Some(sketch)
            && t(kind) == Some(item)
            && (kind == "constraint" || t("field") == Some(field))
    });
    match bound {
        Some((model, def)) => Some(bound_number(doc, model, def)),
        None => raw.filter(|v| v.is_string()).map(|v| read_number(doc, item, field, Some(v))),
    }
}

fn read_number(doc: &Doc, feature: &str, field: &str, v: Option<&Value>) -> Result<(Driver, f64), String> {
    match v {
        Some(Value::Number(n)) => {
            let driver = Driver::Field { feature: feature.into(), field: field.into() };
            Ok((driver, n.as_f64().unwrap_or(0.0)))
        }
        Some(Value::String(name)) => {
            let expr = doc.get("paramDefs").and_then(|d| d.get(name)).and_then(|d| d.get("expr")?.as_str());
            let v = doc.get("parameters").and_then(|p| p.get(name)).and_then(Value::as_f64);
            let v = v.ok_or_else(|| format!("no parameter {name}"))?;
            match expr.filter(|e| !plain(e)) {
                Some(expr) => Ok((free::driver(doc, name, expr)?, v)),
                None => Ok((Driver::Param(name.clone()), v)),
            }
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
