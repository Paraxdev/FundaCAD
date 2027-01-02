//! Placing a screw boss's posts by hand: a click on the floor adds one, a drag moves it, a click on it removes it.

use std::collections::HashMap;

use serde_json::{json, Map, Value};

pub const TYPE: &str = "screwBoss";
const REACH_PX: f64 = 12.0;
const DRAG_PX: f64 = 4.0;
const DOT_PX: f64 = 5.0;
const STEP: f64 = 0.5;
/// How far a hit may lie off the floor's plane, the view's numbers being single precision.
const OFF_PLANE: f64 = 0.01;

type V = [f64; 3];

fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn along(a: V, d: V, s: f64) -> V {
    [a[0] + d[0] * s, a[1] + d[1] * s, a[2] + d[2] * s]
}

fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(a: V) -> Option<V> {
    let l = dot(a, a).sqrt();
    (l > 1e-9).then(|| a.map(|x| x / l))
}

fn vec3(v: &Value) -> Option<V> {
    let a = v.as_array().filter(|a| a.len() == 3)?;
    Some([a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?])
}

fn pair(v: &Value) -> Option<[f64; 2]> {
    let a = v.as_array().filter(|a| a.len() == 2)?;
    Some([a[0].as_f64()?, a[1].as_f64()?])
}

/// The floor with the axes the geometry counts a post's place along.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Floor {
    o: V,
    x: V,
    y: V,
    n: V,
}

impl Floor {
    pub fn new(on: V, n: V) -> Option<Floor> {
        let n = unit(n)?;
        // `perp_frame` of the geometry, which reads the places along the same axes.
        let mut x = along([1.0, 0.0, 0.0], n, -n[0]);
        if dot(x, x).sqrt() < 1e-6 {
            x = along([0.0, 1.0, 0.0], n, -n[1]);
        }
        let x = unit(x)?;
        Some(Floor { o: n.map(|c| c * dot(on, n)), x, y: cross(n, x), n })
    }

    pub fn at(&self, p: [f64; 2]) -> V {
        along(along(self.o, self.x, p[0]), self.y, p[1])
    }

    fn off(&self, p: V) -> f64 {
        (dot(p, self.n) - dot(self.o, self.n)).abs()
    }

    /// Where a line of sight meets the floor, on its half millimeter grid.
    fn under(&self, origin: V, dir: V) -> Option<[f64; 2]> {
        let d = dot(dir, self.n);
        if d.abs() < 1e-9 {
            return None;
        }
        let t = (dot(self.o, self.n) - dot(origin, self.n)) / d;
        let p = along(along(origin, dir, t), self.o, -1.0);
        (t >= 0.0).then(|| [dot(p, self.x), dot(p, self.y)].map(|c| (c / STEP).round() * STEP + 0.0))
    }
}

struct Camera {
    clip: Vec<f64>,
    size: [f64; 2],
}

impl Camera {
    fn read(v: &Value) -> Option<Camera> {
        let clip: Vec<f64> = v["clip"].as_array()?.iter().filter_map(Value::as_f64).collect();
        (clip.len() == 16).then_some(Camera { clip, size: pair(&v["size"])? })
    }

    fn screen(&self, p: V) -> Option<[f64; 2]> {
        let row = |r: usize| (0..3).map(|c| self.clip[c * 4 + r] * p[c]).sum::<f64>() + self.clip[12 + r];
        let w = row(3);
        (w > 1e-6).then(|| [(row(0) / w + 1.0) / 2.0 * self.size[0], (1.0 - row(1) / w) / 2.0 * self.size[1]])
    }
}

