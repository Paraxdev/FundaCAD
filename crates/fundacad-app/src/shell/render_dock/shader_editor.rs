//! The Shader Editor: the picked material as a node graph over the lower part of the stage, the same material the
//! Material tab shows as fields. Middle drag pans, the wheel zooms, Home frames all, Shift+A adds, X or Delete
//! deletes, M mutes, a drag from a socket links, a drag off a linked input unlinks and Ctrl+right drag cuts.

#[cfg(test)]
#[path = "shader_editor_tests.rs"]
mod tests;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use serde_json::{json, Value};

use super::Shell;
use crate::i18n::t as t_;
use crate::theme::{Rgb, Theme, FLOAT_CHIP_RADIUS, FS_SMALL, R_SM, S_0, S_1, S_2, S_3};
use crate::ui::colour_picker::ColourPicker;
use crate::ui::{solid_card, text};
use crate::viewport::material::{self, Colour, Finish};
use crate::viewport::shader_graph::layout::{self, Hit, Row};
use crate::viewport::shader_graph::{self, Convert, Edit, Graph, Node, Param, Socket, OUTPUT, PRINCIPLED};
use crate::viewport::Viewport;

pub const MIN_ZOOM: f32 = 0.3;
pub const MAX_ZOOM: f32 = 2.5;
const WHEEL_LINE: f32 = 20.0;
const CUT_W: f32 = 1.5;
const DASH: (f32, f32) = (5.0, 4.0);
const BAR_H: f32 = 16.0;
const RAMP_H: f32 = 14.0;
const INSET: f32 = 6.0;
const ROW_PAD: f32 = 8.0;
const CORNER: f32 = 6.0;
const MENU_W: f32 = 200.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Drag {
    #[default]
    None,
    Pan(Point<Pixels>),
    /// The selection follows the pointer from `start`, each node from where it was when the drag began.
    Nodes {
        start: (f32, f32),
        from: Vec<(String, (f32, f32))>,
    },
    /// From an output to an input, or back from an input to an output, `at` in graph units.
    Link {
        from: Option<String>,
        to: Option<(String, String)>,
        at: (f32, f32),
    },
    Cut(Vec<(f32, f32)>),
    Value {
        node: String,
        key: String,
        lo: f32,
        hi: f32,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    pub at: (f32, f32),
    pub query: String,
    pub pick: usize,
}

#[derive(Clone, Debug)]
pub struct Editor {
    pub material: Option<String>,
    /// Where the graph's origin sits in the editor area, in pixels.
    pub pan: (f32, f32),
    pub zoom: f32,
    pub selected: Vec<String>,
    pub drag: Drag,
    pub menu: Option<Menu>,
    pub mouse: (f32, f32),
    pub hovered: bool,
    pub shown: bool,
    pub frame_next: bool,
    pub area: Bounds<Pixels>,
}

impl Default for Editor {
    fn default() -> Self {
        Editor {
            material: None,
            pan: (0.0, 0.0),
            zoom: 1.0,
            selected: vec![],
            drag: Drag::None,
            menu: None,
            mouse: (0.0, 0.0),
            hovered: false,
            shown: false,
            frame_next: false,
            area: Bounds::default(),
        }
    }
}

impl Global for Editor {}

impl Editor {
    pub fn to_graph(&self, p: (f32, f32)) -> (f32, f32) {
        ((p.0 - self.pan.0) / self.zoom, (p.1 - self.pan.1) / self.zoom)
    }

    pub fn to_area(&self, g: (f32, f32)) -> (f32, f32) {
        (self.pan.0 + g.0 * self.zoom, self.pan.1 + g.1 * self.zoom)
    }

    /// Zooms by `factor` keeping the graph point under `at` (area pixels) in place.
    pub fn zoom_at(&mut self, at: (f32, f32), factor: f32) {
        let g = self.to_graph(at);
        self.zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        self.pan = (at.0 - g.0 * self.zoom, at.1 - g.1 * self.zoom);
    }

    /// Fits every node in an area of `size`, never above 1:1.
    pub fn frame(&mut self, g: &Graph, size: (f32, f32)) {
        let Some((x, y, w, h)) = layout::bounds(g) else { return };
        let margin = 40.0;
        let fit = ((size.0 - 2.0 * margin) / w).min((size.1 - 2.0 * margin) / h);
        self.zoom = fit.clamp(MIN_ZOOM, 1.0);
        self.pan = (size.0 / 2.0 - (x + w / 2.0) * self.zoom, size.1 / 2.0 - (y + h / 2.0) * self.zoom);
    }

    fn local(&self, p: Point<Pixels>) -> (f32, f32) {
        ((p.x - self.area.origin.x).as_f32(), (p.y - self.area.origin.y).as_f32())
    }
}

/// Opens the editor on `material`, framing its graph on the next frame.
pub fn open(material: String, cx: &mut App) {
    let e = cx.default_global::<Editor>();
    if e.material.as_deref() != Some(material.as_str()) {
        e.selected.clear();
        e.frame_next = true;
    }
    e.material = Some(material);
    e.menu = None;
    cx.refresh_windows();
}

/// The editor left the screen, so nothing it opened may keep the keys.
fn hide(e: &mut Editor) {
    e.shown = false;
    e.hovered = false;
    e.menu = None;
    e.drag = Drag::None;
}

pub fn close(cx: &mut App) {
    let e = cx.default_global::<Editor>();
    e.material = None;
    e.menu = None;
    e.drag = Drag::None;
    cx.refresh_windows();
}

/// Whether the editor takes the plain keys, so the shortcut table lets them through as it does for a focused field.
pub fn wants_keys(cx: &App) -> bool {
    cx.try_global::<Editor>().is_some_and(|e| e.shown && e.material.is_some() && (e.hovered || e.menu.is_some()))
}

fn graph_of(vp: &Entity<Viewport>, material: &str, cx: &App) -> Option<(Graph, Finish)> {
    let v = vp.read(cx);
    let doc = v.doc();
    let lib = material::library(doc);
    let m = lib.iter().find(|m| material::id_of(m) == Some(material))?;
    Some((Graph::of_material(m), material::finish_of(m)?))
}

/// One graph edit as an undo step; a `fold` key folds a drag's writes into one step.
pub fn edit(vp: &Entity<Viewport>, material: &str, e: Edit, fold: Option<String>, cx: &mut App) {
    let id = material.to_string();
    vp.update(cx, |v, cx| {
        let key = fold.map(|k| format!("graph:{id}:{k}"));
        let label = Some(t_("shader.title"));
        let edited = v.edit_step(key, label, move |d| shader_graph::apply(d, &id, &e), cx);
        if let Err(err) = edited {
            log::warn!("shader graph: not edited: {err}");
        }
    });
}

fn close_step(vp: &Entity<Viewport>, cx: &mut App) {
    vp.update(cx, |v, _| v.close_step());
}

/// A Principled BSDF input written to the material field it stands for, as the Material tab writes it.
pub fn set_principled(vp: &Entity<Viewport>, material: &str, key: &str, value: f32, cx: &mut App) {
    let Some(doc_key) = shader_graph::principled_doc_key(key) else { return };
    let (id, key) = (material.to_string(), key.to_string());
    vp.update(cx, |v, cx| {
        let fold = Some(format!("material:{id}:{doc_key}"));
        let write = move |d: &mut material::Doc| shader_graph::set_principled(d, &id, &key, value);
        if let Err(e) = v.edit_step(fold, Some(t_("render.tab.material")), write, cx) {
            log::warn!("shader graph: {doc_key} not set: {e}");
        }
    });
}

fn set_base_colour(vp: &Entity<Viewport>, material: &str, which: Colour, rgb: u32, done: bool, cx: &mut App) {
    let id = material.to_string();
    vp.update(cx, |v, cx| {
        let fold = Some(format!("material:{id}:{}", which.key()));
        let edited = v.edit_step(
            fold,
            Some(t_("render.tab.material")),
            move |d| material::set_colour(d, &id, which, Some(rgb)),
            cx,
        );
        if let Err(e) = edited {
            log::warn!("shader graph: colour not set: {e}");
        }
        if done {
            v.close_step();
        }
    });
}

/// A param written to the graph, from the editor or the Material tab's sub panels.
pub fn set_param(vp: &Entity<Viewport>, material: &str, node: &str, key: &str, value: Value, cx: &mut App) {
    let e = Edit::Param { id: node.into(), key: key.into(), value };
    edit(vp, material, e, Some(format!("{node}:{key}")), cx);
}

/// The value a press at `x` (graph units) sets on a slider row of `n`, snapped to hundredths.
pub fn slider_value(n: &Node, x: f32, lo: f32, hi: f32) -> f32 {
    let (x0, w) = (n.pos.0 + 8.0, layout::width(n) - 16.0);
    let frac = ((x - x0) / w).clamp(0.0, 1.0);
    ((lo + frac * (hi - lo)) * 100.0).round() / 100.0
}

/// The range of a float row, None for a row that is not a slider.
pub fn slider_range(n: &Node, row: &Row) -> Option<(f32, f32)> {
    match row {
        Row::Param(key) => n.spec()?.params.iter().find(|p| p.0 == *key).and_then(|p| match p.1 {
            Param::Float { lo, hi, .. } => Some((lo, hi)),
            _ => None,
        }),
        Row::Input(key) => {
            let i = n.input(key)?;
            (i.socket == Socket::Float && !n.links.contains_key(*key)).then_some((i.lo, i.hi))
        }
        Row::Output => None,
    }
}

fn write_value(vp: &Entity<Viewport>, material: &str, n: &Node, key: &str, v: f32, cx: &mut App) {
    if n.kind == PRINCIPLED {
        set_principled(vp, material, key, v, cx);
    } else {
        set_param(vp, material, &n.id, key, shader_graph::rounded(v), cx);
    }
}

fn select(e: &mut Editor, id: &str, add: bool) {
    if add {
        if let Some(k) = e.selected.iter().position(|s| s == id) {
            e.selected.remove(k);
        } else {
            e.selected.push(id.into());
        }
    } else if !e.selected.iter().any(|s| s == id) {
        e.selected = vec![id.into()];
    }
}

fn on_down(ev: &MouseDownEvent, vp: &Entity<Viewport>, cx: &mut App) {
    if crate::ui::colour_picker::any_open(cx) {
        return;
    }
    let Some(material) = cx.try_global::<Editor>().and_then(|e| e.material.clone()) else { return };
    let Some((g, _)) = graph_of(vp, &material, cx) else { return };
    let e = cx.global::<Editor>().clone();
    let local = e.local(ev.position);
    let p = e.to_graph(local);
    let mut next = e.clone();
    next.menu = None;
    // Note: a Material tab slider leaves its step open, Esc on this drag must not take that one back.
    if ev.button == MouseButton::Left {
        close_step(vp, cx);
    }
    match ev.button {
        MouseButton::Middle => next.drag = Drag::Pan(ev.position),
        MouseButton::Right if ev.modifiers.control => next.drag = Drag::Cut(vec![p]),
        MouseButton::Left => match layout::hit(&g, p) {
            Hit::Output(id) => next.drag = Drag::Link { from: Some(id), to: None, at: p },
            Hit::Input(id, input) => {
                let n = g.node(&id);
                let fed = n.filter(|n| !n.legacy(&input)).and_then(|n| n.links.get(&input)).cloned();
                if let Some(from) = fed {
                    edit(vp, &material, Edit::Unlink { to: id, input }, Some("relink".into()), cx);
                    next.drag = Drag::Link { from: Some(from), to: None, at: p };
                } else {
                    next.drag = Drag::Link { from: None, to: Some((id, input)), at: p };
                }
            }
            Hit::Row(id, row) => {
                let n = g.node(&id).expect("hit");
                select(&mut next, &id, false);
                if let Some((lo, hi)) = slider_range(n, &row) {
                    let key = match row {
                        Row::Param(k) | Row::Input(k) => k.to_string(),
                        Row::Output => unreachable!(),
                    };
                    write_value(vp, &material, n, &key, slider_value(n, p.0, lo, hi), cx);
                    next.drag = Drag::Value { node: id, key, lo, hi };
                } else if let Row::Param(key) = row {
                    let choice = n.spec().and_then(|s| s.params.iter().find(|q| q.0 == key)).map(|q| q.1);
                    if let Some(Param::Choice(options)) = choice {
                        let now = n.text(key).and_then(|v| options.iter().position(|o| *o == v)).unwrap_or(0);
                        set_param(vp, &material, &id, key, json!(options[(now + 1) % options.len()]), cx);
                        close_step(vp, cx);
                    } else if !matches!(choice, Some(Param::Colour(_))) {
                        next.drag = node_drag(&g, &next.selected, p);
                    }
                } else if !matches!(row, Row::Input(k) if n.input(k).is_some_and(|i| i.socket == Socket::Color)) {
                    next.drag = node_drag(&g, &next.selected, p);
                }
            }
            Hit::Header(id) => {
                select(&mut next, &id, ev.modifiers.shift);
                next.drag = node_drag(&g, &next.selected, p);
            }
            Hit::None => {
                if !ev.modifiers.shift {
                    next.selected.clear();
                }
            }
        },
        _ => {}
    }
    *cx.global_mut::<Editor>() = next;
    cx.refresh_windows();
}

fn node_drag(g: &Graph, selected: &[String], start: (f32, f32)) -> Drag {
    let from = selected.iter().filter_map(|id| g.node(id).map(|n| (id.clone(), n.pos))).collect();
    Drag::Nodes { start, from }
}

fn on_move(ev: &MouseMoveEvent, vp: &Entity<Viewport>, cx: &mut App) {
    let Some(e) = cx.try_global::<Editor>().cloned() else { return };
    let Some(material) = e.material.clone() else { return };
    let local = e.local(ev.position);
    let hovered = e.area.contains(&ev.position);
    let p = e.to_graph(local);
    let mut next = e.clone();
    next.mouse = local;
    next.hovered = hovered;
    match &e.drag {
        Drag::None => {
            if hovered != e.hovered {
                *cx.global_mut::<Editor>() = next;
                cx.refresh_windows();
            } else {
                cx.global_mut::<Editor>().mouse = local;
            }
            return;
        }
        Drag::Pan(last) => {
            let d = ev.position - *last;
            next.pan = (e.pan.0 + d.x.as_f32(), e.pan.1 + d.y.as_f32());
            next.drag = Drag::Pan(ev.position);
        }
        Drag::Nodes { start, from } => {
            let by = (p.0 - start.0, p.1 - start.1);
            if !from.is_empty() {
                let at = from.iter().map(|(id, (x, y))| (id.clone(), (x + by.0, y + by.1))).collect();
                edit(vp, &material, Edit::Place(at), Some("move".into()), cx);
            }
        }
        Drag::Link { from, to, .. } => next.drag = Drag::Link { from: from.clone(), to: to.clone(), at: p },
        Drag::Cut(points) => {
            let mut points = points.clone();
            points.push(p);
            next.drag = Drag::Cut(points);
        }
        Drag::Value { node, key, lo, hi } => {
            if let Some((g, _)) = graph_of(vp, &material, cx) {
                if let Some(n) = g.node(node) {
                    write_value(vp, &material, n, key, slider_value(n, p.0, *lo, *hi), cx);
                }
            }
        }
    }
    *cx.global_mut::<Editor>() = next;
    cx.refresh_windows();
}

fn on_up(ev: &MouseUpEvent, vp: &Entity<Viewport>, cx: &mut App) {
    let Some(e) = cx.try_global::<Editor>().cloned() else { return };
    let Some(material) = e.material.clone() else { return };
    if e.drag == Drag::None {
        return;
    }
    let p = e.to_graph(e.local(ev.position));
    match &e.drag {
        Drag::Link { from, to, .. } => {
            if let Some((g, _)) = graph_of(vp, &material, cx) {
                let link = match (from, to, layout::hit(&g, p)) {
                    (Some(from), None, Hit::Input(to, input)) => Some((from.clone(), to, input)),
                    (None, Some((to, input)), Hit::Output(from)) => Some((from, to.clone(), input.clone())),
                    _ => None,
                };
                if let Some((from, to, input)) = link.filter(|(f, t, i)| g.can_link(f, t, i).is_ok()) {
                    edit(vp, &material, Edit::Link { from, to, input }, Some("relink".into()), cx);
                }
            }
        }
        Drag::Cut(points) => {
            if let Some((g, _)) = graph_of(vp, &material, cx) {
                let hit = layout::crossing(&g, points);
                if !hit.is_empty() {
                    edit(vp, &material, Edit::Cut(hit), None, cx);
                }
            }
        }
        _ => {}
    }
    close_step(vp, cx);
    cx.global_mut::<Editor>().drag = Drag::None;
    cx.refresh_windows();
}

fn on_wheel(ev: &ScrollEvent, cx: &mut App) {
    let e = cx.default_global::<Editor>();
    let dy = ev.delta.pixel_delta(px(WHEEL_LINE)).y.as_f32();
    if dy == 0.0 {
        return;
    }
    let at = e.local(ev.position);
    e.zoom_at(at, if dy > 0.0 { 1.1 } else { 1.0 / 1.1 });
    cx.refresh_windows();
}

fn add_from_menu(vp: &Entity<Viewport>, kind: &str, cx: &mut App) {
    let Some(e) = cx.try_global::<Editor>().cloned() else { return };
    let (Some(material), Some(menu)) = (e.material.clone(), e.menu.clone()) else { return };
    let Some((g, _)) = graph_of(vp, &material, cx) else { return };
    let id = g.next_id(kind);
    edit(vp, &material, Edit::Add { kind: kind.into(), pos: menu.at }, None, cx);
    let e = cx.global_mut::<Editor>();
    e.menu = None;
    e.selected = vec![id];
    cx.refresh_windows();
}

pub fn node_name(kind: &str) -> String {
    t_(&format!("shader.node.{kind}"))
}

fn menu_items(query: &str) -> Vec<&'static str> {
    shader_graph::search(query, node_name)
}

