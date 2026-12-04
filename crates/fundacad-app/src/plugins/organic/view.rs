//! nodeTool.ts and NodePanel.vue on the view: the presses session.rs reads, the edits they make, the overlay of dots,
//! spines, the dashed frame, the picked node's rings, arrows and size, and the panel of nodes and chains.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Weak;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use glam::{DVec3, Vec2, Vec3};
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::{InputEvent, InputState};
use serde_json::{Map, Value};

use super::form;
use super::session::{self, Click, Drag, Flush, Grab, Handle, Session, Throttle};
use crate::i18n;
use crate::inspector::{Kind, Rule};
use crate::shell::value_popup::{self, Field, ValuePopup};
use crate::theme::{ActiveTheme as _, FS_MICRO, FS_SMALL, R_SM, S_1, S_2, S_4, W_SEMIBOLD};
use crate::tools;
use crate::ui::{icon_button, solid_card, text};
use crate::viewport::plugin_view::{Pointer, ViewHook};
use crate::viewport::Viewport;

const DOT_PX: f32 = 6.;
const ARROW_PX: f32 = 56.;
const ARROW_HIT_PX: f32 = 6.;
const RING_PX: f32 = 40.;
const RING_HIT_PX: f32 = 5.;
/// Past the arrowhead, as FC1's SCALE_AT, so a cube and an arrow never share a pixel.
const CUBE_PX: f32 = ARROW_PX + 14.;
const CUBE_HALF_PX: f32 = 4.5;
const CUBE_HIT_PX: f32 = 8.;
const NODE_COLOR: u32 = 0x3fb6a8;
const PICKED_COLOR: u32 = 0xffb347;
const FRAME_COLOR: u32 = 0x8a93a6;
const AXIS_COLORS: [u32; 3] = [0xe5484d, 0x30a46c, 0x3e63dd];

/// The running tool's node body, as its id and values.
fn running(v: &Viewport) -> Option<(String, Map<String, Value>)> {
    let run = v.running()?;
    if run.arm.is_some() {
        return None;
    }
    let f = tools::feature(v.doc()?, &run.feature)?.as_object()?;
    (f.get("type").and_then(Value::as_str) == Some(form::TYPE)).then(|| (run.feature.clone(), f.clone()))
}

fn put(v: &mut Viewport, id: String, f: Map<String, Value>, cx: &mut Context<Viewport>) {
    let new = Value::Object(f);
    if let Err(why) = v.edit(move |d| tools::replace(d, &id, new.clone()), cx) {
        cx.defer(move |cx| crate::overlay::toast(cx, crate::overlay::Toast::info(why)));
    }
}

fn d3(p: Vec3) -> DVec3 {
    p.as_dvec3()
}

fn v2(p: Point<Pixels>) -> Vec2 {
    Vec2::new(p.x.as_f32(), p.y.as_f32())
}

fn ray(v: &Viewport, at: Vec2) -> (DVec3, DVec3) {
    let (o, d) = v.ray_through(point(px(at.x), px(at.y)));
    (d3(o), d3(d))
}

fn dots(v: &Viewport, f: &Map<String, Value>) -> Vec<(String, Vec2)> {
    form::nodes(f)
        .iter()
        .filter_map(|n| Some((form::id_of(n)?.to_owned(), v2(v.window_point(form::centre(n).as_vec3())?))))
        .collect()
}

/// The line of sight through the node's centre.
fn sight(v: &Viewport, c: DVec3) -> DVec3 {
    v.window_point(c.as_vec3()).map_or_else(|| d3(v.look_dir()), |p| ray(v, v2(p)).1)
}

/// The picked node's arrows along its own axes, as screen segments, None for one pointing at the eye.
fn arrows(v: &Viewport, n: &Value) -> Vec<Option<(Vec2, Vec2)>> {
    let c = form::centre(n);
    let k = f64::from(v.world_per_px_at(c.as_vec3()) * ARROW_PX);
    let a = v.window_point(c.as_vec3());
    let ax = form::axes(n);
    let aim = session::aimable(ax, sight(v, c));
    (0..3).map(|i| Some((v2(a?), v2(v.window_point((c + ax[i] * k).as_vec3())?))).filter(|_| aim[i])).collect()
}

/// The picked node's rings, one about each of its own axes, as screen polylines.
fn rings(v: &Viewport, n: &Value) -> Vec<Vec<Vec2>> {
    let c = form::centre(n);
    let k = f64::from(v.world_per_px_at(c.as_vec3()) * RING_PX);
    let ax = form::axes(n);
    (0..3)
        .map(|a| {
            let (u, w) = (ax[(a + 1) % 3], ax[(a + 2) % 3]);
            (0..=48)
                .filter_map(|i| {
                    let t = f64::from(i) / 48. * std::f64::consts::TAU;
                    Some(v2(v.window_point((c + (u * t.cos() + w * t.sin()) * k).as_vec3())?))
                })
                .collect()
        })
        .collect()
}

