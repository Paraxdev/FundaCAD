//! What one view event does to the running node body, as the app's node tool reads the same press, drag and release.

use std::collections::HashMap;

use glam::{DVec3, Mat4, Vec2, Vec3};
use serde_json::{json, Map, Value};

use crate::form;
use crate::session::{self, Click, Drag, Grab, Handle, Session};

const DOT_PX: f64 = 6.;
const ARROW_PX: f32 = 56.;
const ARROW_HIT_PX: f32 = 6.;
const RING_PX: f32 = 40.;
const RING_HIT_PX: f32 = 5.;
const CUBE_PX: f32 = ARROW_PX + 14.;
const CUBE_HALF_PX: f64 = 4.5;
const CUBE_HIT_PX: f32 = 8.;
const AXIS_TONES: [&str; 3] = ["x", "y", "z"];
/// The panel listing the nodes and chains while the tool runs.
pub const PANEL: &str = "nodes";
pub const COMMAND: &str = "node-body";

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

    fn orthographic(&self) -> bool {
        self.clip.row(3).truncate().length() < 1e-6
    }

    /// The line of sight through `c`.
    pub fn sight(&self, c: DVec3) -> DVec3 {
        if self.orthographic() {
            return self.look();
        }
        (c - self.eye.as_dvec3()).normalize_or(self.look())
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
    Plane {
        id: String,
        normal: DVec3,
        offset: DVec3,
        through: DVec3,
    },
    Axis {
        id: String,
        dir: DVec3,
        from: DVec3,
        t0: f64,
    },
    Turn {
        id: String,
        start: Value,
        axes: [DVec3; 3],
        centre: DVec3,
        axis: usize,
        last: f64,
        total: f64,
    },
    /// `start` as written, `at` with its driven fields resolved.
    Stretch {
        id: String,
        start: Value,
        at: Value,
        axis: usize,
        t0: f64,
    },
}

/// The last handle dragged on the picked node, what its popup's values count from.
struct Last {
    node: String,
    handle: Handle,
    /// The node as written when the drag began, or when the last typed value went in.
    start: Value,
    /// The ring's turn since `start`, in degrees.
    turned: f64,
}

/// What the plugin answers one event with.
#[derive(Debug, Default)]
pub struct Answer {
    pub claim: bool,
    pub edit: Option<Map<String, Value>>,
    pub overlay: Option<String>,
    /// The value popup, None inside to close it.
    pub popup: Option<Option<String>>,
    /// Open or close the panel.
    pub panel: Option<bool>,
    /// The panel shows something else now.
    pub invalidate: bool,
}

#[derive(Default)]
pub struct Tool {
    feature: Option<String>,
    pub session: Session,
    moving: Option<Moving>,
    pressed_ray: Option<(DVec3, DVec3)>,
    last: Option<Last>,
    params: HashMap<String, f64>,
    camera: Option<Camera>,
    /// The running feature's values as last seen, what the panel lists.
    values: Map<String, Value>,
    chain: Option<usize>,
    /// The geometry's error for the running body, in its own words.
    issue: Option<String>,
}

fn ray(v: &Value) -> Option<(DVec3, DVec3)> {
    Some((vec3(v.get("origin")?)?.as_dvec3(), vec3(v.get("direction")?)?.as_dvec3()))
}

fn params(v: &Value) -> HashMap<String, f64> {
    let Some(o) = v.as_object() else { return HashMap::new() };
    o.iter().filter_map(|(k, x)| Some((k.clone(), x.as_f64()?))).collect()
}

fn dots(cam: &Camera, f: &Map<String, Value>, p: &HashMap<String, f64>) -> Vec<(String, Vec2)> {
    form::nodes(f)
        .iter()
        .filter_map(|n| {
            Some((form::id_of(n)?.to_owned(), cam.screen(form::centre(&form::resolve_node(n, p)).as_vec3())?))
        })
        .collect()
}