/// Whether a text field or dialog holds the keys. The workspace root adds Input itself while the editor wants keys,
/// so only deeper contexts count.
pub fn typed_elsewhere(stack: &[KeyContext]) -> bool {
    stack.iter().any(|c| !c.contains("Workspace") && (c.contains("Input") || c.contains(crate::commands::MODAL)))
}

/// The editor's keys while the pointer is over it, or while its add menu is open. True when used.
pub fn key(ks: &Keystroke, stack: &[KeyContext], vp: &Entity<Viewport>, cx: &mut App) -> bool {
    let Some(e) = cx.try_global::<Editor>().cloned() else { return false };
    let Some(material) = e.material.clone().filter(|_| e.shown) else { return false };
    if typed_elsewhere(stack) {
        return false;
    }
    let m = &ks.modifiers;
    if let Some(menu) = e.menu.clone() {
        let items = menu_items(&menu.query);
        let mut next = menu.clone();
        match ks.key.as_str() {
            "escape" => {
                cx.global_mut::<Editor>().menu = None;
                cx.refresh_windows();
                return true;
            }
            "enter" => {
                if let Some(kind) = items.get(menu.pick) {
                    add_from_menu(vp, kind, cx);
                }
                return true;
            }
            "up" => next.pick = menu.pick.saturating_sub(1),
            "down" => next.pick = (menu.pick + 1).min(items.len().saturating_sub(1)),
            "backspace" => {
                next.query.pop();
                next.pick = 0;
            }
            _ => match ks.key_char.as_deref().filter(|_| !m.control && !m.alt && !m.platform) {
                Some(c) if c.chars().all(|c| !c.is_control()) => {
                    next.query.push_str(c);
                    next.pick = 0;
                }
                _ => return false,
            },
        }
        cx.global_mut::<Editor>().menu = Some(next);
        cx.refresh_windows();
        return true;
    }
    if !e.hovered || m.control || m.alt || m.platform {
        return false;
    }
    match (ks.key.as_str(), m.shift) {
        ("a", true) => {
            let at = e.to_graph(e.mouse);
            cx.global_mut::<Editor>().menu = Some(Menu { at, query: String::new(), pick: 0 });
        }
        ("x" | "delete", false) => {
            if !e.selected.is_empty() {
                edit(vp, &material, Edit::Delete(e.selected.clone()), None, cx);
                cx.global_mut::<Editor>().selected.clear();
            }
        }
        ("m", false) => {
            if !e.selected.is_empty() {
                edit(vp, &material, Edit::Mute(e.selected.clone()), None, cx);
            }
        }
        ("home", false) => {
            if let Some((g, _)) = graph_of(vp, &material, cx) {
                let size = (e.area.size.width.as_f32(), e.area.size.height.as_f32());
                cx.global_mut::<Editor>().frame(&g, size);
            }
        }
        ("escape", false) if e.drag != Drag::None => {
            if matches!(e.drag, Drag::Nodes { .. } | Drag::Value { .. } | Drag::Link { .. }) {
                vp.update(cx, |v, cx| v.revert_step("graph:", cx) || v.revert_step("material:", cx));
            }
            close_step(vp, cx);
            cx.global_mut::<Editor>().drag = Drag::None;
        }
        _ => return false,
    }
    cx.refresh_windows();
    true
}