/// The picked node's cubes past its arrows' tips, as screen points, None for one whose axis points at the eye.
fn cubes(v: &Viewport, n: &Value) -> Vec<Option<Vec2>> {
    let c = form::centre(n);
    let k = f64::from(v.world_per_px_at(c.as_vec3()) * CUBE_PX);
    let ax = form::axes(n);
    let aim = session::aimable(ax, sight(v, c));
    (0..3).map(|i| Some(v2(v.window_point((c + ax[i] * k).as_vec3())?)).filter(|_| aim[i])).collect()
}

fn segment_distance(a: Vec2, b: Vec2, at: Vec2) -> f32 {
    let ab = b - a;
    let t = ((at - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0., 1.);
    at.distance(a + ab * t)
}

pub(super) fn ring_at(rings: &[Vec<Vec2>], at: Vec2) -> Option<usize> {
    rings
        .iter()
        .enumerate()
        .filter_map(|(i, r)| {
            let d = r.windows(2).map(|w| segment_distance(w[0], w[1], at)).min_by(f32::total_cmp)?;
            (d <= RING_HIT_PX).then_some((i, d))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

pub(super) fn cube_at(cubes: &[Option<Vec2>], at: Vec2) -> Option<usize> {
    cubes
        .iter()
        .enumerate()
        .filter_map(|(i, p)| Some((i, p.as_ref()?.distance(at))))
        .filter(|(_, d)| *d <= CUBE_HIT_PX)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// The handle under `at`: a cube, then an arrow, then a ring, the outermost first. An arrow or cube left out, its
/// axis pointing at the eye, takes no press, so one collapsed onto the centre never covers the others' bases.
pub(super) fn handle_in(
    cubes: &[Option<Vec2>],
    arrows: &[Option<(Vec2, Vec2)>],
    rings: &[Vec<Vec2>],
    at: Vec2,
) -> Option<Handle> {
    cube_at(cubes, at)
        .map(Handle::Cube)
        .or_else(|| arrow_at(arrows, at).map(Handle::Arrow))
        .or_else(|| ring_at(rings, at).map(Handle::Ring))
}

/// The picked node's handle under `at`, rings seen edge on left out as well.
fn handle_at(v: &Viewport, n: &Value, at: Vec2) -> Option<Handle> {
    let turn = session::turnable(form::axes(n), sight(v, form::centre(n)));
    let rings: Vec<Vec<Vec2>> =
        rings(v, n).into_iter().zip(turn).map(|(r, ok)| if ok { r } else { Vec::new() }).collect();
    handle_in(&cubes(v, n), &arrows(v, n), &rings, at)
}

pub(super) fn arrow_at(arrows: &[Option<(Vec2, Vec2)>], at: Vec2) -> Option<usize> {
    arrows
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            let (a, b) = (*s)?;
            let ab = b - a;
            let t = ((at - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0., 1.);
            Some((i, at.distance(a + ab * t), t))
        })
        .filter(|(_, d, t)| *d <= ARROW_HIT_PX && *t > 0.15)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, ..)| i)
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

/// The popup of MOVE, ANGLE and SCALE by the picked node, moveTool.ts's typed values.
#[derive(Default)]
struct Typing {
    last: Option<Last>,
    fields: Option<[Entity<InputState>; 3]>,
    subs: Vec<Subscription>,
    problem: Option<String>,
    /// Puts focus in the field of the last handle on the next frame.
    focus: bool,
    /// Rewrites even a focused field on the next frame, after a value went in.
    rewrite: bool,
    /// A field held focus last frame.
    held: bool,
}

/// The document's parameter values, what a driven node field evaluates against.
fn params(v: &Viewport) -> HashMap<String, f64> {
    v.doc().map(crate::sketch::solve::params).unwrap_or_default()
}

/// The picked node with its driven fields evaluated, where its handles stand.
fn picked(v: &Viewport, f: &Map<String, Value>, id: &str) -> Option<Value> {
    form::node(f, id).map(|n| form::resolve_node(n, &params(v)))
}

const TYPED: [form::Typed; 3] = [form::Typed::Move, form::Typed::Turn, form::Typed::Size];
const LABELS: [&str; 3] = ["tool.move", "field.angle", "tool.scale"];
const UNITS: [&str; 3] = ["mm", "\u{b0}", ""];

fn field_of(h: Handle) -> usize {
    match h {
        Handle::Arrow(_) => 0,
        Handle::Ring(_) => 1,
        Handle::Cube(_) => 2,
    }
}

fn now_ms() -> u64 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64
}

#[derive(Default)]
pub struct Nodes {
    pub session: RefCell<Session>,
    moving: RefCell<Option<Moving>>,
    /// The feature this tool's own run works on, so a run another route starts on a node body is left alone.
    run: RefCell<Option<String>>,
    /// A drag's latest values, drawn at once and sent to the engine at the throttle's pace.
    pending: RefCell<Option<(String, Map<String, Value>)>>,
    throttle: RefCell<Throttle>,
    /// The run reopened a saved body from History.
    editing: std::cell::Cell<bool>,
    typing: RefCell<Typing>,
    me: Weak<Nodes>,
}

impl Nodes {
    /// A fresh run of the tool on `id`, picking nothing.
    pub fn new() -> std::rc::Rc<Self> {
        std::rc::Rc::new_cyclic(|me| Nodes { me: me.clone(), ..Default::default() })
    }

    pub fn started(&self, id: Option<String>) {
        *self.run.borrow_mut() = id;
        self.editing.set(false);
        self.pending.borrow_mut().take();
        self.throttle.borrow_mut().reset();
        self.reset();
    }

    /// Holds a drag's edit, sending it now or once the gap since the last one has passed.
    fn stage(&self, fid: String, f: Map<String, Value>, v: &mut Viewport, cx: &mut Context<Viewport>) {
        *self.pending.borrow_mut() = Some((fid, f));
        let flush = self.throttle.borrow_mut().change(now_ms());
        match flush {
            Flush::Now => self.flush(v, cx),
            Flush::After(ms) => {
                let me = self.me.clone();
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(Duration::from_millis(ms)).await;
                    let _ = this.update(cx, |v, cx| {
                        if let Some(me) = me.upgrade() {
                            me.flush(v, cx);
                        }
                    });
                })
                .detach();
            }
            Flush::Held => {}
        }
        cx.notify();
    }

    /// Sends the held edit, when the run it was made in is still going.
    fn flush(&self, v: &mut Viewport, cx: &mut Context<Viewport>) {
        let Some((fid, f)) = self.pending.borrow_mut().take() else { return };
        self.throttle.borrow_mut().flushed(now_ms());
        let live = running(v).is_some_and(|(id, _)| id == fid) && self.run.borrow().as_deref() == Some(fid.as_str());
        if live {
            put(v, fid, f, cx);
        }
    }

    /// The running tool's node body, as its id and values, its pick dropped when that node is gone.
    pub fn running(&self, v: &Viewport) -> Option<(String, Map<String, Value>)> {
        let (fid, mut f) = running(v).filter(|(fid, _)| self.run.borrow().as_deref() == Some(fid.as_str()))?;
        if let Some((_, held)) = self.pending.borrow().as_ref().filter(|(id, _)| *id == fid) {
            f = held.clone();
        }
        let mut s = self.session.borrow_mut();
        if s.selected.as_deref().is_some_and(|id| form::node(&f, id).is_none()) {
            s.selected = None;
        }
        Some((fid, f))
    }

    fn reset(&self) {
        let mut s = self.session.borrow_mut();
        let link_new = s.link_new;
        *s = Session::new();
        s.link_new = link_new;
        drop(s);
        self.moving.borrow_mut().take();
        self.close_typing();
    }

    fn begin(&self, grab: Grab, v: &mut Viewport, fid: &str, mut f: Map<String, Value>, cx: &mut Context<Viewport>) {
        let Some(at) = self.session.borrow().pressed_at() else { return };
        let (o, d) = ray(v, at);
        let id = match &grab {
            Grab::Node(id) => id.clone(),
            Grab::Pull(src) => {
                let Some(c) = form::node(&f, src).map(form::centre) else { return };
                let id = form::add_node(&mut f, c, Some(src), 5., Some(src));
                put(v, fid.to_owned(), f.clone(), cx);
                id
            }
            Grab::Axis(_) | Grab::Ring(_) | Grab::Cube(_) => match self.session.borrow().selected.clone() {
                Some(id) => id,
                None => return,
            },
            Grab::Empty => return,
        };
        let Some(raw) = form::node(&f, &id).cloned() else { return };
        let n = form::resolve_node(&raw, &params(v));
        let c = form::centre(&n);
        self.session.borrow_mut().selected = Some(id.clone());
        let handle = match grab {
            Grab::Axis(a) => Some(Handle::Arrow(a)),
            Grab::Ring(a) => Some(Handle::Ring(a)),
            Grab::Cube(a) => Some(Handle::Cube(a)),
            _ => None,
        };
        let moving = match grab {
            Grab::Axis(a) => {
                let dir = form::axes(&n)[a];
                let Some(t0) = session::axis_param(o, d, c, dir) else { return };
                Moving::Axis { id: id.clone(), dir, from: c, t0 }
            }
            Grab::Ring(axis) => {
                let axes = form::axes(&n);
                let Some(a) = form::ring_angle(o, d, c, axes, axis) else { return };
                Moving::Turn { id: id.clone(), start: raw.clone(), axes, centre: c, axis, last: a, total: 0. }
            }
            Grab::Cube(axis) => {
                let Some(t0) = session::axis_param(o, d, c, form::axes(&n)[axis]) else { return };
                Moving::Stretch { id: id.clone(), start: raw.clone(), at: n.clone(), axis, t0 }
            }
            _ => {
                let normal = d3(v.look_dir());
                let grabbed = session::plane_hit(o, d, normal, c).unwrap_or(c);
                Moving::Plane { id: id.clone(), normal, offset: c - grabbed, through: c }
            }
        };
        *self.moving.borrow_mut() = Some(moving);
        let mut typing = self.typing.borrow_mut();
        typing.problem = None;
        typing.last = handle.map(|handle| Last { node: id, handle, start: raw, turned: 0. });
    }

    /// `fine` is Shift: the handles snap to a tenth of their step, a ring to single degrees.
    fn drag_to(
        &self,
        at: Vec2,
        fine: bool,
        v: &mut Viewport,
        fid: &str,
        mut f: Map<String, Value>,
        cx: &mut Context<Viewport>,
    ) {
        let (o, d) = ray(v, at);
        let params = params(v);
        let handled = match &mut *self.moving.borrow_mut() {
            Some(Moving::Turn { id, start, axes, centre, axis, last, total }) => {
                let Some(now) = form::ring_angle(o, d, *centre, *axes, *axis) else { return };
                *total += form::angle_step(*last, now);
                *last = now;
                let deg = form::snap(total.to_degrees(), form::turn_step(fine));
                if !form::turn_node(&mut f, id, start, *axis, deg.to_radians(), &params) {
                    return;
                }
                if let Some(l) = self.typing.borrow_mut().last.as_mut() {
                    l.turned = deg;
                }
                true
            }
            Some(Moving::Stretch { id, start, at, axis, t0 }) => {
                let c = form::centre(at);
                let dir = form::axes(at)[*axis];
                let Some(t) = session::axis_param(o, d, c, dir) else { return };
                let Some(k) = form::scale_factor(*t0, t) else { return };
                let step = crate::viewport::move_step(v.world_per_px_at(c.as_vec3()), fine);
                let k = crate::viewport::snap_scale_factor(k, 2. * form::radii(at)[*axis], step);
                form::scale_node(&mut f, id, at, *axis, k);
                form::restore_bound(&mut f, id, start);
                true
            }
            _ => false,
        };
        if handled {
            return self.stage(fid.to_owned(), f, v, cx);
        }
        let (id, to) = match &*self.moving.borrow() {
            Some(Moving::Plane { id, normal, offset, through }) => {
                let Some(hit) = session::plane_hit(o, d, *normal, *through) else { return };
                (id.clone(), hit + *offset)
            }
            Some(Moving::Axis { id, dir, from, t0 }) => {
                let Some(t) = session::axis_param(o, d, *from, *dir) else { return };
                let step = crate::viewport::move_step(v.world_per_px_at(from.as_vec3()), fine);
                (id.clone(), *from + dir.normalize_or_zero() * form::snap(t - t0, step))
            }
            _ => return,
        };
        let Some(n) = form::node(&f, &id).cloned() else { return };
        form::move_node(&mut f, &id, to, &|k| n.get(k).is_some_and(Value::is_string));
        self.stage(fid.to_owned(), f, v, cx);
    }

    fn close_typing(&self) {
        let mut t = self.typing.borrow_mut();
        t.last = None;
        t.problem = None;
    }

    /// What the popup field `i` holds goes in along the last handle, and the values count from there, as
    /// moveTool.ts settleTyped commits and reopens. False when it was refused.
    fn enter(&self, i: usize, v: &mut Viewport, cx: &mut Context<Viewport>) -> bool {
        let Some(input) = self.typing.borrow().fields.as_ref().map(|f| f[i].clone()) else { return false };
        let text = input.read(cx).value().to_string();
        let kind = [Kind::Length, Kind::Angle, Kind::Count][i];
        let label = i18n::t(LABELS[i]);
        let rule = Rule { positive: i == 2, ..Rule::default() };
        let value = crate::inspector::parse(kind, &text)
            .and_then(|x| crate::inspector::value_problem(&label, rule, x).map_or(Ok(x), Err));
        let refuse = |why: String, cx: &mut Context<Viewport>| {
            self.typing.borrow_mut().problem = Some(why);
            cx.notify();
            false
        };
        let x = match value {
            Ok(x) => x,
            Err(why) => return refuse(why, cx),
        };
        self.flush(v, cx);
        let Some((fid, mut f)) = self.running(v) else { return false };
        let Some((node, handle, start)) =
            self.typing.borrow().last.as_ref().map(|l| (l.node.clone(), l.handle, l.start.clone()))
        else {
            return false;
        };
        if let Err(key) = form::apply_typed(&mut f, &node, &start, handle, TYPED[i], x, &params(v)) {
            return refuse(i18n::t(key), cx);
        }
        let now = form::node(&f, &node).cloned();
        put(v, fid, f, cx);
        let mut t = self.typing.borrow_mut();
        if let (Some(l), Some(now)) = (t.last.as_mut(), now) {
            l.start = now;
            l.turned = 0.;
        }
        t.problem = None;
        t.rewrite = true;
        cx.notify();
        true
    }

    /// The tick: each field whose text differs from what it shows goes in, the first refusal stops it.
    fn enter_all(&self, v: &mut Viewport, cx: &mut Context<Viewport>) {
        let Some(shown) = self.typed_values(v) else { return };
        let Some(fields) = self.typing.borrow().fields.clone() else { return };
        for (i, input) in fields.iter().enumerate() {
            if input.read(cx).value().trim() != shown[i] && !self.enter(i, v, cx) {
                return;
            }
        }
    }

    /// The popup's texts for the picked node, None while no handle of it was dragged.
    fn typed_values(&self, v: &Viewport) -> Option<[String; 3]> {
        let (_, f) = self.running(v)?;
        let t = self.typing.borrow();
        let l = t.last.as_ref()?;
        let selected = self.session.borrow().selected.clone();
        (selected.as_deref() == Some(l.node.as_str())).then_some(())?;
        let p = params(v);
        let now = form::resolve_node(form::node(&f, &l.node)?, &p);
        let start = form::resolve_node(&l.start, &p);
        let mark = i18n::decimal_mark();
        Some(form::shown(&now, &start, l.handle, l.turned).map(|x| i18n::show_stored(&form::field_text(x), mark)))
    }

    fn popup_fields(&self, window: &mut Window, cx: &mut Context<Viewport>) -> [Entity<InputState>; 3] {
        if let Some(f) = self.typing.borrow().fields.clone() {
            return f;
        }
        let fields: [Entity<InputState>; 3] = std::array::from_fn(|_| cx.new(|cx| InputState::new(window, cx)));
        let mut subs = Vec::new();
        for (i, input) in fields.iter().enumerate() {
            let me = self.me.clone();
            subs.push(cx.subscribe_in(input, window, move |v, _, ev: &InputEvent, _, cx| {
                if let (InputEvent::PressEnter { .. }, Some(me)) = (ev, me.upgrade()) {
                    me.enter(i, v, cx);
                }
            }));
        }
        let mut t = self.typing.borrow_mut();
        t.subs = subs;
        t.fields = Some(fields.clone());
        fields
    }

    /// placeAt: the body under the cursor, else the plane session::place_plane picks.
    fn place_point(v: &Viewport, at: Vec2, picked: Option<DVec3>) -> Option<DVec3> {
        if let Some(p) = v.surface_point(point(px(at.x), px(at.y))) {
            return Some(d3(p));
        }
        let (o, d) = ray(v, at);
        let view = d3(v.look_dir());
        let (normal, through) = session::place_plane(view, picked, d3(v.orbit_target()));
        session::plane_hit(o, d, normal, through).or_else(|| session::plane_hit(o, d, view, d3(v.orbit_target())))
    }

    fn click(
        &self,
        click: Click,
        at: Vec2,
        v: &mut Viewport,
        fid: &str,
        mut f: Map<String, Value>,
        cx: &mut Context<Viewport>,
    ) {
        let picked = match click {
            Click::Select(id) => id,
            Click::Link(from, to) => {
                form::link_nodes(&mut f, &from, &to);
                put(v, fid.to_owned(), f, cx);
                to
            }
            Click::Place { like, from } => {
                let picked = like.as_deref().and_then(|l| form::node(&f, l)).map(form::centre);
                let Some(p) = Self::place_point(v, at, picked) else { return };
                let size = form::round_size(f64::from(v.world_per_px_at(p.as_vec3())) * 30.);
                let id = form::add_node(&mut f, p, like.as_deref(), size, from.as_deref());
                put(v, fid.to_owned(), f, cx);
                id
            }
        };
        self.session.borrow_mut().selected = Some(picked);
    }

    pub fn remove_node(&self, id: &str, v: &mut Viewport, cx: &mut Context<Viewport>) {
        let Some((fid, mut f)) = self.running(v) else { return };
        form::remove_node(&mut f, id);
        let mut s = self.session.borrow_mut();
        if s.selected.as_deref() == Some(id) {
            s.selected = None;
        }
        drop(s);
        put(v, fid, f, cx);
    }

    pub fn remove_chain(&self, index: usize, v: &mut Viewport, cx: &mut Context<Viewport>) {
        let Some((fid, mut f)) = self.running(v) else { return };
        form::remove_chain(&mut f, index);
        put(v, fid, f, cx);
    }
}

