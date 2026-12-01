//! nodeTool.ts and NodePanel.vue on the view: the presses session.rs reads, the edits they make, the overlay of dots,
//! spines, the dashed frame, the picked node's rings, arrows and size, and the panel of nodes and chains.

use std::cell::RefCell;

use glam::{DVec3, Vec2, Vec3};
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use serde_json::{Map, Value};

use super::form;
use super::session::{self, Click, Drag, Grab, Session};
use crate::i18n;
use crate::theme::{ActiveTheme as _, FS_MICRO, FS_SMALL, S_1, S_2, S_4, W_SEMIBOLD};
use crate::tools;
use crate::ui::{icon_button, solid_card, text};
use crate::viewport::plugin_view::{Pointer, ViewHook};
use crate::viewport::Viewport;

const DOT_PX: f32 = 6.;
const ARROW_PX: f32 = 56.;
const ARROW_HIT_PX: f32 = 6.;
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

/// The picked node's arrows along its own axes, as screen segments.
fn arrows(v: &Viewport, n: &Value) -> Vec<(Vec2, Vec2)> {
    let c = form::centre(n);
    let k = f64::from(v.world_per_px_at(c.as_vec3()) * ARROW_PX);
    let Some(a) = v.window_point(c.as_vec3()) else { return Vec::new() };
    form::axes(n).iter().filter_map(|dir| Some((v2(a), v2(v.window_point((c + *dir * k).as_vec3())?)))).collect()
}

pub(super) fn arrow_at(arrows: &[(Vec2, Vec2)], at: Vec2) -> Option<usize> {
    arrows
        .iter()
        .enumerate()
        .map(|(i, (a, b))| {
            let ab = *b - *a;
            let t = ((at - *a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0., 1.);
            (i, at.distance(*a + ab * t), t)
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
}

#[derive(Default)]
pub struct Nodes {
    pub session: RefCell<Session>,
    moving: RefCell<Option<Moving>>,
    /// The feature this tool's own run works on, so a run another route starts on a node body is left alone.
    run: RefCell<Option<String>>,
}

impl Nodes {
    /// A fresh run of the tool on `id`, picking nothing.
    pub fn started(&self, id: Option<String>) {
        *self.run.borrow_mut() = id;
        self.reset();
    }

    /// The running tool's node body, as its id and values, its pick dropped when that node is gone.
    pub fn running(&self, v: &Viewport) -> Option<(String, Map<String, Value>)> {
        let (fid, f) = running(v).filter(|(fid, _)| self.run.borrow().as_deref() == Some(fid.as_str()))?;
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
            Grab::Axis(_) => match self.session.borrow().selected.clone() {
                Some(id) => id,
                None => return,
            },
            Grab::Empty => return,
        };
        let Some(n) = form::node(&f, &id) else { return };
        let c = form::centre(n);
        self.session.borrow_mut().selected = Some(id.clone());
        let moving = match grab {
            Grab::Axis(a) => {
                let dir = form::axes(n)[a];
                let Some(t0) = session::axis_param(o, d, c, dir) else { return };
                Moving::Axis { id, dir, from: c, t0 }
            }
            _ => {
                let normal = d3(v.look_dir());
                let grabbed = session::plane_hit(o, d, normal, c).unwrap_or(c);
                Moving::Plane { id, normal, offset: c - grabbed, through: c }
            }
        };
        *self.moving.borrow_mut() = Some(moving);
    }

    fn drag_to(&self, at: Vec2, v: &mut Viewport, fid: &str, mut f: Map<String, Value>, cx: &mut Context<Viewport>) {
        let (o, d) = ray(v, at);
        let (id, to) = match &*self.moving.borrow() {
            Some(Moving::Plane { id, normal, offset, through }) => {
                let Some(hit) = session::plane_hit(o, d, *normal, *through) else { return };
                (id.clone(), hit + *offset)
            }
            Some(Moving::Axis { id, dir, from, t0 }) => {
                let Some(t) = session::axis_param(o, d, *from, *dir) else { return };
                (id.clone(), *from + dir.normalize_or_zero() * (t - t0))
            }
            None => return,
        };
        let Some(n) = form::node(&f, &id).cloned() else { return };
        form::move_node(&mut f, &id, to, &|k| n.get(k).is_some_and(Value::is_string));
        put(v, fid.to_owned(), f, cx);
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
                let axis = selected.and_then(|id| form::node(&f, &id).map(|n| arrow_at(&arrows(v, n), at))).flatten();
                self.session.borrow_mut().press(at, node, axis, shift, alt);
                true
            }
            Pointer::Move => {
                let drag = self.session.borrow_mut().moved(at);
                match drag {
                    Some(Drag::Begin(g)) => {
                        self.begin(g, v, &fid, f, cx);
                        if let Some((fid, f)) = self.running(v) {
                            self.drag_to(at, v, &fid, f, cx);
                        }
                    }
                    Some(Drag::To(p)) => self.drag_to(p, v, &fid, f, cx),
                    None => return self.session.borrow().pressed_at().is_some(),
                }
                true
            }
            Pointer::Up => {
                if self.session.borrow().pressed_at().is_none() {
                    return false;
                }
                self.moving.borrow_mut().take();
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

        if let Some(n) = selected.as_deref().and_then(|id| form::node(&f, id)) {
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
            for ((a, b), color) in arrows(v, n).into_iter().zip(AXIS_COLORS) {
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
                .rounded_sm()
                .bg(rgba(0x15131cd9))
                .text_size(px(12.))
                .text_color(rgb(0xf2f0f7))
                .whitespace_nowrap()
                .child(form::size_text(n))
                .into_any_element(),
        )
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
        let Some((_, f)) = self.nodes.running(self.viewport.read(cx)) else { return div().into_any_element() };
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
                    .rounded_sm()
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
                        .rounded_sm()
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
                    .child(
                        text(t, FS_SMALL)
                            .font_weight(W_SEMIBOLD)
                            .text_color(t.accent_hot)
                            .child(i18n::t("organic.panel.title")),
                    )
                    .child(body),
            )
            .into_any_element()
    }
}