pub fn socket_colour(s: Socket) -> Rgb {
    match s {
        Socket::Float => Rgb::hex(0xa1a1a1),
        Socket::Color => Rgb::hex(0xc7c729),
        Socket::Vector => Rgb::hex(0x6363c7),
        Socket::Shader => Rgb::hex(0x63c763),
    }
}

fn header_colour(kind: &str) -> Rgb {
    match kind {
        PRINCIPLED => Rgb::hex(0x2b6b45),
        OUTPUT => Rgb::hex(0x7a2e2e),
        "noise" | "voronoi" | "wave" | "scratches" | "brushed" => Rgb::hex(0x8a5a26),
        "colorramp" | "ramp" | "rgb" | "mix" => Rgb::hex(0x6b6324),
        "bump" => Rgb::hex(0x443f8f),
        _ => Rgb::hex(0x2f5a80),
    }
}

fn output_label(s: Socket) -> String {
    t_(match s {
        Socket::Float => "shader.out.fac",
        Socket::Color => "shader.out.color",
        Socket::Vector => "shader.out.normal",
        Socket::Shader => "shader.out.bsdf",
    })
}

pub fn input_label(key: &str) -> String {
    t_(&format!("shader.in.{key}"))
}

/// The line naming the inputs the renderers leave undrawn, None when they draw all of the graph.
pub fn not_drawn(g: &Graph) -> Option<String> {
    let (_, skipped) = crate::viewport::shader_program::compile_report(g);
    let mut names: Vec<String> = Vec::new();
    for label in skipped.iter().map(|k| input_label(k)) {
        if !names.contains(&label) {
            names.push(label);
        }
    }
    (!names.is_empty()).then(|| crate::i18n::t_with("shader.notDrawn", &[("inputs", names.join(", ").into())]))
}

