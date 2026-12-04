//! What one view event does to the running node body, as the app's node tool reads the same press, drag and release.

use std::collections::HashMap;

use glam::{DVec3, Mat4, Vec2, Vec3};
use serde_json::{json, Map, Value};

use crate::form;
use crate::session::{self, Click, Drag, Grab, Session};

const DOT_PX: f64 = 6.;

/// The view's camera as a view event gives it.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    clip: Mat4,
    size: Vec2,
    eye: Vec3,
    target: Vec3,
}

fn nums(v: &Value, n: usize) -> Option<Vec<f32>> {
    let a = v.as_array().filter(|a| a.len() == n)?;
    a.iter().map(|x| x.as_f64().map(|x| x as f32)).collect()
}

fn vec3(v: &Value) -> Option<Vec3> {
    nums(v, 3).map(|n| Vec3::new(n[0], n[1], n[2]))
}

impl Camera {
    pub fn read(v: &Value) -> Option<Camera> {
        let clip = Mat4::from_cols_slice(&nums(v.get("clip")?, 16)?);
        let size = nums(v.get("size")?, 2)?;
        Some(Camera {
            clip,
            size: Vec2::new(size[0], size[1]),
            eye: vec3(v.get("eye")?)?,
            target: vec3(v.get("target")?)?,
        })
    }

    /// Where `p` lands in the view's pixels.
    pub fn screen(&self, p: Vec3) -> Option<Vec2> {
        let c = self.clip * p.extend(1.);
        (c.w > 1e-6).then(|| Vec2::new((c.x / c.w + 1.) * 0.5 * self.size.x, (1. - c.y / c.w) * 0.5 * self.size.y))
    }

    pub fn look(&self) -> DVec3 {
        (self.target - self.eye).normalize_or_zero().as_dvec3()
    }

    /// World length of one pixel at the depth of `p`.
    pub fn world_per_px_at(&self, p: Vec3) -> f32 {
        let right = self.clip.row(0).truncate().normalize_or_zero();
        match (self.screen(p), self.screen(p + right)) {
            (Some(a), Some(b)) if a.distance(b) > 1e-6 => 1. / a.distance(b),
            _ => 1.,
        }
    }
}

enum Moving {
    /// In the plane through the node facing the view, kept at the grab's offset.
    Plane { id: String, normal: DVec3, offset: DVec3, through: DVec3 },
}

/// What the plugin answers one view event with.
#[derive(Debug, Default)]
pub struct Answer {
    pub claim: bool,
    pub edit: Option<Map<String, Value>>,
    pub overlay: Option<String>,
}

#[derive(Default)]
pub struct Tool {
    feature: Option<String>,
    pub session: Session,
    moving: Option<Moving>,
    pressed_ray: Option<(DVec3, DVec3)>,
}

fn ray(v: &Value) -> Option<(DVec3, DVec3)> {
    Some((vec3(v.get("origin")?)?.as_dvec3(), vec3(v.get("direction")?)?.as_dvec3()))
}

fn resolved(n: &Value) -> Value {
    form::resolve_node(n, &HashMap::new())
}

fn dots(cam: &Camera, f: &Map<String, Value>) -> Vec<(String, Vec2)> {
    form::nodes(f)
        .iter()
        .filter_map(|n| Some((form::id_of(n)?.to_owned(), cam.screen(form::centre(&resolved(n)).as_vec3())?)))
        .collect()
}

impl Tool {
    pub fn on_view(&mut self, value: &str) -> Answer {
        let Ok(v) = serde_json::from_str::<Value>(value) else { return Answer::default() };
        let (Some(fid), Some(f), Some(cam)) =
            (v["feature"]["id"].as_str(), v["feature"]["values"].as_object(), Camera::read(&v["camera"]))
        else {
            return Answer::default();
        };
        if self.feature.as_deref() != Some(fid) {
            *self = Tool { feature: Some(fid.to_owned()), ..Tool::default() };
        }
        let mut f = f.clone();
        let at = nums(&v["at"], 2).map_or(Vec2::ZERO, |a| Vec2::new(a[0], a[1]));
        let here = ray(&v["ray"]);
        let mut out = Answer::default();
        match v["phase"].as_str() {
            Some("down") => {
                let node = session::node_at(&dots(&cam, &f), at);
                let (shift, alt) = (v["shift"].as_bool() == Some(true), v["alt"].as_bool() == Some(true));
                self.session.press(at, node, None, shift, alt);
                self.pressed_ray = here;
                out.claim = true;
            }
            Some("drag") => match self.session.moved(at) {
                Some(Drag::Begin(g)) => {
                    self.begin(g, &cam, &mut f, &mut out);
                    self.drag_to(here, &mut f, &mut out);
                }
                Some(Drag::To(_)) => self.drag_to(here, &mut f, &mut out),
                None => {}
            },
            Some("up") => {
                self.moving = None;
                if let Some(c) = self.session.release() {
                    let hit = vec3(&v["hit"]["point"]).map(|p| p.as_dvec3());
                    self.click(c, hit, here, &cam, &mut f, &mut out);
                }
            }
            _ => {}
        }
        out.overlay = Some(overlay(&f, self.session.selected.as_deref()));
        out
    }

