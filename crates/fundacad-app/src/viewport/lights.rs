//! Scene lights and each body's render flags, kept in the document under `renderLights` and `bodyRender`. The tracer
//! takes the lights as lamps and the flags as ray masks, the Realtime look adds the lights to its studio light.

#[cfg(test)]
#[path = "lights_tests.rs"]
mod tests;

use fundacad_client::Doc;
use serde_json::{json, Map, Value};

use super::look;
use super::material::as_hex;

pub const LIGHTS_KEY: &str = "renderLights";
pub const FLAGS_KEY: &str = "bodyRender";
/// The irradiance in W/m² a new light gives the model, about the studio key light's.
const NEW_LIGHT_IRRADIANCE: f64 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Point,
    Spot,
    Area,
    Sun,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Point, Kind::Spot, Kind::Area, Kind::Sun];

    pub fn key(self) -> &'static str {
        match self {
            Kind::Point => "point",
            Kind::Spot => "spot",
            Kind::Area => "area",
            Kind::Sun => "sun",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.key() == s)
    }

    /// The catalog key of the light's name.
    pub fn name_key(self) -> &'static str {
        match self {
            Kind::Point => "light.point",
            Kind::Spot => "light.spot",
            Kind::Area => "light.area",
            Kind::Sun => "light.sun",
        }
    }

    /// Whether `power` is a strength in W/m² rather than watts.
    pub fn is_strength(self) -> bool {
        self == Kind::Sun
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Light {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// Millimetres.
    pub position: [f64; 3],
    /// Unit, the way it shines.
    pub direction: [f64; 3],
    /// The spot in mm it stays aimed at, None for the middle of the model.
    pub target: Option<[f64; 3]>,
    /// sRGB.
    pub color: u32,
    /// Watts, a sun's strength in W/m².
    pub power: f64,
    /// A point or spot light's radius in millimetres.
    pub radius: f64,
    /// A spot's full cone in degrees.
    pub spot_angle: f64,
    pub spot_blend: f64,
    /// An area light's width and height in millimetres.
    pub size: [f64; 2],
    /// A sun's angular diameter in degrees.
    pub angle: f64,
    pub visible: bool,
    /// Whether mirrors and glossy surfaces show it.
    pub in_reflections: bool,
}

impl Light {
    pub fn new(kind: Kind, id: &str, name: &str) -> Light {
        Light {
            id: id.into(),
            name: name.into(),
            kind,
            position: [0.0, 0.0, 100.0],
            direction: [0.0, 0.0, -1.0],
            target: None,
            color: 0xffffff,
            power: if kind.is_strength() { NEW_LIGHT_IRRADIANCE } else { 10.0 },
            radius: if kind == Kind::Area || kind == Kind::Sun { 0.0 } else { 5.0 },
            spot_angle: 45.0,
            spot_blend: 0.15,
            size: [100.0, 100.0],
            angle: 0.53,
            visible: true,
            in_reflections: true,
        }
    }

    /// A new light above and in front of a model at `centre` that reaches `radius` mm, aimed at it and as bright on
    /// it as the studio key light.
    pub fn placed(kind: Kind, id: &str, name: &str, centre: [f64; 3], radius: f64) -> Light {
        let mut l = Light::new(kind, id, name);
        let r = radius.max(10.0);
        let from = normalize([0.6, -0.8, 1.2]);
        let dist = 3.0 * r;
        l.position = [0, 1, 2].map(|k| centre[k] + from[k] * dist);
        l.direction = from.map(|x| -x);
        l.size = [r, r];
        l.radius = (r * 0.05).max(1.0);
        let d_m = dist * 0.001;
        l.power = match kind {
            Kind::Point | Kind::Spot => NEW_LIGHT_IRRADIANCE * 4.0 * std::f64::consts::PI * d_m * d_m,
            Kind::Area => NEW_LIGHT_IRRADIANCE * std::f64::consts::PI * d_m * d_m,
            Kind::Sun => NEW_LIGHT_IRRADIANCE,
        };
        l.power = (l.power * 1000.0).round() / 1000.0;
        l
    }

    /// Whether it shines one way, so that it can aim at something.
    pub fn aims(&self) -> bool {
        self.kind != Kind::Point
    }

    /// Turned toward `at`, as it was when it stands there itself.
    fn turned_to(mut self, at: [f64; 3]) -> Light {
        let to = [0, 1, 2].map(|k| at[k] - self.position[k]);
        if self.aims() && to.iter().map(|v| v * v).sum::<f64>() > 1e-12 {
            self.direction = normalize(to);
        }
        self
    }

    /// At `position`, still aimed at its spot, or at the model's middle at `centre` while it has none.
    pub fn moved(&self, position: [f64; 3], centre: [f64; 3]) -> Light {
        Light { position, ..self.clone() }.turned_to(self.target.unwrap_or(centre))
    }

    /// Aimed at the spot `target`, or at the model's middle at `centre` with None.
    pub fn aimed(&self, target: Option<[f64; 3]>, centre: [f64; 3]) -> Light {
        Light { target, ..self.clone() }.turned_to(target.unwrap_or(centre))
    }

    /// The spot it shines at now, as far off as `centre` is.
    pub fn aims_at(&self, centre: [f64; 3]) -> [f64; 3] {
        let far = (0..3).map(|k| (centre[k] - self.position[k]).powi(2)).sum::<f64>().sqrt().max(1.0);
        [0, 1, 2].map(|k| ((self.position[k] + self.direction[k] * far) * 1e3).round() / 1e3 + 0.0)
    }

    /// Drops a target the light does not look at, which a version that knows no targets leaves when it turns one.
    fn checked(mut self) -> Light {
        let Some(at) = self.target else { return self };
        let look = self.clone().turned_to(at).direction;
        let along: f64 = (0..3).map(|k| look[k] * self.direction[k]).sum();
        if along < 0.5f64.to_radians().cos() {
            self.target = None;
        }
        self
    }

    pub fn to_json(&self) -> Value {
        let mut out = json!({
            "id": self.id,
            "name": self.name,
            "kind": self.kind.key(),
            "position": self.position,
            "direction": self.direction,
            "color": format!("#{:06x}", self.color & 0xffffff),
            "power": self.power,
            "radius": self.radius,
            "spotAngle": self.spot_angle,
            "spotBlend": self.spot_blend,
            "size": self.size,
            "angle": self.angle,
            "visible": self.visible,
            "reflections": self.in_reflections,
        });
        if let Some(at) = self.target {
            out["target"] = json!(at);
        }
        out
    }

    pub fn from_json(v: &Value) -> Option<Light> {
        let m = v.as_object()?;
        let id = m.get("id")?.as_str()?;
        let kind = m.get("kind").and_then(Value::as_str).and_then(Kind::parse).unwrap_or(Kind::Point);
        let d = Light::new(kind, id, "");
        let num = |k: &str, dflt: f64| m.get(k).and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(dflt);
        let vec3 = |k: &str, dflt: [f64; 3]| {
            let a = m.get(k).and_then(Value::as_array);
            let v: Vec<f64> = a.into_iter().flatten().filter_map(Value::as_f64).collect();
            if v.len() == 3 && v.iter().all(|x| x.is_finite()) {
                [v[0], v[1], v[2]]
            } else {
                dflt
            }
        };
        let size = m.get("size").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_f64).collect());
        let size: Vec<f64> = size.unwrap_or_default();
        let dir = vec3("direction", d.direction);
        let at = vec3("target", [f64::NAN; 3]);
        let light = Light {
            target: at[0].is_finite().then_some(at),
            name: m.get("name").and_then(Value::as_str).unwrap_or_default().into(),
            kind,
            position: vec3("position", d.position),
            direction: if dir.iter().any(|x| *x != 0.0) { normalize(dir) } else { d.direction },
            color: m.get("color").and_then(as_hex).unwrap_or(d.color),
            power: num("power", d.power).max(0.0),
            radius: num("radius", d.radius).max(0.0),
            spot_angle: num("spotAngle", d.spot_angle).clamp(1.0, 180.0),
            spot_blend: num("spotBlend", d.spot_blend).clamp(0.0, 1.0),
            size: if size.len() == 2 { [size[0].max(0.01), size[1].max(0.01)] } else { d.size },
            angle: num("angle", d.angle).clamp(0.0, 180.0),
            visible: m.get("visible").and_then(Value::as_bool).unwrap_or(true),
            in_reflections: m.get("reflections").and_then(Value::as_bool).unwrap_or(true),
            ..d
        };
        Some(light.checked())
    }

    /// The tracer's lamp for this light.
    pub fn lamp(&self) -> fundacad_tracer::Lamp {
        let [r, g, b, _] = look::linear(self.color, 1.0);
        let f = |v: [f64; 3]| v.map(|x| x as f32);
        let dir = self.direction;
        // Any axis square to the direction, so a rect keeps its edges level when it can.
        let up = if dir[2].abs() < 0.99 { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] };
        let tangent = normalize(cross(up, dir));
        fundacad_tracer::Lamp {
            kind: match self.kind {
                Kind::Point => fundacad_tracer::LampKind::Point,
                Kind::Spot => fundacad_tracer::LampKind::Spot,
                Kind::Area => fundacad_tracer::LampKind::Area,
                Kind::Sun => fundacad_tracer::LampKind::Sun,
            },
            position: f(self.position),
            direction: f(dir),
            tangent: f(tangent),
            color: [r, g, b],
            power: self.power as f32,
            radius: self.radius as f32,
            spot_angle: self.spot_angle as f32,
            spot_blend: self.spot_blend as f32,
            size: [self.size[0] as f32, self.size[1] as f32],
            angle: self.angle as f32,
            no_reflection: !self.in_reflections,
        }
    }
}