fn paint_links(g: &Graph, e: &Editor, origin: Point<Pixels>, window: &mut Window) {
    let at = |p: (f32, f32)| {
        let a = e.to_area(p);
        point(origin.x + px(a.0), origin.y + px(a.1))
    };
    let noodle = |a: (f32, f32), b: (f32, f32), colour: Rgb, width: f32, window: &mut Window| {
        let (c1, c2) = layout::controls(a, b);
        let mut path = PathBuilder::stroke(px(width));
        path.move_to(at(a));
        path.cubic_bezier_to(at(b), at(c1), at(c2));
        if let Ok(path) = path.build() {
            window.paint_path(path, Hsla::from(colour));
        }
    };
    let width = (2.0 * e.zoom).max(1.0);
    for (from, to, input) in g.links() {
        let (Some(a), Some(b)) = (g.node(&from), g.node(&to)) else { continue };
        let (Some(pa), Some(pb)) = (layout::output_socket(a), layout::input_socket(b, &input)) else { continue };
        let colour = socket_colour(a.output().unwrap_or(Socket::Float));
        let fade = |c: Rgb| if a.muted { c.alpha(0.35) } else { c };
        let into = b.input(&input).map(|i| socket_colour(i.socket));
        match into.filter(|_| g.link_conversion(&to, &input).is_some_and(|c| c != Convert::Same)) {
            Some(into) => converted_noodle(pa, pb, fade(colour), fade(into), width, &at, window),
            None => noodle(pa, pb, fade(colour), width, window),
        }
    }
    match &e.drag {
        Drag::Link { from: Some(from), at: p, .. } => {
            if let Some(a) = g.node(from).and_then(layout::output_socket) {
                noodle(a, *p, Rgb::hex(0xffffff).alpha(0.8), width, window);
            }
        }
        Drag::Link { to: Some((to, input)), at: p, .. } => {
            if let Some(b) = g.node(to).and_then(|n| layout::input_socket(n, input)) {
                noodle(*p, b, Rgb::hex(0xffffff).alpha(0.8), width, window);
            }
        }
        Drag::Cut(points) if points.len() > 1 => {
            let mut path = PathBuilder::stroke(px(CUT_W)).dash_array(&[px(DASH.0), px(DASH.1)]);
            path.move_to(at(points[0]));
            for p in &points[1..] {
                path.line_to(at(*p));
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, Hsla::from(Rgb::hex(0xff5050)));
            }
        }
        _ => {}
    }
}