    fn begin(&mut self, grab: Grab, cam: &Camera, f: &mut Map<String, Value>, out: &mut Answer) {
        let Some((o, d)) = self.pressed_ray else { return };
        let id = match grab {
            Grab::Node(id) => id,
            Grab::Pull(src) => {
                let Some(c) = form::node(f, &src).map(form::centre) else { return };
                let id = form::add_node(f, c, Some(&src), 5., Some(&src));
                out.edit = Some(f.clone());
                id
            }
            _ => return,
        };
        let Some(n) = form::node(f, &id).map(resolved) else { return };
        let c = form::centre(&n);
        self.session.selected = Some(id.clone());
        let normal = cam.look();
        let grabbed = session::plane_hit(o, d, normal, c).unwrap_or(c);
        self.moving = Some(Moving::Plane { id, normal, offset: c - grabbed, through: c });
    }

    fn drag_to(&mut self, here: Option<(DVec3, DVec3)>, f: &mut Map<String, Value>, out: &mut Answer) {
        let (Some((o, d)), Some(Moving::Plane { id, normal, offset, through })) = (here, &self.moving) else { return };
        let Some(hit) = session::plane_hit(o, d, *normal, *through) else { return };
        let Some(n) = form::node(f, id).cloned() else { return };
        form::move_node(f, id, hit + *offset, &|k| n.get(k).is_some_and(Value::is_string));
        out.edit = Some(f.clone());
    }

    fn click(
        &mut self,
        click: Click,
        hit: Option<DVec3>,
        here: Option<(DVec3, DVec3)>,
        cam: &Camera,
        f: &mut Map<String, Value>,
        out: &mut Answer,
    ) {
        let picked = match click {
            Click::Select(id) => id,
            Click::Link(from, to) => {
                form::link_nodes(f, &from, &to);
                out.edit = Some(f.clone());
                to
            }
            Click::Place { like, from } => {
                let picked = like.as_deref().and_then(|l| form::node(f, l)).map(form::centre);
                let Some(p) = hit.or_else(|| place_point(cam, here?, picked)) else { return };
                let size = form::round_size(f64::from(cam.world_per_px_at(p.as_vec3())) * 30.);
                let id = form::add_node(f, p, like.as_deref(), size, from.as_deref());
                out.edit = Some(f.clone());
                id
            }
        };
        self.session.selected = Some(picked);
    }
}

fn place_point(cam: &Camera, (o, d): (DVec3, DVec3), picked: Option<DVec3>) -> Option<DVec3> {
    let (view, target) = (cam.look(), cam.target.as_dvec3());
    let (normal, through) = session::place_plane(view, picked, target);
    session::plane_hit(o, d, normal, through).or_else(|| session::plane_hit(o, d, view, target))
}

/// The nodes, their chains and the box about them, the picked node lit.
pub fn overlay(f: &Map<String, Value>, selected: Option<&str>) -> String {
    let p = |c: DVec3| json!([c.x, c.y, c.z]);
    let nodes: Vec<Value> = form::nodes(f).iter().map(resolved).collect();
    let mut lines = Vec::new();
    if let Some((lo, hi)) = form::nodes_box(&nodes) {
        let corner = |i: usize| DVec3::new([lo.x, hi.x][i & 1], [lo.y, hi.y][i >> 1 & 1], [lo.z, hi.z][i >> 2 & 1]);
        for (a, b) in [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)] {
            lines.push(json!({"points": [p(corner(a)), p(corner(b))], "dashed": true, "tone": "dim"}));
        }
    }
    for chain in form::chains(f) {
        let pts: Vec<Value> = chain
            .iter()
            .filter_map(|id| nodes.iter().find(|n| form::id_of(n) == Some(id.as_str())))
            .map(|n| p(form::centre(n)))
            .collect();
        if pts.len() >= 2 {
            lines.push(json!({"points": pts, "dashed": false, "tone": "normal"}));
        }
    }
    let points: Vec<Value> = nodes
        .iter()
        .map(|n| {
            let lit = form::id_of(n).is_some() && form::id_of(n) == selected;
            json!({"at": p(form::centre(n)), "radius": DOT_PX, "tone": if lit { "accent" } else { "normal" }})
        })
        .collect();
    json!({"points": points, "lines": lines, "labels": []}).to_string()
}