pub fn normalize(v: [f64; 3]) -> [f64; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l > 0.0 {
        v.map(|x| x / l)
    } else {
        [0.0, 0.0, -1.0]
    }
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// The document's lights in order, an entry that is not a light left out.
pub fn lights(doc: Option<&Doc>) -> Vec<Light> {
    let list = doc.and_then(|d| d.get(LIGHTS_KEY)).and_then(Value::as_array);
    list.into_iter().flatten().filter_map(Light::from_json).collect()
}

/// The visible lights as the tracer takes them.
pub fn lamps(doc: Option<&Doc>) -> fundacad_tracer::Lamps {
    let v: Vec<_> = lights(doc).iter().filter(|l| l.visible).map(Light::lamp).collect();
    fundacad_tracer::Lamps::new(&v)
}

/// An id no light has yet.
pub fn fresh_id(doc: Option<&Doc>) -> String {
    let have = lights(doc);
    (1..).map(|n| format!("light{n}")).find(|id| !have.iter().any(|l| &l.id == id)).expect("unbounded")
}

/// Writes `light` over the one with its id, or adds it at the end.
pub fn put(doc: &mut Doc, light: &Light) {
    if !doc.get(LIGHTS_KEY).is_some_and(Value::is_array) {
        doc.insert(LIGHTS_KEY.into(), Value::Array(vec![]));
    }
    let list = doc.get_mut(LIGHTS_KEY).and_then(Value::as_array_mut).expect("just written");
    let at = list.iter().position(|v| v.get("id").and_then(Value::as_str) == Some(light.id.as_str()));
    let Value::Object(fresh) = light.to_json() else { unreachable!("a light is an object") };
    match at.map(|i| &mut list[i]) {
        // Keys this build does not know, written by a newer one, stay.
        Some(Value::Object(old)) => {
            old.shift_remove("target");
            old.extend(fresh);
        }
        Some(slot) => *slot = Value::Object(fresh),
        None => list.push(Value::Object(fresh)),
    }
}

/// Shows or hides the light `id`.
pub fn set_visible(doc: &mut Doc, id: &str, visible: bool) {
    if let Some(mut l) = lights(Some(&*doc)).into_iter().find(|l| l.id == id) {
        l.visible = visible;
        put(doc, &l);
    }
}

pub fn remove(doc: &mut Doc, id: &str) {
    if let Some(list) = doc.get_mut(LIGHTS_KEY).and_then(Value::as_array_mut) {
        list.retain(|v| v.get("id").and_then(Value::as_str) != Some(id));
        if list.is_empty() {
            doc.remove(LIGHTS_KEY);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flag {
    CastShadow,
    ReceiveShadow,
    Camera,
    Holdout,
}

impl Flag {
    pub const ALL: [Flag; 4] = [Flag::CastShadow, Flag::ReceiveShadow, Flag::Camera, Flag::Holdout];

    pub fn key(self) -> &'static str {
        match self {
            Flag::CastShadow => "castShadow",
            Flag::ReceiveShadow => "receiveShadow",
            Flag::Camera => "camera",
            Flag::Holdout => "holdout",
        }
    }

    pub fn default_on(self) -> bool {
        self != Flag::Holdout
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flags {
    pub cast_shadow: bool,
    pub receive_shadow: bool,
    pub camera: bool,
    pub holdout: bool,
}

impl Default for Flags {
    fn default() -> Self {
        Flags { cast_shadow: true, receive_shadow: true, camera: true, holdout: false }
    }
}

impl Flags {
    pub fn get(self, f: Flag) -> bool {
        match f {
            Flag::CastShadow => self.cast_shadow,
            Flag::ReceiveShadow => self.receive_shadow,
            Flag::Camera => self.camera,
            Flag::Holdout => self.holdout,
        }
    }
}

pub fn flags_of(doc: Option<&Doc>, body: &str) -> Flags {
    let m = doc.and_then(|d| d.get(FLAGS_KEY)).and_then(|m| m.get(body)).and_then(Value::as_object);
    let read = |f: Flag| m.and_then(|m| m.get(f.key())).and_then(Value::as_bool).unwrap_or(f.default_on());
    Flags {
        cast_shadow: read(Flag::CastShadow),
        receive_shadow: read(Flag::ReceiveShadow),
        camera: read(Flag::Camera),
        holdout: read(Flag::Holdout),
    }
}

/// Sets `flag` on `bodies`; a flag back at its default leaves the document.
pub fn set_flag(doc: &mut Doc, bodies: &[String], flag: Flag, on: bool) {
    if !doc.get(FLAGS_KEY).is_some_and(Value::is_object) {
        doc.insert(FLAGS_KEY.into(), Value::Object(Map::new()));
    }
    let map = doc.get_mut(FLAGS_KEY).and_then(Value::as_object_mut).expect("just written");
    for b in bodies {
        let entry = map.entry(b.clone()).or_insert_with(|| Value::Object(Map::new()));
        if !entry.is_object() {
            *entry = Value::Object(Map::new());
        }
        let e = entry.as_object_mut().expect("just written");
        if on == flag.default_on() {
            e.remove(flag.key());
        } else {
            e.insert(flag.key().into(), Value::Bool(on));
        }
        if e.is_empty() {
            map.remove(b);
        }
    }
    if map.is_empty() {
        doc.remove(FLAGS_KEY);
    }
}