impl ViewHook for Nodes {
    fn pointer(&self, e: Pointer, at: Point<Pixels>, v: &mut Viewport, cx: &mut Context<Viewport>) -> bool {
        let Some((fid, f)) = self.running(v) else {
            return false;
        };
        let at = v2(at);
        match e {
            Pointer::Down { shift, alt } => {
                let node = session::node_at(&dots(v, &f), at);
                let selected = self.session.borrow().selected.clone();
                let handle = selected.and_then(|id| picked(v, &f, &id).and_then(|n| handle_at(v, &n, at)));
                self.session.borrow_mut().press(at, node, handle, shift, alt);
                true
            }
            Pointer::Move { shift } => {
                let drag = self.session.borrow_mut().moved(at);
                match drag {
                    Some(Drag::Begin(g)) => {
                        self.begin(g, v, &fid, f, cx);
                        if let Some((fid, f)) = self.running(v) {
                            self.drag_to(at, shift, v, &fid, f, cx);
                        }
                    }
                    Some(Drag::To(p)) => self.drag_to(p, shift, v, &fid, f, cx),
                    None => return self.session.borrow().pressed_at().is_some(),
                }
                true
            }
            Pointer::Up => {
                if self.session.borrow().pressed_at().is_none() {
                    return false;
                }
                let handled = !matches!(self.moving.borrow_mut().take(), None | Some(Moving::Plane { .. }));
                self.typing.borrow_mut().focus |= handled;
                self.flush(v, cx);
                self.throttle.borrow_mut().reset();
                let click = self.session.borrow_mut().release();
                if let Some(c) = click {
                    self.click(c, at, v, &fid, f, cx);
                }
                cx.notify();
                true
            }
        }
    }