/// gizmoMoveStep: a tenth of the grid cell drawn at this zoom, a tenth of that with Shift.
pub fn move_step(world_per_px: f32, fine: bool) -> f64 {
    let wpp = f64::from(world_per_px);
    if !(wpp > 0.0 && wpp.is_finite()) {
        return 0.001;
    }
    let rough = wpp * 64.;
    let tens = 10f64.powf(rough.log10().floor());
    let base = rough / tens;
    let nice = if base < 1.5 {
        1.
    } else if base < 3.5 {
        2.
    } else if base < 7.5 {
        5.
    } else {
        10.
    };
    (nice * tens / 10. / if fine { 10. } else { 1. }).max(0.001)
}

pub fn snap_scale_factor(factor: f64, extent: f64, step: f64) -> f64 {
    if !(extent > 0.0 && step > 0.0 && factor.is_finite()) {
        return factor;
    }
    form::snap(factor * extent, step).max(step) / extent
}

/// The picked node's arrows along its own axes, world from and to, None for one pointing at the eye.
fn arrows(cam: &Camera, n: &Value) -> [Option<(DVec3, DVec3)>; 3] {
    let c = form::centre(n);
    let k = f64::from(cam.world_per_px_at(c.as_vec3()) * ARROW_PX);
    let ax = form::axes(n);
    let aim = session::aimable(ax, cam.sight(c));
    std::array::from_fn(|i| aim[i].then(|| (c, c + ax[i] * k)))
}

/// The picked node's rings, one about each of its own axes, in world points.
fn rings(cam: &Camera, n: &Value) -> [Vec<DVec3>; 3] {
    let c = form::centre(n);
    let k = f64::from(cam.world_per_px_at(c.as_vec3()) * RING_PX);
    let ax = form::axes(n);
    std::array::from_fn(|a| {
        let (u, w) = (ax[(a + 1) % 3], ax[(a + 2) % 3]);
        (0..=48)
            .map(|i| {
                let t = f64::from(i) / 48. * std::f64::consts::TAU;
                c + (u * t.cos() + w * t.sin()) * k
            })
            .collect()
    })
}

fn cubes(cam: &Camera, n: &Value) -> [Option<DVec3>; 3] {
    let c = form::centre(n);
    let k = f64::from(cam.world_per_px_at(c.as_vec3()) * CUBE_PX);
    let ax = form::axes(n);
    let aim = session::aimable(ax, cam.sight(c));
    std::array::from_fn(|i| aim[i].then(|| c + ax[i] * k))
}

