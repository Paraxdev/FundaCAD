//! The source picker: what to plug into an input, or which node to add. The Material tab's socket buttons and the node
//! editor both open it.

#[cfg(test)]
#[path = "source_picker_tests.rs"]
mod tests;

use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::{InputEvent, InputState};
use serde_json::{json, Value};

use super::shader_editor::{self, node_name, Editor};
use super::{curve_editor, node_previews, ramp_editor};
use crate::i18n::{t as t_, t_with};
use crate::theme::{inner_radius, Theme, FS_MICRO, FS_SMALL, R_MD, S_0, S_1, S_2, S_3};
use crate::ui::button::Size as ButtonSize;
use crate::ui::look::Control as _;
use crate::ui::popover::Popover;
use crate::ui::section::{self, Section};
use crate::ui::tokens::{BORDER, FS_11, W_600, Z_POPOVER};
use crate::ui::{icon, text, tooltip, Button, Variant};
use crate::viewport::material::{self, Doc, Finish};
use crate::viewport::shader_graph::{self, Edit, Graph, Node, Socket};
use crate::viewport::shader_source::{self, End};
use crate::viewport::{shader_guide, Viewport};

// The material picker takes the same keys.
actions!(source_picker, [Up, Down, Left, Right, Pick, Close]);

pub(super) const CONTEXT: &str = "SourcePicker";
pub(super) const COLS: usize = 3;
pub(super) const TILE_W: f32 = 118.;
const THUMB_H: f32 = 44.;
const MARK: f32 = 12.;
const NAME_W: f32 = TILE_W - 2.0 * (S_1 + BORDER) - MARK - S_1;
pub(super) const W: f32 = COLS as f32 * TILE_W + (COLS - 1) as f32 * S_1;
const LIST_MAX: f32 = 340.;
/// The material the sample nodes are drawn under, no library id starts so.
const SAMPLES: &str = "\u{1}samples";

/// After gpui_kit::init, so these beat the text field's own keys.
pub(crate) fn bind(cx: &mut App) {
    let typing = Some("SourcePicker > Input");
    cx.bind_keys([
        KeyBinding::new("up", Up, typing),
        KeyBinding::new("down", Down, typing),
        KeyBinding::new("left", Left, typing),
        KeyBinding::new("right", Right, typing),
        KeyBinding::new("enter", Pick, typing),
        KeyBinding::new("escape", Close, typing),
        KeyBinding::new("escape", Close, Some(CONTEXT)),
    ]);
}

/// What the picked source is for.
#[derive(Clone, Debug, PartialEq)]
pub enum For {
    /// An input of a node, asked from the Material tab or from the editor.
    Input { to: String, input: String, panel: bool },
    /// A node of its own with its corner here, in graph units.
    Add((f32, f32)),
    /// A wire let go over nothing.
    Loose(End, (f32, f32)),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Tile {
    Plain,
    /// A node already in the graph.
    Node(String),
    Kind(&'static str),
}

impl Tile {
    fn key(&self) -> String {
        match self {
            Tile::Plain => "plain".into(),
            Tile::Node(id) => format!("node-{id}"),
            Tile::Kind(kind) => kind.to_string(),
        }
    }
}

struct Open {
    material: String,
    what: For,
    at: (Point<Pixels>, Anchor),
    input: Entity<InputState>,
    back: Option<FocusHandle>,
    active: usize,
    /// The pointer or the arrows went to the active tile, so its look is shown on the material.
    trying: bool,
    scroll: ScrollHandle,
    _events: Subscription,
}

#[derive(Default)]
struct Picker(Option<Open>);

impl Global for Picker {}

fn now(cx: &App) -> Option<&Open> {
    cx.try_global::<Picker>()?.0.as_ref()
}

pub fn is_open(cx: &App) -> bool {
    now(cx).is_some()
}

/// The wire end the picker is open for, which stays drawn meanwhile.
pub fn loose(cx: &App) -> Option<(End, (f32, f32))> {
    match &now(cx)?.what {
        For::Loose(end, at) => Some((end.clone(), *at)),
        _ => None,
    }
}

/// What feeds the input `what` stands for.
fn plugged<'a>(g: &'a Graph, what: &For) -> Option<&'a Node> {
    let For::Input { to, input, .. } = what else { return None };
    shader_source::source(g, to, input)
}