    fn paint(&self, v: &Viewport, window: &mut Window) {
        let Some((_, f)) = self.running(v) else { return };
        let selected = self.session.borrow().selected.clone();
        let at = |p: DVec3| v.window_point(p.as_vec3());
        let line = |pts: &[Point<Pixels>], w: f32, dash: bool, color: Hsla, window: &mut Window| {
            if pts.len() < 2 {
                return;
            }
            let mut b = PathBuilder::stroke(px(w));
            if dash {
                b = b.dash_array(&[px(6.), px(4.)]);
            }
            b.move_to(pts[0]);
            for p in &pts[1..] {
                b.line_to(*p);
            }
            if let Ok(path) = b.build() {
                window.paint_path(path, color);
            }
        };

        if let Some((lo, hi)) = form::nodes_box(form::nodes(&f)) {
            let corner = |i: usize| DVec3::new([lo.x, hi.x][i & 1], [lo.y, hi.y][i >> 1 & 1], [lo.z, hi.z][i >> 2 & 1]);
            let color = Hsla::from(rgb(FRAME_COLOR)).opacity(0.7);
            for (a, b) in
                [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)]
            {
                if let (Some(p), Some(q)) = (at(corner(a)), at(corner(b))) {
                    line(&[p, q], 1., true, color, window);
                }
            }
        }