/// A link whose value converts between socket types, its colour running from the output's socket to the input's.
fn converted_noodle(
    a: (f32, f32),
    b: (f32, f32),
    from: Rgb,
    into: Rgb,
    width: f32,
    at: &dyn Fn((f32, f32)) -> Point<Pixels>,
    window: &mut Window,
) {
    const STEPS: usize = 16;
    let line = layout::curve(a, b, STEPS);
    for (k, seg) in line.windows(2).enumerate() {
        let mut path = PathBuilder::stroke(px(width));
        path.move_to(at(seg[0]));
        path.line_to(at(seg[1]));
        if let Ok(path) = path.build() {
            window.paint_path(path, Hsla::from(into.mix((k as f32 + 0.5) / STEPS as f32, from)));
        }
    }
}

fn slider_bar(t: &Theme, z: f32, label: String, v: f32, lo: f32, hi: f32) -> Div {
    let frac = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
    div()
        .relative()
        .flex_1()
        .h(px(BAR_H * z))
        .rounded(px(R_SM * z))
        .bg(t.field_bg)
        .overflow_hidden()
        .child(div().absolute().left_0().top_0().bottom_0().w(relative(frac)).bg(t.accent_wash))
        .child(
            div()
                .absolute()
                .size_full()
                .flex()
                .items_center()
                .justify_between()
                .px(px(INSET * z))
                .child(div().truncate().child(label))
                .child(format!("{v:.2}")),
        )
}