fn segment_distance(a: Vec2, b: Vec2, at: Vec2) -> (f32, f32) {
    let ab = b - a;
    let t = ((at - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0., 1.);
    (at.distance(a + ab * t), t)
}

fn nearest(hits: impl Iterator<Item = (usize, f32)>, reach: f32) -> Option<usize> {
    hits.filter(|(_, d)| *d <= reach).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
}

/// The picked node's handle under `at`: a cube, then an arrow, then a ring, the outermost first. One whose axis
/// points at the eye, or a ring seen edge on, takes no press.
pub fn handle_at(cam: &Camera, n: &Value, at: Vec2) -> Option<Handle> {
    let s = |p: DVec3| cam.screen(p.as_vec3());
    let cube =
        cubes(cam, n).iter().enumerate().filter_map(|(i, p)| Some((i, s((*p)?)?.distance(at)))).collect::<Vec<_>>();
    if let Some(i) = nearest(cube.into_iter(), CUBE_HIT_PX) {
        return Some(Handle::Cube(i));
    }
    let ar = arrows(cam, n);
    let arrow = ar.iter().enumerate().filter_map(|(i, a)| {
        let (p, q) = (*a)?;
        let (d, t) = segment_distance(s(p)?, s(q)?, at);
        (t > 0.15).then_some((i, d))
    });
    if let Some(i) = nearest(arrow.collect::<Vec<_>>().into_iter(), ARROW_HIT_PX) {
        return Some(Handle::Arrow(i));
    }
    let turn = session::turnable(form::axes(n), cam.sight(form::centre(n)));
    let rs = rings(cam, n);
    let ring = rs.iter().enumerate().filter(|(i, _)| turn[*i]).filter_map(|(i, r)| {
        let pts: Vec<Vec2> = r.iter().filter_map(|p| s(*p)).collect();
        let d = pts.windows(2).map(|w| segment_distance(w[0], w[1], at).0).min_by(f32::total_cmp)?;
        Some((i, d))
    });
    nearest(ring.collect::<Vec<_>>().into_iter(), RING_HIT_PX).map(Handle::Ring)
}

const TYPED: [form::Typed; 3] = [form::Typed::Move, form::Typed::Turn, form::Typed::Size];

fn field_of(h: Handle) -> usize {
    match h {
        Handle::Arrow(_) => 0,
        Handle::Ring(_) => 1,
        Handle::Cube(_) => 2,
    }
}

/// The package's own words for why a typed value means nothing there.
fn problem_key(app: &str) -> String {
    format!("problem.{}", app.rsplit('.').next().unwrap_or(app))
}

impl Tool {
    fn picked(&self, f: &Map<String, Value>) -> Option<Value> {
        let id = self.session.selected.as_deref()?;
        form::node(f, id).map(|n| form::resolve_node(n, &self.params))
    }

    pub fn on_view(&mut self, value: &str) -> Answer {
        let Ok(v) = serde_json::from_str::<Value>(value) else { return Answer::default() };
        let mut out = Answer::default();
        let phase = v["phase"].as_str().unwrap_or_default();
        if phase == "end" {
            let link_new = self.session.link_new;
            *self = Tool::default();
            self.session.link_new = link_new;
            out.panel = Some(false);
            return out;
        }
        let (Some(fid), Some(f), Some(cam)) =
            (v["feature"]["id"].as_str(), v["feature"]["values"].as_object(), Camera::read(&v["camera"]))
        else {
            return out;
        };
        if self.feature.as_deref() != Some(fid) || phase == "start" {
            let link_new = self.session.link_new;
            *self = Tool { feature: Some(fid.to_owned()), ..Tool::default() };
            self.session.link_new = link_new;
        }
        if phase == "start" {
            out.panel = Some(true);
        }
        if let Some(i) = v.get("issue") {
            let issue = i.as_str().map(str::to_owned);
            if issue != self.issue {
                self.issue = issue;
                out.invalidate = true;
            }
        }
        if let Some(p) = v.get("params") {
            self.params = params(p);
        }
        self.camera = Some(cam);
        let mut f = f.clone();
        if self.session.selected.as_deref().is_some_and(|id| form::node(&f, id).is_none()) {
            self.session.selected = None;
        }
        let at = nums(&v["at"], 2).map_or(Vec2::ZERO, |a| Vec2::new(a[0], a[1]));
        let here = ray(&v["ray"]);
        let fine = v["shift"].as_bool() == Some(true);
        let picked_before = self.session.selected.clone();
        match phase {
            "down" => {
                let node = session::node_at(&dots(&cam, &f, &self.params), at);
                let handle = self.picked(&f).and_then(|n| handle_at(&cam, &n, at));
                let alt = v["alt"].as_bool() == Some(true);
                self.session.press(at, node, handle, fine, alt);
                self.pressed_ray = here;
                out.claim = true;
            }
            "drag" => match self.session.moved(at) {
                Some(Drag::Begin(g)) => {
                    self.begin(g, &cam, &mut f, &mut out);
                    self.drag_to(here, fine, &cam, &mut f, &mut out);
                }
                Some(Drag::To(_)) => self.drag_to(here, fine, &cam, &mut f, &mut out),
                None => {}
            },
            "up" => {
                let handled = matches!(
                    self.moving.take(),
                    Some(Moving::Axis { .. } | Moving::Turn { .. } | Moving::Stretch { .. })
                );
                if let Some(c) = self.session.release() {
                    let hit = vec3(&v["hit"]["point"]).map(|p| p.as_dvec3());
                    self.click(c, hit, here, &cam, &mut f, &mut out);
                }
                if handled {
                    out.popup = Some(self.popup(&f, true));
                }
            }
            "typed" => {
                let (Some(i), Some(x)) = (v["field"].as_u64(), v["number"].as_f64()) else { return out };
                out.popup = Some(self.typed(i as usize, x, &mut f, &mut out));
            }
            "dismiss" => self.last = None,
            "key" if v["key"].as_str() == Some("delete") => {
                if let Some(i) = self.chain.take() {
                    form::remove_chain(&mut f, i);
                } else if let Some(id) = self.session.selected.take() {
                    form::remove_node(&mut f, &id);
                } else {
                    return out;
                }
                out.edit = Some(f.clone());
                out.claim = true;
                out.invalidate = true;
            }
            _ => {}
        }
        if self.session.selected != picked_before {
            self.chain = None;
            out.invalidate = true;
            if self.last.take().is_some() {
                out.popup = Some(None);
            }
        }
        if out.edit.is_some() {
            out.invalidate = true;
        }
        if phase == "drag" && self.last.is_some() && out.edit.is_some() {
            out.popup = Some(self.popup(&f, false));
        }
        out.overlay = Some(self.overlay(&cam, &f));
        self.values = f;
        out
    }

    /// A press in the panel. `doc` is the document as it stands, which may have moved since the last view event.
    pub fn on_panel(&mut self, node: &str, action: &str, value: &str, doc: Option<&str>) -> Answer {
        let mut out = Answer::default();
        let Some(fid) = self.feature.clone() else { return out };
        if let Some(saved) = doc
            .and_then(|d| serde_json::from_str::<Value>(d).ok())
            .and_then(|d| d["features"].as_array()?.iter().find(|x| x["id"].as_str() == Some(fid.as_str())).cloned())
            .and_then(|x| x.as_object().cloned())
        {
            self.values = saved;
        }
        let value: Value = serde_json::from_str(value).unwrap_or(Value::Null);
        let mut f = self.values.clone();
        match (node, action) {
            ("nodes", "select") => {
                self.session.selected = value.as_str().map(str::to_owned);
                self.chain = None;
                if self.last.take().is_some() {
                    out.popup = Some(None);
                }
            }
            ("chains", "select") => {
                self.chain = value.as_str().and_then(|c| c.strip_prefix('c')?.parse().ok());
            }
            ("nodes", "remove") => {
                let Some(id) = value.as_str() else { return out };
                form::remove_node(&mut f, id);
                self.chain = None;
                if self.session.selected.as_deref() == Some(id) {
                    self.session.selected = None;
                    if self.last.take().is_some() {
                        out.popup = Some(None);
                    }
                }
                out.edit = Some(f.clone());
            }
            ("chains", "remove") => {
                let Some(i) = value.as_str().and_then(|c| c.strip_prefix('c')?.parse().ok()) else { return out };
                form::remove_chain(&mut f, i);
                self.chain = None;
                out.edit = Some(f.clone());
            }
            ("link-new", "change") => self.session.link_new = value.as_bool().unwrap_or(true),
            _ => return out,
        }
        out.invalidate = true;
        out.overlay = self.camera.as_ref().map(|cam| self.overlay(cam, &f));
        self.values = f;
        out
    }

    /// The panel: the nodes to pick or remove, the chains to remove and whether a new node links on.
    pub fn panel(&self) -> Value {
        let f = &self.values;
        let mut kids = Vec::new();
        let nodes = form::nodes(f);
        if nodes.is_empty() {
            kids.push(json!({"type": "help", "id": "first", "text": "panel.placeFirst"}));
        } else {
            let items: Vec<Value> = nodes
                .iter()
                .enumerate()
                .filter_map(|(i, n)| {
                    Some(json!({"id": form::id_of(n)?, "label": "panel.node", "detail": form::size_text(n),
                        "labelArgs": {"place": (i + 1).to_string()}}))
                })
                .collect();
            kids.push(json!({"type": "label", "id": "nodes-title", "text": "panel.nodes"}));
            kids.extend(self.error());
            kids.push(list("nodes", items, self.session.selected.clone()));
        }
        let chains = form::chains(f);
        if !chains.is_empty() {
            let items: Vec<Value> = chains
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let places: Vec<String> =
                        c.iter().filter_map(|id| form::place(f, id)).map(|p| p.to_string()).collect();
                    json!({"id": format!("c{i}"), "label": "panel.chain", "detail": "panel.chainNodes",
                        "labelArgs": {"place": (i + 1).to_string(), "nodes": places.join(" \u{2192} ")}})
                })
                .collect();
            kids.push(json!({"type": "label", "id": "chains-title", "text": "panel.chains"}));
            kids.push(list("chains", items, self.chain.map(|i| format!("c{i}"))));
        }
        kids.push(
            json!({"type": "toggle", "id": "link-new", "field": "linkNew", "label": "panel.linkNew", "default": true}),
        );
        json!({"type": "column", "id": "root", "label": "panel.title", "children": kids})
    }

    /// Why the body does not build, as the geometry said it or as the nodes show it.
    fn error(&self) -> Option<Value> {
        let (key, message) = match (&self.issue, form::problem(&self.values)) {
            (Some(m), _) => match form::issue_key(m) {
                Some(k) => (k, None),
                None => ("error.prefix", Some(m)),
            },
            (None, Some(k)) => (k, None),
            (None, None) => return None,
        };
        let text = match key {
            "organic.error.radius" => "check.radiusPositive",
            k => k.strip_prefix("organic.").unwrap_or(k),
        };
        let mut n = json!({"type": "help", "id": "error", "text": text, "tone": "error"});
        if let Some(m) = message {
            n["labelArgs"] = json!({ "message": m });
        }
        Some(n)
    }

    fn popup(&self, f: &Map<String, Value>, focus: bool) -> Option<String> {
        let l = self.last.as_ref()?;
        (self.session.selected.as_deref() == Some(l.node.as_str())).then_some(())?;
        let now = form::resolve_node(form::node(f, &l.node)?, &self.params);
        let start = form::resolve_node(&l.start, &self.params);
        let shown = form::shown(&now, &start, l.handle, l.turned);
        let c = form::centre(&now);
        let field = |i: usize, label: &str, unit: &str, kind: &str| json!({"label": label, "unit": unit, "value": form::field_text(shown[i]), "kind": kind, "positive": i == 2});
        Some(
            json!({
                "at": [c.x, c.y, c.z],
                "offset": [CUBE_PX + 16., -16.],
                "fields": [field(0, "popup.move", "mm", "length"), field(1, "popup.turn", "\u{b0}", "angle"),
                    field(2, "popup.size", "", "count")],
                "focus": focus.then(|| field_of(l.handle)),
            })
            .to_string(),
        )
    }

    fn typed(&mut self, i: usize, x: f64, f: &mut Map<String, Value>, out: &mut Answer) -> Option<String> {
        let (node, handle, start) = self.last.as_ref().map(|l| (l.node.clone(), l.handle, l.start.clone()))?;
        let which = *TYPED.get(i)?;
        if let Err(key) = form::apply_typed(f, &node, &start, handle, which, x, &self.params) {
            let mut p: Value = serde_json::from_str(&self.popup(f, false)?).ok()?;
            p["problem"] = json!(problem_key(key));
            return Some(p.to_string());
        }
        out.edit = Some(f.clone());
        if let (Some(l), Some(now)) = (self.last.as_mut(), form::node(f, &node).cloned()) {
            l.start = now;
            l.turned = 0.;
        }
        self.popup(f, true)
    }

    fn begin(&mut self, grab: Grab, cam: &Camera, f: &mut Map<String, Value>, out: &mut Answer) {
        let Some((o, d)) = self.pressed_ray else { return };
        let handle = match grab {
            Grab::Axis(a) => Some(Handle::Arrow(a)),
            Grab::Ring(a) => Some(Handle::Ring(a)),
            Grab::Cube(a) => Some(Handle::Cube(a)),
            _ => None,
        };
        let id = match &grab {
            Grab::Node(id) => id.clone(),
            Grab::Pull(src) => {
                let Some(c) = form::node(f, src).map(|n| form::centre(&form::resolve_node(n, &self.params))) else {
                    return;
                };
                let id = form::add_node(f, c, Some(src), 5., Some(src));
                out.edit = Some(f.clone());
                id
            }
            Grab::Axis(_) | Grab::Ring(_) | Grab::Cube(_) => match self.session.selected.clone() {
                Some(id) => id,
                None => return,
            },
            Grab::Empty => return,
        };
        let Some(raw) = form::node(f, &id).cloned() else { return };
        let n = form::resolve_node(&raw, &self.params);
        let c = form::centre(&n);
        self.session.selected = Some(id.clone());
        self.moving = match grab {
            Grab::Axis(a) => {
                let dir = form::axes(&n)[a];
                session::axis_param(o, d, c, dir).map(|t0| Moving::Axis { id: id.clone(), dir, from: c, t0 })
            }
            Grab::Ring(axis) => {
                let axes = form::axes(&n);
                form::ring_angle(o, d, c, axes, axis).map(|a| Moving::Turn {
                    id: id.clone(),
                    start: raw.clone(),
                    axes,
                    centre: c,
                    axis,
                    last: a,
                    total: 0.,
                })
            }
            Grab::Cube(axis) => session::axis_param(o, d, c, form::axes(&n)[axis]).map(|t0| Moving::Stretch {
                id: id.clone(),
                start: raw.clone(),
                at: n.clone(),
                axis,
                t0,
            }),
            _ => {
                let normal = cam.look();
                let grabbed = session::plane_hit(o, d, normal, c).unwrap_or(c);
                Some(Moving::Plane { id: id.clone(), normal, offset: c - grabbed, through: c })
            }
        };
        if self.moving.is_some() {
            self.last = handle.map(|handle| Last { node: id, handle, start: raw, turned: 0. });
        }
    }

    /// `fine` is Shift: the handles snap to a tenth of their step, a ring to single degrees.
    fn drag_to(
        &mut self,
        here: Option<(DVec3, DVec3)>,
        fine: bool,
        cam: &Camera,
        f: &mut Map<String, Value>,
        out: &mut Answer,
    ) {
        let Some((o, d)) = here else { return };
        let params = self.params.clone();
        let (id, to) = match &mut self.moving {
            Some(Moving::Turn { id, start, axes, centre, axis, last, total }) => {
                let Some(now) = form::ring_angle(o, d, *centre, *axes, *axis) else { return };
                *total += form::angle_step(*last, now);
                *last = now;
                let deg = form::snap(total.to_degrees(), form::turn_step(fine));
                if !form::turn_node(f, id, start, *axis, deg.to_radians(), &params) {
                    return;
                }
                if let Some(l) = self.last.as_mut() {
                    l.turned = deg;
                }
                out.edit = Some(f.clone());
                return;
            }
            Some(Moving::Stretch { id, start, at, axis, t0 }) => {
                let c = form::centre(at);
                let dir = form::axes(at)[*axis];
                let Some(t) = session::axis_param(o, d, c, dir) else { return };
                let Some(k) = form::scale_factor(*t0, t) else { return };
                let step = move_step(cam.world_per_px_at(c.as_vec3()), fine);
                let k = snap_scale_factor(k, 2. * form::radii(at)[*axis], step);
                form::scale_node(f, id, at, *axis, k);
                form::restore_bound(f, id, start);
                out.edit = Some(f.clone());
                return;
            }
            Some(Moving::Plane { id, normal, offset, through }) => {
                let Some(hit) = session::plane_hit(o, d, *normal, *through) else { return };
                (id.clone(), hit + *offset)
            }
            Some(Moving::Axis { id, dir, from, t0 }) => {
                let Some(t) = session::axis_param(o, d, *from, *dir) else { return };
                let step = move_step(cam.world_per_px_at(from.as_vec3()), fine);
                (id.clone(), *from + dir.normalize_or_zero() * form::snap(t - *t0, step))
            }
            None => return,
        };
        let Some(n) = form::node(f, &id).cloned() else { return };
        form::move_node(f, &id, to, &|k| n.get(k).is_some_and(Value::is_string));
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
        out.invalidate |= self.chain.take().is_some();
    }

    /// The nodes, their chains and the box about them, the picked node lit with its handles.
    pub fn overlay(&self, cam: &Camera, f: &Map<String, Value>) -> String {
        let p = |c: DVec3| json!([c.x, c.y, c.z]);
        let nodes: Vec<Value> = form::nodes(f).iter().map(|n| form::resolve_node(n, &self.params)).collect();
        let selected = self.session.selected.as_deref();
        let mut lines = Vec::new();
        let mut points = Vec::new();
        let mut labels = Vec::new();
        if let Some((lo, hi)) = form::nodes_box(&nodes) {
            let corner = |i: usize| DVec3::new([lo.x, hi.x][i & 1], [lo.y, hi.y][i >> 1 & 1], [lo.z, hi.z][i >> 2 & 1]);
            for (a, b) in
                [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)]
            {
                lines.push(json!({"points": [p(corner(a)), p(corner(b))], "dashed": true, "tone": "dim", "width": 1}));
            }
        }
        let picked_chain = self.chain.and_then(|i| form::chains(f).into_iter().nth(i)).unwrap_or_default();
        for (i, chain) in form::chains(f).into_iter().enumerate() {
            let pts: Vec<Value> = chain
                .iter()
                .filter_map(|id| nodes.iter().find(|n| form::id_of(n) == Some(id.as_str())))
                .map(|n| p(form::centre(n)))
                .collect();
            if pts.len() >= 2 {
                lines.push(if self.chain == Some(i) {
                    json!({"points": pts, "tone": "accent", "width": 3})
                } else {
                    json!({"points": pts, "tone": "normal", "width": 2})
                });
            }
        }
        if let Some(n) = nodes.iter().find(|n| selected.is_some() && form::id_of(n) == selected) {
            let (c, ax, r) = (form::centre(n), form::axes(n), form::radii(n));
            for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                let pts: Vec<Value> = (0..=64)
                    .map(|k| {
                        let t = f64::from(k) / 64. * std::f64::consts::TAU;
                        p(c + ax[a] * (r[a] * t.cos()) + ax[b] * (r[b] * t.sin()))
                    })
                    .collect();
                lines.push(json!({"points": pts, "tone": "accent", "width": 1.5}));
            }
            for (ring, tone) in rings(cam, n).iter().zip(AXIS_TONES) {
                lines.push(
                    json!({"points": ring.iter().map(|q| p(*q)).collect::<Vec<_>>(), "tone": tone, "width": 1.5}),
                );
            }
            for (q, tone) in cubes(cam, n).iter().zip(AXIS_TONES).filter_map(|(q, t)| Some(((*q)?, t))) {
                points.push(json!({"at": p(q), "radius": CUBE_HALF_PX, "shape": "square", "tone": tone}));
            }
            for ((a, b), tone) in arrows(cam, n).iter().zip(AXIS_TONES).filter_map(|(s, t)| Some(((*s)?, t))) {
                lines.push(json!({"points": [p(a), p(b)], "tone": tone, "width": 2.5}));
                points.push(json!({"at": p(b), "radius": 3.5, "tone": tone}));
            }
            if let Some((raw, at)) = selected.and_then(|id| Some((form::node(f, id)?, form::place(f, id)?))) {
                labels.push(json!({"at": p(c), "text": "panel.nodeSize",
                    "labelArgs": {"place": at.to_string(), "size": form::size_text(raw)}}));
            }
        }
        for n in &nodes {
            let lit = form::id_of(n).is_some_and(|id| Some(id) == selected || picked_chain.iter().any(|c| c == id));
            points.push(
                json!({"at": p(form::centre(n)), "radius": DOT_PX, "tone": if lit { "accent" } else { "normal" }}),
            );
        }
        json!({"points": points, "lines": lines, "labels": labels}).to_string()
    }
}

fn place_point(cam: &Camera, (o, d): (DVec3, DVec3), picked: Option<DVec3>) -> Option<DVec3> {
    let (view, target) = (cam.look(), cam.target.as_dvec3());
    let (normal, through) = session::place_plane(view, picked, target);
    session::plane_hit(o, d, normal, through).or_else(|| session::plane_hit(o, d, view, target))
}

/// The host refuses a list whose `selected` is not a string, so none picked leaves it out.
fn list(id: &str, items: Vec<Value>, selected: Option<String>) -> Value {
    let mut l = json!({"type": "list", "id": id, "label": format!("panel.{id}"), "items": items, "remove": true});
    if let Some(s) = selected {
        l["selected"] = json!(s);
    }
    l
}