        let spine = Hsla::from(rgb(NODE_COLOR)).opacity(0.8);
        for chain in form::chains(&f) {
            let pts: Vec<_> =
                chain.iter().filter_map(|id| form::node(&f, id)).filter_map(|n| at(form::centre(n))).collect();
            line(&pts, 2., false, spine, window);
        }

        if let Some(n) = selected.as_deref().and_then(|id| picked(v, &f, id)) {
            let n = &n;
            let (c, ax, r) = (form::centre(n), form::axes(n), form::radii(n));
            let ring = Hsla::from(rgb(PICKED_COLOR)).opacity(0.9);
            for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                let pts: Vec<_> = (0..=64)
                    .filter_map(|k| {
                        let t = f64::from(k) / 64. * std::f64::consts::TAU;
                        at(c + ax[a] * (r[a] * t.cos()) + ax[b] * (r[b] * t.sin()))
                    })
                    .collect();
                line(&pts, 1.5, false, ring, window);
            }
            for (pts, color) in rings(v, n).into_iter().zip(AXIS_COLORS) {
                let pts: Vec<_> = pts.into_iter().map(|p| point(px(p.x), px(p.y))).collect();
                line(&pts, 1.5, false, Hsla::from(rgb(color)).opacity(0.85), window);
            }
            for (p, color) in cubes(v, n).into_iter().zip(AXIS_COLORS).filter_map(|(p, c)| Some((p?, c))) {
                square(window, point(px(p.x), px(p.y)), CUBE_HALF_PX, rgb(color).into());
            }
            for ((a, b), color) in arrows(v, n).into_iter().zip(AXIS_COLORS).filter_map(|(s, c)| Some((s?, c))) {
                let (a, b) = (point(px(a.x), px(a.y)), point(px(b.x), px(b.y)));
                line(&[a, b], 2.5, false, rgb(color).into(), window);
                dot(window, b, 3.5, rgb(color).into());
            }
        }

        for n in form::nodes(&f) {
            let Some(p) = at(form::centre(n)) else { continue };
            let picked = form::id_of(n).is_some() && form::id_of(n) == selected.as_deref();
            dot(window, p, DOT_PX, rgb(if picked { PICKED_COLOR } else { NODE_COLOR }).into());
        }
    }

    fn open_step(&self, id: &str, v: &mut Viewport, cx: &mut Context<Viewport>) -> bool {
        if !crate::plugins::on_now(super::ID) {
            return false;
        }
        let Some(run) = v.doc().and_then(|d| super::edit_run(d, id)) else { return false };
        let begun = v.begin_tool(run.title, run.label, run.feature, run.need, |_| Ok(()), cx);
        if let Err(why) = begun {
            v.say(why, cx);
            return true;
        }
        v.clear_selection(cx);
        v.set_arm(None, cx);
        self.started(Some(id.to_owned()));
        self.editing.set(true);
        cx.notify();
        true
    }

    fn layer(&self, v: &Viewport) -> Option<AnyElement> {
        let (_, f) = self.running(v)?;
        let id = self.session.borrow().selected.clone()?;
        let n = form::node(&f, &id)?;
        let p = v.window_point(form::centre(n).as_vec3())? - v.view_origin();
        Some(
            div()
                .absolute()
                .left(p.x + px(10.))
                .top(p.y - px(22.))
                .px_1()
                .rounded(px(R_SM))
                .bg(rgba(0x15131cd9))
                .text_size(px(12.))
                .text_color(rgb(0xf2f0f7))
                .whitespace_nowrap()
                .child(form::size_text(n))
                .into_any_element(),
        )
    }

    fn popup(&self, v: &mut Viewport, window: &mut Window, cx: &mut Context<Viewport>) -> Option<AnyElement> {
        let Some(shown) = self.typed_values(v) else {
            self.typing.borrow_mut().last = None;
            let held = std::mem::take(&mut self.typing.borrow_mut().held);
            let fields = self.typing.borrow().fields.clone();
            if held && fields.is_some_and(|f| f.iter().any(|i| i.focus_handle(cx).is_focused(window))) {
                window.blur(cx);
            }
            return None;
        };
        let fields = self.popup_fields(window, cx);
        let dragging = self.moving.borrow().is_some();
        let (rewrite, focus, problem, last) = {
            let mut t = self.typing.borrow_mut();
            let last = t.last.as_ref().map(|l| l.handle);
            (std::mem::take(&mut t.rewrite), std::mem::take(&mut t.focus), t.problem.clone(), last)
        };
        for (input, text) in fields.iter().zip(&shown) {
            let held = input.focus_handle(cx).is_focused(window);
            if (!held || dragging || rewrite) && input.read(cx).value() != text.as_str() {
                input.update(cx, |i, cx| i.set_value(text.clone(), window, cx));
            }
        }
        if let Some(i) = last.map(field_of).filter(|_| focus || rewrite) {
            let input = fields[i].clone();
            window.defer(cx, move |window, cx| {
                input.update(cx, |i, cx| {
                    i.focus(window, cx);
                    i.select_all(window, cx);
                })
            });
        }
        self.typing.borrow_mut().held = fields.iter().any(|i| i.focus_handle(cx).is_focused(window));
        let (_, f) = self.running(v)?;
        let id = self.session.borrow().selected.clone()?;
        let c = v.window_point(form::centre(&picked(v, &f, &id)?).as_vec3())?;
        let mut popup =
            ValuePopup::new(format!("organic:{id}")).at(Some(point(c.x + px(CUBE_PX + S_4), c.y - px(S_4))));
        for (i, input) in fields.iter().enumerate() {
            popup = popup.field(Field::new(i18n::t(LABELS[i]), UNITS[i]).input(input.clone()));
        }
        let t = cx.theme().clone();
        let (ok, cancel) = (cx.entity().downgrade(), cx.entity().downgrade());
        let (me_ok, me_cancel) = (self.me.clone(), self.me.clone());
        Some(popup.problem(problem.map(SharedString::from)).render(
            &t,
            window,
            cx,
            move |_, cx| {
                let Some(me) = me_ok.upgrade() else { return };
                let _ = ok.update(cx, |v, cx| me.enter_all(v, cx));
            },
            move |_, cx| {
                let Some(me) = me_cancel.upgrade() else { return };
                me.close_typing();
                let _ = cancel.update(cx, |_, cx| cx.notify());
            },
        ))
    }

    fn key(&self, ks: &Keystroke, _: &mut Viewport, window: &mut Window, cx: &mut Context<Viewport>) -> bool {
        let Some(fields) = self.typing.borrow().fields.clone() else { return false };
        let at = fields.iter().position(|i| i.focus_handle(cx).is_focused(window));
        let m = ks.modifiers;
        if at.is_none() || ks.key != "tab" || m.control || m.alt || m.platform {
            return false;
        }
        let Some(next) = value_popup::walk(fields.len(), at, m.shift) else { return false };
        fields[next].update(cx, |i, cx| {
            i.focus(window, cx);
            i.select_all(window, cx);
        });
        cx.stop_propagation();
        true
    }

    fn escape(&self, v: &mut Viewport, cx: &mut Context<Viewport>) -> bool {
        if self.typed_values(v).is_none() {
            return false;
        }
        self.close_typing();
        cx.notify();
        true
    }
}