fn ramp_bar(z: f32, stops: &[(f32, u32)]) -> Div {
    div().flex_1().h(px(RAMP_H * z)).flex().rounded(px(R_SM * z)).overflow_hidden().children(stops.windows(2).map(
        |w| {
            let (a, b) = (w[0], w[1]);
            div().h_full().w(relative((b.0 - a.0).max(0.0))).bg(linear_gradient(
                90.,
                linear_color_stop(Rgb::hex(a.1), 0.),
                linear_color_stop(Rgb::hex(b.1), 1.),
            ))
        },
    ))
}

fn node_box(t: &Theme, e: &Editor, n: &Node, f: &Finish, vp: &Entity<Viewport>, material: &str) -> Stateful<Div> {
    let z = e.zoom;
    let (sx, sy) = e.to_area(n.pos);
    let selected = e.selected.contains(&n.id);
    let fs = (11.0 * z).max(5.0);
    let rows = layout::rows(n).into_iter().map(|row| {
        let content: AnyElement = match &row {
            Row::Output => {
                let s = n.output().unwrap_or(Socket::Float);
                div().flex_1().flex().justify_end().child(output_label(s)).into_any_element()
            }
            Row::Param(key) => {
                let spec = n.spec().and_then(|s| s.params.iter().find(|p| p.0 == *key)).map(|p| p.1);
                let label = t_(&format!("shader.param.{key}"));
                match spec {
                    Some(Param::Float { lo, hi, .. }) => {
                        slider_bar(t, z, label, n.value(key, f), lo, hi).into_any_element()
                    }
                    Some(Param::Colour(default)) => {
                        let now = shader_graph::colour_param(n, key, default);
                        let (vp, mid, nid, k) = (vp.clone(), material.to_string(), n.id.clone(), key.to_string());
                        let picker = ColourPicker::new(SharedString::from(format!("sh-{}-{key}", n.id)), now)
                            .on_change(move |rgb, done, cx| {
                                set_param(&vp, &mid, &nid, &k, shader_graph::hex(rgb), cx);
                                if done {
                                    close_step(&vp, cx);
                                }
                            });
                        div()
                            .flex_1()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(label)
                            .child(picker)
                            .into_any_element()
                    }
                    Some(Param::Choice(options)) => {
                        let now = n.text(key).filter(|v| options.contains(v)).unwrap_or(options[0]);
                        div()
                            .flex_1()
                            .flex()
                            .justify_between()
                            .px(px(INSET * z))
                            .rounded(px(R_SM * z))
                            .bg(t.field_bg)
                            .cursor_pointer()
                            .child(label)
                            .child(t_(&format!("shader.op.{now}")))
                            .into_any_element()
                    }
                    Some(Param::Stops) => ramp_bar(z, &shader_graph::stops(n.text(key))).into_any_element(),
                    None => div().into_any_element(),
                }
            }
            Row::Input(key) => {
                let input = n.input(key).expect("row of an input");
                let label = input_label(key);
                let linked = n.links.contains_key(*key);
                match input.socket {
                    Socket::Float if !linked => {
                        slider_bar(t, z, label, n.value(key, f), input.lo, input.hi).into_any_element()
                    }
                    Socket::Color if !linked && n.kind == PRINCIPLED => {
                        let (vp, mid) = (vp.clone(), material.to_string());
                        let which = match shader_graph::principled_store(key) {
                            Some(shader_graph::Store::Colour(c)) => c,
                            _ => Colour::Base,
                        };
                        let now = if which == Colour::Tint { f.absorption_color } else { f.base_color };
                        let pid =
                            if which == Colour::Base { format!("sh-base-{mid}") } else { format!("sh-{key}-{mid}") };
                        let picker = ColourPicker::new(SharedString::from(pid), now)
                            .on_change(move |rgb, done, cx| set_base_colour(&vp, &mid, which, rgb, done, cx));
                        div()
                            .flex_1()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(label)
                            .child(picker)
                            .into_any_element()
                    }
                    _ => div().flex_1().child(label).into_any_element(),
                }
            }
        };
        div().h(px(layout::ROW * z)).px(px(ROW_PAD * z)).flex().items_center().child(content)
    });
    let dot = |s: Socket, left: Option<f32>, y: f32| {
        let r = layout::SOCKET_R * z;
        let d = div()
            .absolute()
            .top(px(y * z - r))
            .size(px(r + r))
            .rounded_full()
            .border_1()
            .border_color(Rgb::hex(0x101010))
            .bg(socket_colour(s));
        match left {
            Some(_) => d.left(-px(r)),
            None => d.right(-px(r)),
        }
    };
    let mut sockets = vec![];
    for (k, row) in layout::rows(n).iter().enumerate() {
        let y = layout::HEADER + k as f32 * layout::ROW + layout::ROW / 2.0;
        match row {
            Row::Output => sockets.push(dot(n.output().unwrap_or(Socket::Float), None, y)),
            Row::Input(key) => {
                if let Some(i) = n.input(key) {
                    sockets.push(dot(i.socket, Some(0.0), y));
                }
            }
            Row::Param(_) => {}
        }
    }
    let head = if n.muted { header_colour(&n.kind).alpha(0.4) } else { header_colour(&n.kind) };
    div()
        .id(SharedString::from(format!("sh-node-{}", n.id)))
        .absolute()
        .left(px(sx))
        .top(px(sy))
        .w(px(layout::width(n) * z))
        .h(px(layout::height(n) * z))
        .text_size(px(fs))
        .text_color(t.text)
        .rounded(px(CORNER * z))
        .border_1()
        .border_color(if selected { t.accent } else { Rgb::hex(0x000000).alpha(0.5) })
        .bg(t.float_bg_solid)
        .when(n.muted, |d| d.opacity(0.6))
        .shadow_md()
        .child(
            div()
                .h(px(layout::HEADER * z))
                .px(px(ROW_PAD * z))
                .flex()
                .items_center()
                .rounded_t(px(CORNER * z))
                .bg(head)
                .text_color(Rgb::hex(0xffffff))
                .child(div().truncate().child(node_name(&n.kind)))
                .when(n.muted, |d| d.child(div().ml_auto().child(t_("shader.muted")))),
        )
        .children(rows)
        .children(sockets)
}