fn apart(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

struct Press {
    at: [f64; 2],
    /// The post under it.
    post: Option<String>,
    /// It landed on the floor itself.
    on_floor: bool,
    moved: bool,
}

#[derive(Debug, Default, PartialEq)]
pub struct Answer {
    pub claim: bool,
    pub edit: Option<Map<String, Value>>,
    pub overlay: Option<String>,
}

#[derive(Default)]
pub struct Posts {
    /// The first picked face with the floor its plane was read as from the view.
    floor: Option<(Value, Floor)>,
    params: HashMap<String, f64>,
    press: Option<Press>,
}

fn list(f: &Map<String, Value>) -> Vec<Value> {
    f.get("points").and_then(Value::as_array).cloned().unwrap_or_default()
}

fn next_key(points: &[Value]) -> String {
    let used = points.iter().filter_map(|p| p["key"].as_str()?.strip_prefix('p')?.parse::<u32>().ok()).max();
    format!("p{}", used.unwrap_or(0) + 1)
}

impl Posts {
    pub fn on_view(&mut self, value: &str) -> Answer {
        let Ok(v) = serde_json::from_str::<Value>(value) else { return Answer::default() };
        let phase = v["phase"].as_str().unwrap_or_default();
        if phase == "end" || phase == "start" {
            *self = Posts::default();
        }
        if let Some(p) = v["params"].as_object() {
            self.params = p.iter().filter_map(|(k, x)| Some((k.clone(), x.as_f64()?))).collect();
        }
        let (Some(f), Some(cam)) = (v["feature"]["values"].as_object(), Camera::read(&v["camera"])) else {
            return Answer::default();
        };
        let mut out = Answer::default();
        let face = match f.get("faces") {
            Some(Value::Array(a)) => a.first().cloned(),
            other => other.cloned(),
        };
        let face = face.filter(|_| f.get("place").and_then(Value::as_str) == Some("points"));
        let Some((face, on)) = face.and_then(|s| vec3(&s["point"]).map(|p| (s, p))) else {
            self.press = None;
            out.overlay = Some("{}".into());
            return out;
        };
        let here = v["hit"]["body"].as_str().is_some_and(|b| face["body"].as_str() == Some(b));
        if self.floor.as_ref().is_some_and(|(s, _)| *s != face) {
            self.floor = None;
        }
        if self.floor.is_none() && here {
            let found = vec3(&v["hit"]["normal"]).and_then(|n| Floor::new(on, n));
            let level = |l: &Floor| vec3(&v["hit"]["point"]).is_some_and(|p| l.off(p) < OFF_PLANE);
            self.floor = found.filter(level).map(|l| (face, l));
        }
        let Some((_, floor)) = self.floor.clone() else { return out };

        let on_floor = here && vec3(&v["hit"]["point"]).is_some_and(|p| floor.off(p) < OFF_PLANE);
        let mut points = list(f);
        let at = pair(&v["at"]).unwrap_or_default();
        let aim = vec3(&v["ray"]["origin"]).zip(vec3(&v["ray"]["direction"])).and_then(|(o, d)| floor.under(o, d));
        match phase {
            "down" => {
                let post = points
                    .iter()
                    .filter_map(|p| Some((p["key"].as_str()?, apart(cam.screen(floor.at(self.spot(p)?))?, at))))
                    .filter(|(_, d)| *d <= REACH_PX)
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(k, _)| k.to_owned());
                out.claim = post.is_some() || here;
                self.press = out.claim.then_some(Press { at, post, on_floor, moved: false });
            }
            "drag" => {
                if let Some(p) = &mut self.press {
                    p.moved |= apart(p.at, at) > DRAG_PX;
                    if let (true, Some(key), Some([x, y])) = (p.moved, &p.post, aim) {
                        for q in points.iter_mut().filter(|q| q["key"].as_str() == Some(key.as_str())) {
                            // A coordinate a parameter drives stays the parameter's.
                            for (c, to) in [("x", x), ("y", y)] {
                                if !q[c].is_string() && q[c].as_f64() != Some(to) {
                                    q[c] = json!(to);
                                    out.edit = Some(Map::new());
                                }
                            }
                        }
                    }
                }
            }
            "up" => match self.press.take() {
                Some(Press { moved: false, post: Some(key), .. }) => {
                    points.retain(|q| q["key"].as_str() != Some(key.as_str()));
                    out.edit = Some(Map::new());
                }
                Some(Press { moved: false, post: None, on_floor: true, .. }) => {
                    if let Some([x, y]) = aim {
                        points.push(json!({"key": next_key(&points), "x": x, "y": y}));
                        out.edit = Some(Map::new());
                    }
                }
                _ => {}
            },
            _ => {}
        }
        out.overlay = Some(self.overlay(&floor, &points));
        if let Some(e) = &mut out.edit {
            *e = f.clone();
            e.insert("points".into(), Value::Array(points));
        }
        out
    }

    fn spot(&self, p: &Value) -> Option<[f64; 2]> {
        let read = |v: &Value| match v {
            Value::Null => Some(0.0),
            Value::String(name) => self.params.get(name).copied(),
            x => x.as_f64(),
        };
        Some([read(&p["x"])?, read(&p["y"])?])
    }

    fn overlay(&self, floor: &Floor, points: &[Value]) -> String {
        let held = self.press.as_ref().and_then(|p| p.post.as_deref());
        let dots: Vec<Value> = points
            .iter()
            .filter_map(|p| {
                let tone = if held.is_some() && p["key"].as_str() == held { "accent" } else { "normal" };
                Some(json!({"at": floor.at(self.spot(p)?), "radius": DOT_PX, "tone": tone}))
            })
            .take(512)
            .collect();
        json!({ "points": dots }).to_string()
    }
}