fn square(window: &mut Window, c: Point<Pixels>, h: f32, color: Hsla) {
    let mut path = PathBuilder::fill();
    path.move_to(point(c.x - px(h), c.y - px(h)));
    path.line_to(point(c.x + px(h), c.y - px(h)));
    path.line_to(point(c.x + px(h), c.y + px(h)));
    path.line_to(point(c.x - px(h), c.y + px(h)));
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn dot(window: &mut Window, c: Point<Pixels>, r: f32, color: Hsla) {
    let mut path = PathBuilder::fill();
    for k in 0..16 {
        let a = k as f32 / 16. * std::f32::consts::TAU;
        let p = point(c.x + px(r * a.cos()), c.y + px(r * a.sin()));
        if k == 0 {
            path.move_to(p);
        } else {
            path.line_to(p);
        }
    }
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// NodePanel.vue's lists: the nodes to pick or remove, the chains to remove and whether a new node links on. The
/// values, the blend, the operation and OK live in the tool card.
pub struct Panel {
    viewport: Entity<Viewport>,
    nodes: std::rc::Rc<Nodes>,
}

impl Panel {
    pub fn new(viewport: Entity<Viewport>, nodes: std::rc::Rc<Nodes>, cx: &mut Context<Self>) -> Self {
        cx.observe(&viewport, |_, _, cx| cx.notify()).detach();
        Self { viewport, nodes }
    }
}

impl Render for Panel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !crate::plugins::enabled(cx, super::ID) {
            return div().into_any_element();
        }
        let Some((fid, f)) = self.nodes.running(self.viewport.read(cx)) else { return div().into_any_element() };
        // With no node yet the hint to place one says it, not the geometry's error.
        let issue = self.viewport.read(cx).feature_issues().iter().find(|i| i.feature_id == fid && !i.warning);
        let error = match form::nodes(&f).is_empty() {
            true => None,
            false => issue.map(|i| super::issue_text(&i.message)).or_else(|| form::problem(&f).map(i18n::t)),
        };
        let title = if self.nodes.editing.get() { "organic.panel.titleEdit" } else { "organic.panel.title" };
        let t = cx.theme().clone();
        let t = &t;
        let selected = self.nodes.session.borrow().selected.clone();
        let link_new = self.nodes.session.borrow().link_new;
        let section = |label: &str| {
            text(t, FS_MICRO).font_weight(W_SEMIBOLD).text_color(t.text_mute).mt(px(S_2)).child(label.to_owned())
        };
        let mut body = div().id("organic-panel-body").flex().flex_col().gap(px(S_1)).min_h_0().overflow_y_scroll();
        let nodes = form::nodes(&f);
        if nodes.is_empty() {
            body = body.child(text(t, FS_SMALL).text_color(t.text_mute).child(i18n::t("organic.panel.placeFirst")));
        } else {
            body = body.child(section(&i18n::t("organic.panel.nodes")));
        }
        if let Some(e) = error {
            body = body.child(text(t, FS_SMALL).text_color(t.error).child(e));
        }
        for n in nodes {
            let Some(id) = form::id_of(n).map(str::to_owned) else { continue };
            let picked = selected.as_deref() == Some(id.as_str());
            let (pick, gone) = (id.clone(), id.clone());
            let nodes_pick = self.nodes.clone();
            let nodes_gone = self.nodes.clone();
            let (vp, vg) = (self.viewport.clone(), self.viewport.clone());
            body = body.child(
                div()
                    .id(SharedString::from(format!("organic-node-{id}")))
                    .flex()
                    .items_center()
                    .gap(px(S_2))
                    .px(px(S_2))
                    .rounded(px(R_SM))
                    .when(picked, |d| d.bg(t.accent_tint))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        nodes_pick.session.borrow_mut().selected = Some(pick.clone());
                        vp.update(cx, |_, cx| cx.notify());
                    })
                    .child(text(t, FS_SMALL).child(id.clone()))
                    .child(text(t, FS_MICRO).flex_1().text_color(t.text_mute).child(form::size_text(n)))
                    .child(
                        icon_button(
                            t,
                            SharedString::from(format!("organic-node-x-{id}")),
                            "close",
                            20.,
                            12.,
                            t.text_mute,
                        )
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            let id = gone.clone();
                            let nodes = nodes_gone.clone();
                            vg.update(cx, |v, cx| nodes.remove_node(&id, v, cx));
                        }),
                    ),
            );
        }
        let chains = form::chains(&f);
        if !chains.is_empty() {
            body = body.child(section(&i18n::t("organic.panel.chains")));
        }
        for (i, c) in chains.iter().enumerate() {
            let nodes = self.nodes.clone();
            let vc = self.viewport.clone();
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(S_2))
                    .px(px(S_2))
                    .child(text(t, FS_SMALL).flex_1().child(c.join(" \u{2192} ")))
                    .child(
                        icon_button(
                            t,
                            SharedString::from(format!("organic-chain-x-{i}")),
                            "close",
                            20.,
                            12.,
                            t.text_mute,
                        )
                        .on_click(move |_, _, cx| {
                            let nodes = nodes.clone();
                            vc.update(cx, |v, cx| nodes.remove_chain(i, v, cx));
                        }),
                    ),
            );
        }
        let toggle = self.nodes.clone();
        let vt = self.viewport.clone();
        body = body.child(
            div()
                .id("organic-link-new")
                .mt(px(S_2))
                .flex()
                .items_center()
                .gap(px(S_2))
                .cursor_pointer()
                .on_click(move |_, _, cx| {
                    let on = !toggle.session.borrow().link_new;
                    toggle.session.borrow_mut().link_new = on;
                    vt.update(cx, |_, cx| cx.notify());
                })
                .child(
                    div()
                        .size(px(12.))
                        .rounded(px(R_SM))
                        .border_1()
                        .border_color(t.control_edge)
                        .when(link_new, |d| d.bg(t.accent)),
                )
                .child(text(t, FS_SMALL).child(i18n::t("organic.panel.linkNew"))),
        );
        div()
            .absolute()
            .top(px(56.))
            .left(px(470.))
            .w(px(260.))
            .max_h(px(420.))
            .flex()
            .flex_col()
            .child(
                solid_card(t)
                    .occlude()
                    .max_h_full()
                    .min_h_0()
                    .p(px(S_4))
                    .gap(px(S_1))
                    .child(text(t, FS_SMALL).font_weight(W_SEMIBOLD).text_color(t.accent_hot).child(i18n::t(title)))
                    .child(body),
            )
            .into_any_element()
    }
}