fn menu_box(t: &Theme, e: &Editor, menu: &Menu, vp: &Entity<Viewport>) -> Div {
    let items = menu_items(&menu.query);
    let (x, y) = e.to_area(menu.at);
    let rows = items.iter().enumerate().map(|(k, kind)| {
        let (vp, kind_s) = (vp.clone(), kind.to_string());
        div()
            .id(SharedString::from(format!("sh-add-{kind}")))
            .px(px(S_2))
            .py(px(S_0))
            .rounded(px(R_SM))
            .cursor_pointer()
            .when(k == menu.pick, |d| d.bg(t.accent_wash))
            .hover(|d| d.bg(t.accent_wash))
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                cx.stop_propagation();
                add_from_menu(&vp, &kind_s, cx);
            })
            .child(node_name(kind))
    });
    let query = if menu.query.is_empty() { t_("shader.search") } else { menu.query.clone() };
    solid_card(t)
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(MENU_W))
        .p(px(S_1))
        .bg(t.float_bg_solid)
        .border_color(t.line)
        .text_size(px(FS_SMALL))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(text(t, 10.5).px(px(S_2)).text_color(t.text_mute).child(t_("shader.add")))
        .child(
            div()
                .mx(px(S_1))
                .my(px(S_1))
                .px(px(S_2))
                .py(px(S_0))
                .rounded(px(FLOAT_CHIP_RADIUS))
                .bg(t.field_bg)
                .text_color(if menu.query.is_empty() { t.text_mute } else { t.text })
                .child(query),
        )
        .children(rows)
}