/// The tiles whose name holds `query`, by group. The first group, what needs no new node, has no name.
pub fn tiles(g: &Graph, what: &For, query: &str) -> Vec<(&'static str, Vec<Tile>)> {
    let q = query.trim().to_lowercase();
    let hit = |name: &str| q.is_empty() || name.to_lowercase().contains(&q);
    let mut out: Vec<(&'static str, Vec<Tile>)> = vec![];
    let slot = match what {
        For::Input { to, input, .. } => Some((to, input)),
        For::Loose(End::Into(to, input), _) => Some((to, input)),
        _ => None,
    };
    let kinds = match (what, slot) {
        (For::Loose(end, _), _) => shader_source::takes(g, end),
        (_, Some((to, input))) => {
            let socket = g.node(to).and_then(|n| n.input(input)).map(|i| i.socket);
            if matches!(socket, Some(Socket::Float | Socket::Color)) && hit(&t_("shader.pick.plain")) {
                out.push(("", vec![Tile::Plain]));
            }
            socket.map(shader_graph::pluggable).unwrap_or_default()
        }
        _ => shader_graph::addable().collect(),
    };
    if let Some((to, input)) = slot {
        let names = shader_guide::names(g, node_name);
        let named = |id: &String| names.iter().any(|(n, name)| n == id && hit(name));
        let here = shader_source::reusable(g, to, input).into_iter().filter(named).map(Tile::Node).collect();
        out.push(("here", here));
    }
    let groups = shader_graph::search_groups(query, &kinds, node_name);
    out.extend(groups.into_iter().map(|(g, kinds)| (g, kinds.into_iter().map(Tile::Kind).collect())));
    out.retain(|(_, tiles)| !tiles.is_empty());
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    Up,
    Down,
    Left,
    Right,
}

/// The tile an arrow key goes to from `active`, over groups of `sizes` tiles set in rows of [`COLS`].
pub fn step(sizes: &[usize], active: usize, way: Way) -> usize {
    let mut rows = vec![];
    let mut first = 0;
    for n in sizes {
        rows.extend((0..*n).step_by(COLS).map(|k| (first + k, COLS.min(n - k))));
        first += n;
    }
    let Some(row) = rows.iter().position(|(from, n)| active < from + n) else { return 0 };
    let column = active - rows[row].0;
    let to = |row: usize| rows[row].0 + column.min(rows[row].1 - 1);
    match way {
        Way::Left => active.saturating_sub(1),
        Way::Right => (active + 1).min(first - 1),
        Way::Up if row > 0 => to(row - 1),
        Way::Down if row + 1 < rows.len() => to(row + 1),
        _ => active,
    }
}

/// The edit that picks `tile`, None when that changes nothing.
pub fn edit_of(g: &Graph, what: &For, tile: &Tile) -> Option<Edit> {
    let link = |from: &String, to: &String, input: &String| Edit::Link {
        from: from.clone(),
        to: to.clone(),
        input: input.clone(),
    };
    match (what, tile) {
        (For::Input { to, input, .. }, Tile::Plain) => {
            plugged(g, what).map(|_| Edit::Unlink { to: to.clone(), input: input.clone() })
        }
        (For::Input { to, input, .. }, Tile::Kind(kind)) => {
            let same = plugged(g, what).is_some_and(|n| n.kind == *kind);
            (!same).then(|| Edit::Plug { kind: kind.to_string(), to: to.clone(), input: input.clone() })
        }
        (For::Input { to, input, .. } | For::Loose(End::Into(to, input), _), Tile::Node(from)) => {
            Some(link(&shader_source::output_for(g, from, to, input)?, to, input))
        }
        (For::Add(at), Tile::Kind(kind)) => Some(Edit::Add { kind: kind.to_string(), pos: *at }),
        (For::Loose(end, at), Tile::Kind(kind)) => {
            Some(Edit::AddOn { kind: kind.to_string(), end: end.clone(), at: *at })
        }
        _ => None,
    }
}

/// Opens the picker at a point of the window. Nothing opens where there is nothing to pick.
pub fn open(
    vp: &Entity<Viewport>,
    material: &str,
    what: For,
    at: (Point<Pixels>, Anchor),
    window: &mut Window,
    cx: &mut App,
) {
    let Some((g, _)) = shader_editor::graph_of(vp, material, cx) else { return };
    let at = (window.from_area_at(at.0), at.1);
    let groups = tiles(&g, &what, "");
    let sizes: Vec<_> = groups.iter().map(|(_, t)| t.len()).collect();
    let all: Vec<Tile> = groups.into_iter().flat_map(|(_, t)| t).collect();
    if all.is_empty() {
        return;
    }
    let on = plugged(&g, &what).and_then(|n| all.iter().position(|t| matches!(t, Tile::Kind(k) if *k == n.kind)));
    let scroll = ScrollHandle::new();
    if let Some(on) = on {
        scroll.scroll_to_item(line_of(&sizes, on));
    }
    let back = window.focused(cx);
    let input = cx.new(|cx| InputState::new(window, cx).placeholder(t_("shader.search")));
    input.update(cx, |s, cx| s.focus(window, cx));
    let events = cx.subscribe(&input, |_, e: &InputEvent, cx| {
        if matches!(e, InputEvent::Change) {
            if let Some(p) = &mut cx.global_mut::<Picker>().0 {
                (p.active, p.trying) = (0, false);
                p.scroll.set_offset(Point::default());
            }
            cx.refresh_windows();
        }
    });
    cx.set_global(Picker(Some(Open {
        material: material.into(),
        what,
        at,
        input,
        back,
        active: on.unwrap_or(0),
        trying: false,
        scroll,
        _events: events,
    })));
    cx.refresh_windows();
}

/// Closes the picker and gives the keys back to what had them.
pub fn close(window: &mut Window, cx: &mut App) {
    let Some(p) = take(cx) else { return };
    if let Some(back) = p.back {
        window.focus(&back, cx);
    }
}

/// Closes the picker for a document that went away.
pub fn forget(cx: &mut App) {
    take(cx);
}

fn take(cx: &mut App) -> Option<Open> {
    now(cx)?;
    let p = cx.global_mut::<Picker>().0.take();
    node_previews::unwant("picker", cx);
    cx.refresh_windows();
    p
}

/// Tiles under the name of their group.
type Groups = Vec<(&'static str, Vec<Tile>)>;

fn listed(vp: &Entity<Viewport>, cx: &App) -> Option<(Graph, Finish, Groups)> {
    let p = now(cx)?;
    let (g, f) = shader_editor::graph_of(vp, &p.material, cx)?;
    let tiles = tiles(&g, &p.what, &p.input.read(cx).value());
    Some((g, f, tiles))
}

fn walk(vp: &Entity<Viewport>, way: Way, cx: &mut App) {
    let Some((_, _, groups)) = listed(vp, cx) else { return };
    let sizes: Vec<_> = groups.iter().map(|(_, t)| t.len()).collect();
    if let Some(p) = &mut cx.global_mut::<Picker>().0 {
        p.active = step(&sizes, p.active, way);
        p.trying = true;
        p.scroll.scroll_to_item(line_of(&sizes, p.active));
    }
    cx.refresh_windows();
}

/// The line of the list tile `active` is drawn in, a caption is part of the first row under it.
pub(super) fn line_of(sizes: &[usize], active: usize) -> usize {
    let (mut line, mut first) = (0, 0);
    for n in sizes {
        if active < first + n {
            return line + (active - first) / COLS;
        }
        line += n.div_ceil(COLS);
        first += n;
    }
    line
}

fn pick(vp: &Entity<Viewport>, tile: &Tile, window: &mut Window, cx: &mut App) {
    let Some((g, ..)) = listed(vp, cx) else { return };
    let Some(what) = now(cx).map(|p| p.what.clone()) else { return };
    match edit_of(&g, &what, tile) {
        Some(e) => {
            let at = match &what {
                For::Add(at) | For::Loose(_, at) => g.frame_at(*at, |_| true),
                For::Input { .. } => None,
            };
            let e = match at.map(|f| f.id.clone()) {
                Some(frame) => Edit::Framed { frame, nodes: vec![], edit: Box::new(e) },
                None => e,
            };
            apply(vp, e, window, cx)
        }
        None => close(window, cx),
    }
}

/// Writes `e` as a step of its own and closes the picker. A node that came with it is selected in the editor.
fn apply(vp: &Entity<Viewport>, e: Edit, window: &mut Window, cx: &mut App) {
    let Some(p) = now(cx) else { return };
    let (material, panel) = (p.material.clone(), matches!(p.what, For::Input { panel: true, .. }));
    let ids = |cx: &App| -> Vec<String> {
        let g = shader_editor::graph_of(vp, &material, cx);
        g.map(|(g, _)| g.nodes.into_iter().map(|n| n.id).collect()).unwrap_or_default()
    };
    let before = ids(cx);
    close(window, cx);
    shader_editor::close_step(vp, cx);
    shader_editor::edit(vp, &material, e, None, cx);
    shader_editor::close_step(vp, cx);
    let new: Vec<_> = ids(cx).into_iter().filter(|id| !before.contains(id)).collect();
    if !panel && !new.is_empty() {
        cx.default_global::<Editor>().selected = new;
        ramp_editor::let_go(cx);
        curve_editor::let_go(cx);
    }
    cx.refresh_windows();
}

/// `m` as the tile under the pointer or the keys would make it, for a picture before anything is picked.
pub fn trial(m: &Value, cx: &App) -> Option<Value> {
    let p = now(cx).filter(|p| p.trying && material::id_of(m) == Some(p.material.as_str()))?;
    let g = Graph::of_material(m);
    let tiles = tiles(&g, &p.what, &p.input.read(cx).value());
    let tile = tiles.iter().flat_map(|(_, t)| t).nth(p.active)?;
    let e = edit_of(&g, &p.what, tile).filter(|e| !matches!(e, Edit::Add { .. }))?;
    let mut d = Doc::new();
    d.insert(material::LIBRARY_KEY.into(), json!([m]));
    shader_graph::apply(&mut d, &p.material, &e).ok()?;
    material::entry(Some(&d), &p.material)
}

/// A node of every kind that can be added, those that only work on something fed by a pattern.
pub fn samples() -> Graph {
    let mut g = Graph::implicit();
    for kind in shader_graph::addable() {
        g.add(kind, (0., 0.));
    }
    // Wear wide enough to show on a tile.
    for n in g.nodes.iter_mut().filter(|n| n.kind == "edge") {
        n.params.insert("width".into(), 4.0.into());
        n.params.insert("softness".into(), 1.0.into());
    }
    let id = |g: &Graph, kind: &str| g.nodes.iter().find(|n| n.kind == kind).map(|n| n.id.clone());
    let (Some(noise), Some(wave)) = (id(&g, "noise"), id(&g, "wave")) else { return g };
    let work = |n: &&Node| n.spec().is_some_and(|s| ["colour", "maths", "vectors"].contains(&s.group));
    for n in g.nodes.iter().filter(work).cloned().collect::<Vec<_>>() {
        for (i, from) in n.inputs().iter().filter(|i| i.key != "fac").zip([&noise, &wave]) {
            let _ = g.link(from, &n.id, i.key);
        }
    }
    g
}

/// The pictures of the tiles, from the node previews' worker.
fn thumbs(
    (g, f, library): (&Graph, &Finish, &[Value]),
    material: &str,
    tiles: &[Tile],
    cx: &mut App,
) -> Vec<Option<Arc<RenderImage>>> {
    // No test may ask for a GPU device.
    if cfg!(test) {
        return vec![None; tiles.len()];
    }
    let sample = samples();
    let mut own = g.clone();
    own.nodes.iter_mut().for_each(|n| n.no_preview = false);
    let kinds = |n: &Node| tiles.iter().any(|t| matches!(t, Tile::Kind(k) if *k == n.kind));
    let nodes = |n: &Node| tiles.iter().any(|t| matches!(t, Tile::Node(id) if *id == n.id));
    let of_kind = node_previews::pictures("picker", SAMPLES, (&sample, &Finish::plain(0xcccccc), &[]), kinds, cx);
    let of_node = node_previews::pictures("picker-own", &format!("\u{1}{material}"), (&own, f, library), nodes, cx);
    let find = |t: &Tile| match t {
        Tile::Plain => None,
        Tile::Kind(k) => sample.nodes.iter().position(|n| n.kind == *k).and_then(|i| of_kind[i].clone()),
        Tile::Node(id) => own.nodes.iter().position(|n| n.id == *id).and_then(|i| of_node[i].clone()),
    };
    tiles.iter().map(find).collect()
}

/// The icon of a node kind, a kind without one of its own gets its group's.
pub fn glyph(kind: &str) -> SharedString {
    if kind == "picture" {
        return "refImage".into();
    }
    let own = format!("node-{kind}");
    if crate::assets::ships(&crate::ui::icon_path(&own)) {
        return own.into();
    }
    match shader_graph::spec(kind).map(|s| s.group) {
        Some("patterns") => "node-noise",
        Some("edges") => "node-fresnel",
        Some("maths") => "node-math",
        Some("colour") => "node-mix",
        Some("vectors") => "node-vectormath",
        _ => "material",
    }
    .into()
}

/// What an input holds without a source, a color or a number.
enum Held {
    Colour(u32),
    Number(f32),
}

fn held(g: &Graph, f: &Finish, what: &For) -> Option<Held> {
    let For::Input { to, input, .. } = what else { return None };
    let n = g.node(to)?;
    let i = n.input(input)?;
    match i.socket {
        Socket::Float => Some(Held::Number(n.value(i.key, f))),
        Socket::Color if n.kind == shader_graph::PRINCIPLED => {
            Some(Held::Colour(shader_editor::principled_color(i.key, f).1))
        }
        _ => None,
    }
}

/// Whether what the picker is for is still there and on screen.
fn lives(vp: &Entity<Viewport>, cx: &App) -> bool {
    let Some(p) = now(cx) else { return false };
    let Some((g, _)) = shader_editor::graph_of(vp, &p.material, cx) else { return false };
    let panel = matches!(p.what, For::Input { panel: true, .. });
    let seen = if panel { super::library_shown(vp, cx) } else { shader_editor::shows(&p.material, cx) };
    let there = match &p.what {
        For::Input { to, input, .. } | For::Loose(End::Into(to, input), _) => {
            g.node(to).is_some_and(|n| n.input(input).is_some())
        }
        For::Loose(End::From(from), _) => g.gives(from).is_some(),
        For::Add(_) => true,
    };
    seen && there
}

/// The picker over the window, while it is open.
pub fn view(t: &Theme, vp: &Entity<Viewport>, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    now(cx)?;
    if !lives(vp, cx) {
        close(window, cx);
        return None;
    }
    let (g, f, groups) = listed(vp, cx)?;
    let flat: Vec<Tile> = groups.iter().flat_map(|(_, t)| t.clone()).collect();
    let library = material::library(vp.read(cx).doc());
    let pics = thumbs((&g, &f, &library), &now(cx)?.material.clone(), &flat, cx);
    let p = now(cx)?;
    let (at, anchor) = p.at;
    let on = plugged(&g, &p.what);
    let names = shader_guide::names(&g, node_name);
    let mut lines: Vec<AnyElement> = vec![];
    let mut k = 0;
    for (group, tiles) in &groups {
        let mut over = (!group.is_empty()).then(|| {
            let name = if *group == "here" { t_("shader.pick.here") } else { t_(&format!("shader.group.{group}")) };
            let caption = section::look(t, Section::Caption);
            let line = div().flex_none().pt(px(S_2)).pb(px(S_1)).text_size(px(caption.text)).text_color(caption.fg);
            line.child(name.to_uppercase())
        });
        for row in tiles.chunks(COLS) {
            let mut line = div().flex_none().flex().gap(px(S_1)).pb(px(S_1));
            for one in row {
                let current = match one {
                    Tile::Plain => on.is_none(),
                    Tile::Kind(kind) => on.is_some_and(|n| n.kind == *kind),
                    Tile::Node(_) => false,
                };
                let name = match one {
                    Tile::Plain => t_("shader.pick.plain"),
                    Tile::Kind(kind) => node_name(kind),
                    Tile::Node(id) => names.iter().find(|n| n.0 == *id).map(|n| n.1.clone()).unwrap_or_default(),
                };
                let mark: SharedString = match one {
                    Tile::Plain => "node-value".into(),
                    Tile::Kind(kind) => glyph(kind),
                    Tile::Node(id) => glyph(g.node(id).map_or("", |n| &n.kind)),
                };
                let held = (*one == Tile::Plain).then(|| held(&g, &f, &p.what)).flatten();
                let look = Look { name, mark, current, active: k == p.active, pic: pics[k].clone(), held };
                line = line.child(tile(t, look, one, k, vp));
                k += 1;
            }
            lines.push(div().flex_none().flex().flex_col().children(over.take()).child(line).into_any_element());
        }
    }
    if flat.is_empty() {
        let none = text(t, FS_SMALL).py(px(S_3)).text_color(t.text_mute).child(t_("render.mat.noMatch"));
        lines.push(none.into_any_element());
    }
    let list = div()
        .id("sp-list")
        .debug_selector(|| "sp-list".into())
        .flex()
        .flex_col()
        .max_h(px(LIST_MAX))
        .overflow_y_scroll()
        .track_scroll(&p.scroll)
        .children(lines);
    let search = div().flex_none().child(crate::ui::field::boxed(t, &p.input).text_size(px(FS_SMALL)));
    let head = on.map(|src| {
        let name = names.iter().find(|n| n.0 == src.id).map(|n| n.1.clone()).unwrap_or_default();
        head(t, &g, &p.what, &p.material, src, name, vp)
    });
    let body = div().w(px(W)).flex().flex_col().gap(px(S_2)).child(search).children(head).child(list);
    let on_way = |way: Way| {
        let vp = vp.clone();
        move |cx: &mut App| walk(&vp, way, cx)
    };
    let (up, down) = (on_way(Way::Up), on_way(Way::Down));
    let (left, right) = (on_way(Way::Left), on_way(Way::Right));
    let (vp, chosen) = (vp.clone(), flat.get(p.active).cloned());
    let pop = div()
        .key_context(CONTEXT)
        .debug_selector(|| "source-picker".into())
        .on_action(move |_: &Up, _, cx| up(cx))
        .on_action(move |_: &Down, _, cx| down(cx))
        .on_action(move |_: &Left, _, cx| left(cx))
        .on_action(move |_: &Right, _, cx| right(cx))
        .on_action(|_: &Close, window, cx| close(window, cx))
        .on_action(move |_: &Pick, window, cx| {
            if let Some(tile) = &chosen {
                pick(&vp, tile, window, cx);
            }
        })
        // The press that closes it does nothing else.
        .on_mouse_down_out(|_, window, cx| {
            cx.stop_propagation();
            close(window, cx);
        })
        .child(Popover::new("source-picker").solid().child(body));
    let float = anchored().position(at).anchor(anchor).snap_to_window_with_margin(px(S_2)).child(pop);
    Some(deferred(float).with_priority(Z_POPOVER).into_any_element())
}

struct Look {
    name: String,
    mark: SharedString,
    current: bool,
    active: bool,
    pic: Option<Arc<RenderImage>>,
    held: Option<Held>,
}

/// Nested in a tile's own corner.
pub(super) const PIC_R: f32 = inner_radius(R_MD, S_1 + BORDER);

fn tile(t: &Theme, l: Look, tile: &Tile, k: usize, vp: &Entity<Viewport>) -> AnyElement {
    let id = format!("sp-tile-{}", tile.key());
    let selector = id.clone();
    let tick = div()
        .absolute()
        .top(px(S_0))
        .right(px(S_0))
        .p(px(S_0))
        .rounded(px(inner_radius(PIC_R, S_0)))
        .squircle()
        .bg(t.panel_2)
        .child(icon("check", 12., t.accent));
    let well = div()
        .relative()
        .w_full()
        .h(px(THUMB_H))
        .flex()
        .items_center()
        .justify_center()
        .overflow_hidden()
        .rounded(px(PIC_R))
        .squircle()
        .bg(t.field_bg)
        .map(|d| match (l.pic, l.held) {
            (Some(pic), _) => d.child(img(pic).size_full().rounded(px(PIC_R)).squircle().object_fit(ObjectFit::Cover)),
            (_, Some(Held::Colour(c))) => d.bg(rgb(c)),
            (_, Some(Held::Number(v))) => d.child(text(t, FS_SMALL).text_color(t.text_dim).child(format!("{v:.2}"))),
            _ => d.child(icon(&l.mark, 20., t.text_mute)),
        })
        .when(l.current, |d| d.child(tick));
    let fg = if l.active || l.current { t.text } else { t.text_dim };
    let edge = match (l.active, l.current) {
        (true, _) => t.accent,
        (_, true) => t.line_strong,
        _ => t.line,
    };
    let name = div()
        .flex()
        .items_center()
        .gap(px(S_1))
        .text_size(px(FS_11))
        .text_color(fg)
        .child(icon(&l.mark, MARK, if l.current { t.accent } else { fg }))
        .child(div().flex_1().min_w_0().line_clamp(2).child(l.name.clone()));
    let (vp, picked) = (vp.clone(), tile.clone());
    div()
        .id(SharedString::from(id))
        .debug_selector(move || selector)
        .w(px(TILE_W))
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(S_1))
        .p(px(S_1))
        .rounded(px(R_MD))
        .squircle()
        .border(px(BORDER))
        .border_color(edge)
        .bg(if l.active { t.raised } else { t.panel_2 })
        .active(|s| s.bg(t.accent_tint))
        .cursor_pointer()
        .tooltip(tooltip::text(l.name))
        .on_hover(move |on, _, cx| {
            if now(cx).is_none() {
                return;
            }
            if let Some(p) = &mut cx.global_mut::<Picker>().0 {
                if *on {
                    p.active = k;
                }
                if *on || p.active == k {
                    p.trying = *on;
                }
                cx.refresh_windows();
            }
        })
        .on_click(move |_, window, cx| pick(&vp, &picked, window, cx))
        .child(well)
        .child(name)
        .into_any_element()
}

/// What is plugged in now and what can be done about it.
fn head(t: &Theme, g: &Graph, what: &For, material: &str, src: &Node, name: String, vp: &Entity<Viewport>) -> Div {
    let For::Input { to, input, panel } = what else { return div() };
    let action = |id: &'static str, glyph: &'static str, label: &str, tip: String, v: Variant, e: Edit| {
        let vp = vp.clone();
        let button = Button::new(id, t_(label))
            .size(ButtonSize::Row)
            .variant(v)
            .icon(glyph)
            .full_width()
            .tab_stop()
            .on_click(move |_, window, cx| apply(&vp, e.clone(), window, cx));
        let tipped = SharedString::from(format!("{id}-tip"));
        div().id(tipped).debug_selector(|| id.into()).flex_1().min_w_0().tooltip(tooltip::text(tip)).child(button)
    };
    let named = [("name", name.clone().into())];
    let uses = shader_source::other_uses(g, to, input);
    let gone = match (uses, shader_source::bumps(g, to, input)) {
        (0, false) => "shader.pick.remove.tip",
        (0, true) => "shader.pick.remove.bumps",
        (_, false) => "shader.pick.remove.shared",
        (_, true) => "shader.pick.remove.bumpsShared",
    };
    let gone = t_with(gone, &[("name", name.clone().into()), ("n", (uses + 1).into())]);
    let off = Edit::Unlink { to: to.clone(), input: input.clone() };
    let kept = t_with("shader.pick.disconnect.tip", &named);
    let away = Edit::RemoveSource { to: to.clone(), input: input.clone() };
    let show = panel.then(|| {
        let (material, node) = (material.to_string(), src.id.clone());
        let button =
            Button::new("sp-show", t_("shader.pick.show")).size(ButtonSize::Row).icon("node-mix").tab_stop().on_click(
                move |_, window, cx| {
                    close(window, cx);
                    shader_editor::open(material.clone(), cx);
                    cx.default_global::<Editor>().selected = vec![node.clone()];
                },
            );
        div().debug_selector(|| "sp-show".into()).flex_none().child(button)
    });
    div()
        .flex()
        .flex_col()
        .gap(px(S_1))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(S_1))
                .child(icon(&glyph(&src.kind), 14., t.accent))
                .child(text(t, FS_SMALL).flex_1().min_w_0().truncate().font_weight(W_600).child(name))
                .children(show),
        )
        .child(
            div()
                .flex()
                .gap(px(S_1))
                .child(action("sp-disconnect", "unlink", "shader.pick.disconnect", kept, Variant::Plain, off))
                .children(
                    (!src.protected())
                        .then(|| action("sp-remove", "trash", "shader.pick.remove", gone, Variant::Danger, away)),
                ),
        )
}

/// Where the picker opens for a socket: left of it, level with its row.
pub fn beside(socket: Point<Pixels>) -> (Point<Pixels>, Anchor) {
    (point(socket.x - px(S_3), socket.y - px(S_3 + FS_MICRO + S_0)), Anchor::TopRight)
}