impl Shell {
    /// The editor over the lower stage while the Render workspace shows a material in it.
    pub(in crate::shell) fn shader_editor(&self, t: &Theme, cx: &mut App) -> Option<AnyElement> {
        let render = self.workspace(cx) == crate::viewport::studio::Workspace::Render;
        let material = cx.try_global::<Editor>().and_then(|e| e.material.clone()).filter(|_| render);
        let found = material.as_ref().and_then(|m| graph_of(&self.viewport, m, cx).map(|g| (m.clone(), g)));
        let Some((material, (g, f))) = found else {
            if cx.has_global::<Editor>() {
                hide(cx.global_mut::<Editor>());
            }
            return None;
        };
        let e = cx.default_global::<Editor>();
        e.shown = true;
        e.selected.retain(|id| g.node(id).is_some());
        let e = e.clone();
        let name = {
            let doc = self.viewport.read(cx).doc();
            let lib = material::library(doc);
            lib.iter().find(|m| material::id_of(m) == Some(material.as_str())).map(|m| material::name_of(m).to_string())
        }
        .unwrap_or_default();
        let vp = self.viewport.clone();
        let undrawn = not_drawn(&g);
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(S_3))
            .px(px(S_3))
            .py(px(S_1))
            .border_b_1()
            .border_color(t.line)
            .child(text(t, 12.).font_weight(FontWeight::SEMIBOLD).child(format!("{}: {name}", t_("shader.title"))))
            .child(text(t, 10.5).text_color(t.text_mute).truncate().child(t_("shader.keys")))
            .when_some(undrawn, |d, line| d.child(text(t, 10.5).text_color(t.warn).truncate().child(line)))
            .child(
                text(t, 11.)
                    .id("sh-add")
                    .ml_auto()
                    .px(px(S_2))
                    .rounded(px(FLOAT_CHIP_RADIUS))
                    .bg(t.panel_2)
                    .cursor_pointer()
                    .child(t_("shader.add"))
                    .on_click(|_, _, cx| {
                        let e = cx.default_global::<Editor>();
                        let mid = (e.area.size.width.as_f32() / 2.0 - MENU_W / 2.0, e.area.size.height.as_f32() / 3.0);
                        let at = e.to_graph(mid);
                        e.menu = Some(Menu { at, query: String::new(), pick: 0 });
                        cx.refresh_windows();
                    }),
            )
            .child(
                text(t, 11.)
                    .id("sh-close")
                    .px(px(S_2))
                    .rounded(px(FLOAT_CHIP_RADIUS))
                    .bg(t.panel_2)
                    .cursor_pointer()
                    .child(t_("shader.close"))
                    .on_click(|_, _, cx| close(cx)),
            );
        let (gl, el) = (g.clone(), e.clone());
        let links = canvas(
            move |bounds, window, cx| {
                let ed = cx.default_global::<Editor>();
                let moved = ed.area != bounds;
                ed.area = bounds;
                if ed.frame_next && bounds.size.width > Pixels::ZERO {
                    ed.frame_next = false;
                    ed.frame(&gl, (bounds.size.width.as_f32(), bounds.size.height.as_f32()));
                    window.refresh();
                } else if moved {
                    window.refresh();
                }
                gl.clone()
            },
            move |bounds, g, window, _| {
                paint_links(&g, &el, bounds.origin, window);
                let (vm, vu) = (vp.clone(), vp.clone());
                window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        on_move(ev, &vm, cx);
                    }
                });
                window.on_mouse_event(move |ev: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        on_up(ev, &vu, cx);
                    }
                });
                window.on_mouse_event(move |ev: &MouseDownEvent, phase, _, cx| {
                    let e = cx.global::<Editor>();
                    if phase == DispatchPhase::Capture && e.menu.is_some() && !e.area.contains(&ev.position) {
                        cx.global_mut::<Editor>().menu = None;
                        cx.refresh_windows();
                    }
                });
                window.on_mouse_event(move |_: &MouseExitEvent, _, _, cx| {
                    if cx.global::<Editor>().hovered {
                        cx.global_mut::<Editor>().hovered = false;
                        cx.refresh_windows();
                    }
                });
            },
        )
        .absolute()
        .size_full();
        let vp = self.viewport.clone();
        let (vd, vk) = (vp.clone(), vp.clone());
        let nodes: Vec<_> = g.nodes.iter().map(|n| node_box(t, &e, n, &f, &vp, &material)).collect();
        let area = div()
            .id("sh-area")
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .bg(t.viewport_bg)
            .on_mouse_down(MouseButton::Left, {
                let vp = vd.clone();
                move |ev, _, cx| on_down(ev, &vp, cx)
            })
            .on_mouse_down(MouseButton::Middle, {
                let vp = vd.clone();
                move |ev, _, cx| on_down(ev, &vp, cx)
            })
            .on_mouse_down(MouseButton::Right, move |ev, _, cx| on_down(ev, &vk, cx))
            .on_scroll(|ev, _, cx| {
                cx.stop_propagation();
                on_wheel(ev, cx);
            })
            .child(links)
            .children(nodes)
            .children(e.menu.as_ref().map(|m| menu_box(t, &e, m, &vd)));
        Some(
            solid_card(t)
                .id("shader-editor")
                .occlude()
                .absolute()
                .left(px(S_3))
                .right(px(S_3))
                .bottom(px(S_3))
                .h(relative(0.45))
                .flex()
                .flex_col()
                .bg(t.float_bg_solid)
                .border_color(t.line)
                .text_color(t.text)
                .overflow_hidden()
                .child(bar)
                .child(area)
                .into_any_element(),
        )
    }
}
