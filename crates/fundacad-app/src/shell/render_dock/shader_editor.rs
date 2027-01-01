//! The Shader Editor: the picked material as a node graph over the lower part of the stage, the same material the
//! Material tab shows as fields. Middle drag pans, the wheel zooms, Home frames all, Shift+A adds, a click on a socket asks what to plug in,
//! a drag from it links, a drag off a linked input unlinks and Ctrl+right drag cuts. What acts on the selection is in
//! node_selection.rs.

#[cfg(test)]
#[path = "shader_editor_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "node_pointer_tests.rs"]
pub(super) mod pointer_tests;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use serde_json::{json, Value};

use super::curve_editor;
use super::material_parts;
use super::material_picker;
use super::node_frames;
use super::node_names::{self, Named};
use super::node_previews;
use super::node_selection::{self, Act};
use super::picture_node;
use super::previews::{self, Shown, Slot};
use super::ramp_editor;
use super::script_node;
use super::source_picker::{self, For};
use super::value_field;
use super::Shell;
use crate::i18n::t as t_;
use crate::motion;
use crate::theme::{inner_radius, Rgb, Theme, FLOAT_RADIUS, R_PILL, R_SM, S_0, S_1, S_2, S_3};
use crate::ui::button::Size as ButtonSize;
use crate::ui::choice_list::{Choice, ChoiceList};
use crate::ui::colour_picker::ColourPicker;
use crate::ui::look::{child_id, Look, Status};
use crate::ui::popover::{self, Popover};
use crate::ui::toggle::{switch_look, SwitchKind};
use crate::ui::tokens::{
    css_shadow, Fc1Colors, BORDER, CARD_HEAD_PAD_L, DISABLED, FIELD_RING, FS_10, FS_11, FS_11_5, FS_12, R_MD, S_1_5,
    S_2_5, W_600, Z_MODAL,
};
use crate::ui::{card, field, rows, tooltip, Button, Control, IconButton, KeyChip, Variant};
use crate::viewport::material::{self, Colour, Finish};
use crate::viewport::shader_graph::layout::{self, Hit, Row};
use crate::viewport::shader_graph::{self, Convert, Edit, Graph, Node, Param, Socket, OUTPUT, PRINCIPLED};
use crate::viewport::shader_guide;
use crate::viewport::shader_program::blend::Whole;
use crate::viewport::shader_program::script::{self, SCRIPT};
use crate::viewport::shader_source::End;
use crate::viewport::trace::feed::page_material;
use crate::viewport::Viewport;

pub const MIN_ZOOM: f32 = 0.3;
pub const MAX_ZOOM: f32 = 2.5;
const WHEEL_LINE: f32 = 20.0;
const CUT_W: f32 = 1.5;
const DASH: (f32, f32) = (5.0, 4.0);
/// Clears the socket on the card edge with the same gap on both sides.
pub(super) const ROW_PAD: f32 = layout::SOCKET_R + S_2;
/// The fold caret's slot at the front of a group's lead row, also its press target.
const CARET: f32 = 14.0;
const FIELD_H: f32 = layout::ROW - 2.0 * S_0;
const VALUE_W: f32 = 64.0;
/// A list of choices, whose words are longer than a number.
const CHOICE_W: f32 = 104.0;
/// A fraction row's slider track, between its label and its value field.
const TRACK_W: f32 = 44.0;
/// The kit slider's track and knob, `.sm-slider`.
const TRACK_H: f32 = 4.0;
const KNOB: f32 = 12.0;
/// How far a press on a node moves, in pixels, before it drags the node instead of only picking it.
const NODE_SLOP: f32 = 3.0;
/// How far a press on a value field moves, in graph units, before it scrubs instead of typing.
const SCRUB_SLOP: f32 = 3.0;
/// The drag across a number field, in graph units, that scrubs it over its whole range.
const SCRUB_SPAN: f32 = 200.0;
/// From this range on, about zero, a scrub starts slow, so both a direction and a place in mm can be dragged.
const WIDE: f32 = 200.0;
const GRID: f32 = 24.0;
const GRID_MAJOR: i32 = 5;
/// Below this spacing in pixels only every major grid line is drawn.
const GRID_MIN_STEP: f32 = 8.0;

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
    /// Picks the cards the box touches beside `keep`. `before` is the selection Esc brings back.
    Box {
        start: (f32, f32),
        at: (f32, f32),
        keep: Vec<String>,
        before: Vec<String>,
    },
    Value {
        node: String,
        key: String,
        lo: f32,
        hi: f32,
    },
    /// A press on a value field: a drag scrubs it from `start`, a release where it began types into it.
    Field {
        node: String,
        key: String,
        lo: f32,
        hi: f32,
        from: f32,
        start: f32,
        moved: bool,
    },
}

/// The open list of a choice field, `active` the row the keyboard is on.
#[derive(Clone, Debug, PartialEq)]
pub struct ChoiceMenu {
    pub node: String,
    pub key: String,
    pub active: usize,
}

#[derive(Clone, Debug)]
pub struct Editor {
    pub material: Option<String>,
    /// Where the graph's origin sits in the editor area, in pixels.
    pub pan: (f32, f32),
    pub zoom: f32,
    pub selected: Vec<String>,
    pub drag: Drag,
    pub choice: Option<ChoiceMenu>,
    pub mouse: (f32, f32),
    pub hovered: bool,
    pub shown: bool,
    pub frame_next: bool,
    pub area: Bounds<Pixels>,
    /// The (material, node, lead input) row groups shown open, see [`layout::groups`].
    pub open: Vec<(String, String, String)>,
    /// Where the nodes of a graph whose stored cards overlap are shown, laid out when the editor opened. The first
    /// node drag writes them, so the layout the user then sees is the one kept.
    pub placed: Vec<(String, (f32, f32))>,
    /// Where dragged nodes are until they are let go, so a drag writes the document once and not on every move.
    pub live: Vec<(String, (f32, f32))>,
    /// The (to, input) wire the dragged node goes into when let go.
    pub into: Option<(String, String)>,
    /// The frame the dragged nodes join when let go.
    pub over: Option<String>,
    /// The top bar's switch that hides every node's preview.
    pub hide_previews: bool,
    /// The (material, node) pairs whose preview the user hid, view state that is never saved.
    pub hidden: Vec<(String, String)>,
    /// The socket the wire being dragged was taken from, and where the press was.
    pub press: Option<(End, (f32, f32))>,
}

impl Default for Editor {
    fn default() -> Self {
        Editor {
            material: None,
            pan: (0.0, 0.0),
            zoom: 1.0,
            selected: vec![],
            drag: Drag::None,
            choice: None,
            mouse: (0.0, 0.0),
            hovered: false,
            shown: false,
            frame_next: false,
            area: Bounds::default(),
            open: vec![],
            placed: vec![],
            live: vec![],
            into: None,
            over: None,
            hide_previews: false,
            hidden: vec![],
            press: None,
        }
    }
}

impl Global for Editor {}

impl Editor {
    /// Whether any of card `n` lies inside the editor's area, every card before the area is first measured.
    pub fn on_screen(&self, n: &Node) -> bool {
        let (x, y) = self.to_area(n.pos);
        let (w, h) = (layout::width(n) * self.zoom, layout::height(n) * self.zoom);
        let size = self.area.size;
        if size.width.as_f32() <= 0.0 || size.height.as_f32() <= 0.0 {
            return true;
        }
        x < size.width.as_f32() && y < size.height.as_f32() && x + w > 0.0 && y + h > 0.0
    }

    /// Shows or hides one node's preview. While the top bar hides them all the press does nothing, so a node never
    /// comes back hidden once that switch is off.
    pub fn toggle_preview(&mut self, material: &str, node: &str) {
        if self.hide_previews {
            return;
        }
        let at = (material.to_string(), node.to_string());
        match self.hidden.iter().position(|h| *h == at) {
            Some(k) => {
                self.hidden.remove(k);
            }
            None => self.hidden.push(at),
        }
    }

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

    fn stop_drag(&mut self) {
        self.drag = Drag::None;
        self.live.clear();
        self.into = None;
        self.over = None;
        self.press = None;
    }

    /// Whether a press at `from` that is now at `to` is still a click.
    fn still(&self, from: (f32, f32), to: (f32, f32)) -> bool {
        (to.0 - from.0).hypot(to.1 - from.1) * self.zoom <= NODE_SLOP
    }

    pub(super) fn local(&self, p: Point<Pixels>) -> (f32, f32) {
        ((p.x - self.area.origin.x).as_f32(), (p.y - self.area.origin.y).as_f32())
    }
}

/// Opens the editor on `material`, framing its graph on the next frame.
pub fn open(material: String, cx: &mut App) {
    let e = cx.default_global::<Editor>();
    if e.material.as_deref() != Some(material.as_str()) {
        e.selected.clear();
        e.placed.clear();
        e.frame_next = true;
    }
    e.material = Some(material);
    e.choice = None;
    value_field::cancel_under(FIELD, cx);
    cx.refresh_windows();
}

/// The editor left the screen, so nothing it opened may keep the keys.
fn hide(cx: &mut App) {
    let e = cx.default_global::<Editor>();
    e.shown = false;
    e.hovered = false;
    e.choice = None;
    e.stop_drag();
    node_names::forget(cx);
    value_field::cancel_under(FIELD, cx);
    previews::want(Slot::Nodes, vec![], cx);
}

pub fn close(cx: &mut App) {
    let e = cx.default_global::<Editor>();
    e.material = None;
    e.choice = None;
    e.stop_drag();
    node_names::forget(cx);
    value_field::cancel_under(FIELD, cx);
    cx.refresh_windows();
}

/// Closes the source picker and the choice list, whichever is open.
pub fn close_menus(cx: &mut App) {
    source_picker::forget(cx);
    material_picker::forget(cx);
    node_names::forget(cx);
    if menu_open(cx) {
        cx.global_mut::<Editor>().choice = None;
        cx.refresh_windows();
    }
}

/// Closes the editor and forgets every graph's view state, for a document whose ids mean other nodes.
pub fn forget_document(cx: &mut App) {
    drop_pending();
    source_picker::forget(cx);
    material_picker::forget(cx);
    script_node::forget(cx);
    node_names::forget(cx);
    if let Some(e) = cx.try_global::<Editor>() {
        let hide_previews = e.hide_previews;
        cx.set_global(Editor { hide_previews, ..Default::default() });
    }
}

/// Forgets view state of nodes `g` no longer has, so a new node that reuses a deleted one's id starts fresh. True
/// when a hidden preview or an open group went, which `g` was already built with.
pub fn prune(e: &mut Editor, material: &str, g: &Graph) -> bool {
    let gone = |m: &str, id: &str| m == material && g.node(id).is_none();
    let before = (e.hidden.len(), e.open.len());
    e.selected.retain(|id| g.node(id).is_some());
    // The card of a folded group shows only that all of it is picked.
    let part = |id: &String| g.folded_in(id).is_some_and(|f| !f.nodes.iter().all(|n| e.selected.contains(n)));
    let hidden: Vec<String> = e.selected.iter().filter(|id| part(id)).cloned().collect();
    e.selected.retain(|id| !hidden.contains(id));
    e.hidden.retain(|(m, id)| !gone(m, id));
    e.open.retain(|(m, id, _)| !gone(m, id));
    if e.choice.as_ref().is_some_and(|c| g.node(&c.node).and_then(|n| choice_options(n, &c.key)).is_none()) {
        e.choice = None;
    }
    before != (e.hidden.len(), e.open.len())
}

/// Whether the editor takes the plain keys, so the shortcut table lets them through as it does for a focused field.
pub fn wants_keys(cx: &App) -> bool {
    value_field::active(cx).is_some()
        || source_picker::is_open(cx)
        || material_picker::is_open(cx)
        || ramp_editor::wants_keys(cx)
        || curve_editor::wants_keys(cx)
        || cx
            .try_global::<Editor>()
            .filter(|e| e.shown && e.material.is_some())
            .is_some_and(|e| e.hovered || e.drag != Drag::None || e.choice.is_some())
}

/// Whether the source picker or a choice list is open, which then takes every key.
pub fn menu_open(cx: &App) -> bool {
    source_picker::is_open(cx)
        || material_picker::is_open(cx)
        || cx.try_global::<Editor>().is_some_and(|e| e.shown && e.material.is_some() && e.choice.is_some())
}

/// Whether the editor is on screen with `material`.
pub fn shows(material: &str, cx: &App) -> bool {
    cx.try_global::<Editor>().is_some_and(|e| e.shown && e.material.as_deref() == Some(material))
}

pub fn graph_of(vp: &Entity<Viewport>, material: &str, cx: &App) -> Option<(Graph, Finish)> {
    let v = vp.read(cx);
    let doc = v.doc();
    let m = &material::entry(doc, material)?;
    let mut g = Graph::of_material(m);
    if let Some(e) = cx.try_global::<Editor>() {
        for n in &mut g.nodes {
            n.open = e
                .open
                .iter()
                .filter(|(m, id, _)| m == material && *id == n.id)
                .map(|(_, _, lead)| lead.clone())
                .collect();
            n.no_preview = e.hide_previews || e.hidden.iter().any(|(m, id)| m == material && *id == n.id);
        }
        g.place(&e.placed);
        g.place(&e.live);
    }
    Some((g, material::own_finish(m)?))
}

/// The group lead whose fold caret lies under `x` (graph units) on `row`.
pub fn caret_at(n: &Node, row: &Row, x: f32) -> Option<&'static str> {
    let Row::Input(key) = row else { return None };
    layout::group(n, key)?;
    (x < n.pos.0 + ROW_PAD + CARET).then_some(*key)
}

pub fn toggle_group(e: &mut Editor, material: &str, node: &str, lead: &str) {
    match e.open.iter().position(|(m, id, l)| m == material && id == node && l == lead) {
        Some(k) => {
            e.open.remove(k);
        }
        None => e.open.push((material.into(), node.into(), lead.into())),
    }
}

/// One graph edit as an undo step; a `fold` key folds a drag's writes into one step. Whether it was made.
pub fn edit(vp: &Entity<Viewport>, material: &str, e: Edit, fold: Option<String>, cx: &mut App) -> bool {
    let id = material.to_string();
    vp.update(cx, |v, cx| {
        let key = fold.map(|k| format!("graph:{id}:{k}"));
        let label = Some(t_("shader.title"));
        let edited = v.edit_step(key, label, move |d| shader_graph::apply(d, &id, &e), cx);
        edited.inspect_err(|err| log::warn!("shader graph: not edited: {err}")).is_ok()
    })
}

type Pending = Box<dyn FnOnce(&mut App)>;

thread_local! {
    static PENDING: std::cell::RefCell<Option<Pending>> = const { std::cell::RefCell::new(None) };
}

/// Runs only the last of the writes a drag asks for before the next frame. A mouse reports many moves per frame, and
/// each write copies and compares the document.
pub fn coalesce(window: &mut Window, cx: &mut App, write: impl FnOnce(&mut App) + 'static) {
    if PENDING.replace(Some(Box::new(write))).is_none() {
        window.on_next_frame(|_, cx| flush(cx));
        cx.refresh_windows();
    }
}

/// Runs the write still waiting, before the drag that asked for it ends.
pub fn flush(cx: &mut App) {
    if let Some(write) = PENDING.take() {
        write(cx);
    }
}

pub fn drop_pending() {
    PENDING.take();
}

/// A press inside a control of `node`'s card that takes the press for itself.
pub fn press_in(node: &str, cx: &mut App) {
    if !cx.try_global::<Editor>().is_some_and(|e| e.shown) {
        return;
    }
    let e = cx.global_mut::<Editor>();
    e.choice = None;
    select(e, node, false);
}

pub fn close_step(vp: &Entity<Viewport>, cx: &mut App) {
    vp.update(cx, |v, _| v.close_step());
}

/// A material node input written to the material field it stands for, as the Material tab writes it.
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
            log::warn!("shader graph: color not set: {e}");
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

/// The options of a choice param of `n`, None for any other row.
pub fn choice_options(n: &Node, key: &str) -> Option<&'static [&'static str]> {
    match n.spec()?.params.iter().find(|p| p.0 == key)?.1 {
        Param::Choice(options) => Some(options),
        _ => None,
    }
}

/// A choice list's columns, each its caption's key and how many of the `len` options it holds. The long lists stand
/// side by side, so none of them scrolls.
pub fn choice_columns(kind: &str, key: &str, len: usize) -> Vec<(Option<&'static str>, usize)> {
    match (kind, key) {
        ("math", "op") => shader_graph::MATH_GROUPS.iter().map(|(name, n)| (Some(*name), *n)).collect(),
        ("blend", "mode") => vec![(None, len.div_ceil(2)), (None, len / 2)],
        _ => vec![(None, len)],
    }
}

/// The option in the next column over from `at`, as far down as `at` is in its own.
pub fn beside(columns: &[(Option<&str>, usize)], at: usize, right: bool) -> usize {
    let starts: Vec<usize> = columns.iter().scan(0, |sum, c| Some(std::mem::replace(sum, *sum + c.1))).collect();
    let Some(now) = starts.iter().rposition(|s| *s <= at) else { return at };
    let next = if right { (now + 1).min(columns.len() - 1) } else { now.saturating_sub(1) };
    starts[next] + (at - starts[now]).min(columns[next].1.saturating_sub(1))
}

/// The list a press on a choice field opens, the keyboard starting on the option shown.
pub fn open_choice(n: &Node, key: &str) -> Option<ChoiceMenu> {
    let options = choice_options(n, key)?;
    let active = options.iter().position(|o| *o == n.choice(key)).unwrap_or(0);
    Some(ChoiceMenu { node: n.id.clone(), key: key.into(), active })
}

/// The bottom left corner of a choice row's value box in graph units, where its list opens.
pub fn choice_anchor(n: &Node, key: &str) -> Option<(f32, f32)> {
    let k = layout::rows(n).iter().position(|r| matches!(r, Row::Param(p) if *p == key))?;
    let x = n.pos.0 + layout::width(n) - ROW_PAD - CHOICE_W;
    Some((x, layout::row_y(n, k) + (layout::ROW + FIELD_H) / 2.0))
}

/// Sets a choice param from its list as one undo step of its own, and closes the list.
pub fn pick_choice(vp: &Entity<Viewport>, material: &str, node: &str, key: &str, value: &str, cx: &mut App) {
    close_step(vp, cx);
    let e = Edit::Param { id: node.into(), key: key.into(), value: json!(value) };
    edit(vp, material, e, None, cx);
    close_step(vp, cx);
    if cx.has_global::<Editor>() {
        cx.global_mut::<Editor>().choice = None;
    }
    cx.refresh_windows();
}

fn hundredths(v: f32) -> f32 {
    (v * 100.0).round() / 100.0
}

/// Where a row's value field starts and ends, in graph units.
pub fn field_span(n: &Node) -> (f32, f32) {
    let x1 = n.pos.0 + layout::width(n) - ROW_PAD;
    (x1 - value_field::W, x1)
}

/// Where a fraction row's slider track starts and ends, in graph units.
pub fn track_span(n: &Node) -> (f32, f32) {
    let x1 = field_span(n).0 - S_2;
    (x1 - TRACK_W, x1)
}

/// The value a press at `x` (graph units) sets on a slider row's track, snapped to hundredths.
pub fn slider_value(n: &Node, x: f32, lo: f32, hi: f32) -> f32 {
    let (x0, x1) = track_span(n);
    let frac = ((x - x0) / (x1 - x0)).clamp(0.0, 1.0);
    hundredths(lo + frac * (hi - lo))
}

/// The value a drag of `dx` graph units across a value field scrubs `start` to, a fraction row as fast as its track.
pub fn scrub_value(start: f32, dx: f32, lo: f32, hi: f32) -> f32 {
    let span = if value_field::is_fraction(lo, hi) { TRACK_W } else { SCRUB_SPAN };
    let part = dx / span;
    let part = if lo < 0.0 && hi - lo >= WIDE { part.powi(3) } else { part };
    hundredths(start + part * (hi - lo)).clamp(lo, hi)
}

/// What a press at `x` on a float row of `n` from `lo` to `hi` does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RowPress {
    Field,
    Track,
    Card,
}

pub fn row_press(n: &Node, x: f32, lo: f32, hi: f32) -> RowPress {
    let (t0, t1) = track_span(n);
    let knob = KNOB / 2.0;
    if x >= field_span(n).0 {
        RowPress::Field
    } else if value_field::is_fraction(lo, hi) && x >= t0 - knob && x <= t1 + knob {
        RowPress::Track
    } else {
        RowPress::Card
    }
}

/// A typed value written as one undo step of its own, from a node row or the Material tab.
pub fn set_typed(vp: &Entity<Viewport>, material: &str, node: &str, key: &str, v: f32, cx: &mut App) {
    let Some((g, _)) = graph_of(vp, material, cx) else { return };
    let Some(n) = g.node(node) else { return };
    close_step(vp, cx);
    write_value(vp, material, n, key, v, cx);
    close_step(vp, cx);
}

/// The start of every editor value field's id.
const FIELD: &str = "sh-";

fn field_id(node: &str, key: &str) -> String {
    format!("{FIELD}{node}-{key}")
}

/// The range of a float row, None for a row that is not a slider.
pub fn slider_range(n: &Node, row: &Row) -> Option<(f32, f32)> {
    match row {
        Row::Param(key) => n.spec()?.params.iter().find(|p| p.0 == *key).and_then(|p| match p.1 {
            Param::Float { lo, hi, .. } | Param::Whole { lo, hi, .. } => Some((lo, hi)),
            _ => None,
        }),
        Row::Input(key) => {
            let i = n.input(key)?;
            (matches!(i.socket, Socket::Float | Socket::Whole) && !n.links.contains_key(*key)).then_some((i.lo, i.hi))
        }
        Row::Output(_) | Row::Stop | Row::Plot(_) | Row::Point => None,
    }
}

/// The switch a row is, its whole row flips it.
fn switch_of(n: &Node, row: &Row) -> Option<&'static str> {
    let Row::Input(key) = row else { return None };
    (n.input(key)?.socket == Socket::Switch).then_some(*key)
}

/// A number row's text, a whole number without a fraction.
pub fn shown(n: &Node, key: &str, v: f32) -> String {
    if n.whole(key) {
        format!("{v:.0}")
    } else {
        format!("{v:.2}")
    }
}

fn write_value(vp: &Entity<Viewport>, material: &str, n: &Node, key: &str, v: f32, cx: &mut App) {
    let v = if n.whole(key) { v.round() } else { v };
    if n.kind == PRINCIPLED {
        set_principled(vp, material, key, v, cx);
    } else {
        set_param(vp, material, &n.id, key, shader_graph::rounded(v), cx);
    }
}

fn write_soon(vp: &Entity<Viewport>, material: &str, n: &Node, key: &str, v: f32, window: &mut Window, cx: &mut App) {
    let (vp, material, n, key) = (vp.clone(), material.to_string(), n.clone(), key.to_string());
    coalesce(window, cx, move |cx| write_value(&vp, &material, &n, &key, v, cx));
}

fn slide_to(vp: &Entity<Viewport>, material: &str, node: &str, key: &str, (lo, hi): (f32, f32), to: f32, cx: &mut App) {
    let Some((g, f)) = graph_of(vp, material, cx) else { return };
    let Some(n) = g.node(node) else { return };
    let now = n.value(key, &f);
    let shown = now.clamp(lo, hi);
    // A knob at the track's end may stand for a value past it, so a press anywhere on it is no move.
    let on_knob = now != shown && (to - shown).abs() <= (hi - lo) * KNOB / 2.0 / TRACK_W;
    if !on_knob && super::knob_moves(lo, hi, now, to) {
        write_value(vp, material, n, key, to, cx);
    }
}

/// Picks the nodes and gives the editor the keys, as the pointer over it would.
#[cfg(feature = "shot")]
pub fn pick_for_shot(ids: &str, cx: &mut App) {
    let e = cx.global_mut::<Editor>();
    e.selected = ids.split(',').map(String::from).collect();
    e.hovered = true;
    cx.refresh_windows();
}

pub(super) fn select(e: &mut Editor, id: &str, add: bool) {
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

fn on_down(ev: &MouseDownEvent, vp: &Entity<Viewport>, window: &mut Window, cx: &mut App) {
    if crate::ui::colour_picker::any_open(cx) {
        return;
    }
    let Some(material) = cx.try_global::<Editor>().and_then(|e| e.material.clone()) else { return };
    let Some((g, f)) = graph_of(vp, &material, cx) else { return };
    let e = cx.global::<Editor>().clone();
    let local = e.local(ev.position);
    let p = e.to_graph(local);
    let mut next = e.clone();
    next.choice = None;
    // Note: a Material tab slider leaves its step open, Esc on this drag must not take that one back.
    if ev.button == MouseButton::Left {
        close_step(vp, cx);
    }
    let mut pick = None;
    let mut name = None;
    match ev.button {
        MouseButton::Middle => next.drag = Drag::Pan(ev.position),
        MouseButton::Right if ev.modifiers.control => next.drag = Drag::Cut(vec![p]),
        MouseButton::Left => match layout::hit(&stacked(&g, &e.selected), p) {
            Hit::Output(id) => {
                next.press = Some((End::From(id.clone()), p));
                next.drag = Drag::Link { from: Some(id), to: None, at: p };
            }
            Hit::Input(id, input) => {
                next.press = Some((End::Into(id.clone(), input.clone()), p));
                let n = g.node(&id);
                let fed = n.filter(|n| !n.legacy(&input)).and_then(|n| n.links.get(&input)).cloned();
                if let Some(from) = fed {
                    next.drag = Drag::Link { from: Some(from), to: None, at: p };
                } else {
                    next.drag = Drag::Link { from: None, to: Some((id, input)), at: p };
                }
            }
            Hit::Row(id, row) => {
                let n = g.node(&id).expect("hit");
                select(&mut next, &id, false);
                if let Some(lead) = caret_at(n, &row, p.0) {
                    toggle_group(&mut next, &material, &id, lead);
                } else if let Some((lo, hi)) = slider_range(n, &row) {
                    let key = match row {
                        Row::Param(k) | Row::Input(k) => k.to_string(),
                        Row::Output(_) | Row::Stop | Row::Plot(_) | Row::Point => unreachable!(),
                    };
                    match row_press(n, p.0, lo, hi) {
                        RowPress::Track => {
                            slide_to(vp, &material, &id, &key, (lo, hi), slider_value(n, p.0, lo, hi), cx);
                            next.drag = Drag::Value { node: id, key, lo, hi };
                        }
                        RowPress::Field if !value_field::is_active(cx, &field_id(&id, &key)) => {
                            let start = n.value(&key, &f);
                            next.drag = Drag::Field { node: id, key, lo, hi, from: p.0, start, moved: false };
                        }
                        RowPress::Field => {}
                        RowPress::Card => next.drag = node_drag(&g, &next.selected, p),
                    }
                } else if let Some(key) = switch_of(n, &row) {
                    write_value(vp, &material, n, key, if n.value(key, &f) > 0.5 { 0. } else { 1. }, cx);
                    close_step(vp, cx);
                } else if let Row::Param(key) = row {
                    let choice = n.spec().and_then(|s| s.params.iter().find(|q| q.0 == key)).map(|q| q.1);
                    if matches!(choice, Some(Param::Choice(_))) {
                        next.choice = open_choice(n, key);
                    } else if matches!(choice, Some(Param::Picture | Param::Code)) {
                        pick = Some(id.clone());
                    } else if !matches!(choice, Some(Param::Colour(_) | Param::Stops | Param::Material)) {
                        next.drag = node_drag(&g, &next.selected, p);
                    }
                } else if !matches!(row, Row::Stop | Row::Plot(_) | Row::Point)
                    && !matches!(row, Row::Input(k) if n.input(k).is_some_and(|i| i.socket == Socket::Color))
                {
                    next.drag = node_drag(&g, &next.selected, p);
                }
            }
            Hit::Eye(id) => match g.node(&id).filter(|n| n.is_reroute()) {
                Some(n) => {
                    let wires = json!(if n.by_name() { "asWire" } else { "asName" });
                    edit(vp, &material, Edit::Param { id, key: "wires".into(), value: wires }, None, cx);
                }
                None => next.toggle_preview(&material, &id),
            },
            Hit::Header(id) if ev.click_count == 2 => name = Some(Named::Node(id)),
            Hit::Frame(id) if ev.click_count == 2 => name = Some(Named::Frame(id)),
            Hit::Header(id) => {
                select(&mut next, &id, ev.modifiers.shift);
                next.drag = node_drag(&g, &next.selected, p);
            }
            Hit::Frame(id) => {
                let nodes = g.frame(&id).map(|f| f.nodes.clone()).unwrap_or_default();
                node_selection::pick_all(&mut next.selected, &nodes, ev.modifiers.shift);
                next.drag = node_drag(&g, &next.selected, p);
            }
            Hit::Fold(id) => {
                let folded = g.frame(&id).is_some_and(|f| !f.folded);
                edit(vp, &material, Edit::Fold { frame: id, folded }, None, cx);
            }
            Hit::None => {
                let before = next.selected.clone();
                if !ev.modifiers.shift {
                    next.selected.clear();
                }
                let keep = next.selected.clone();
                next.drag = Drag::Box { start: p, at: p, keep, before };
            }
        },
        _ => {}
    }
    *cx.global_mut::<Editor>() = next;
    cx.refresh_windows();
    if let Some(node) = pick {
        if g.node(&node).is_some_and(|n| n.kind == SCRIPT) {
            script_node::open(vp, &material, &node, window, cx);
        } else {
            picture_node::choose(vp, &material, &node, window, cx);
        }
    }
    if let Some(what) = name {
        node_names::start(vp, &material, what, window, cx);
    }
}

fn node_drag(g: &Graph, selected: &[String], start: (f32, f32)) -> Drag {
    let from = g.whole_cards(selected).iter().filter_map(|id| g.node(id).map(|n| (id.clone(), n.pos))).collect();
    Drag::Nodes { start, from }
}

fn on_move(ev: &MouseMoveEvent, vp: &Entity<Viewport>, window: &mut Window, cx: &mut App) {
    if ev.pressed_button.is_none() {
        lost_up(vp, window, cx);
    }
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
            let moved = !e.live.is_empty() || by.0.hypot(by.1) * e.zoom > NODE_SLOP;
            if moved && !from.is_empty() {
                let mut at: Vec<_> = from.iter().map(|(id, (x, y))| (id.clone(), (x + by.0, y + by.1))).collect();
                let still = next.placed.iter().filter(|(id, _)| !from.iter().any(|f| f.0 == *id));
                at.extend(still.cloned());
                next.live = at;
                let one = from.first().filter(|_| from.len() == 1);
                (next.into, next.over) = (None, None);
                if let Some((mut g, _)) = graph_of(vp, &material, cx) {
                    g.place(&next.live);
                    next.into = one.and_then(|(id, _)| shader_guide::wire_under(&g, id));
                    next.over = node_selection::joins(&g, from, p);
                }
            }
        }
        Drag::Link { from, to, .. } => {
            take_off(vp, &material, &e, p, cx);
            next.drag = Drag::Link { from: from.clone(), to: to.clone(), at: p };
        }
        Drag::Cut(points) => {
            let mut points = points.clone();
            points.push(p);
            next.drag = Drag::Cut(points);
        }
        Drag::Box { start, keep, before, .. } => {
            if let Some((g, _)) = graph_of(vp, &material, cx) {
                next.selected = keep.clone();
                if !e.still(*start, p) {
                    next.selected.extend(g.in_box(*start, p).into_iter().filter(|id| !keep.contains(id)));
                }
            }
            next.drag = Drag::Box { start: *start, at: p, keep: keep.clone(), before: before.clone() };
        }
        Drag::Value { node, key, lo, hi } => {
            if let Some((g, _)) = graph_of(vp, &material, cx) {
                if let Some(n) = g.node(node) {
                    let (to, range) = (slider_value(n, p.0, *lo, *hi), (*lo, *hi));
                    let (vp, material, node, key) = (vp.clone(), material.clone(), node.clone(), key.clone());
                    coalesce(window, cx, move |cx| slide_to(&vp, &material, &node, &key, range, to, cx));
                }
            }
        }
        Drag::Field { node, key, lo, hi, from, start, moved } => {
            let dx = p.0 - from;
            if *moved || dx.abs() > SCRUB_SLOP {
                if let Some((g, _)) = graph_of(vp, &material, cx) {
                    if let Some(n) = g.node(node) {
                        write_soon(vp, &material, n, key, scrub_value(*start, dx, *lo, *hi), window, cx);
                    }
                }
                let (node, key) = (node.clone(), key.clone());
                next.drag = Drag::Field { node, key, lo: *lo, hi: *hi, from: *from, start: *start, moved: true };
            }
        }
    }
    *cx.global_mut::<Editor>() = next;
    cx.refresh_windows();
}

/// Takes a wire off the input it was pressed on as the pointer leaves the socket for `p`. A click never gets here, a
/// write would end the redo history.
fn take_off(vp: &Entity<Viewport>, material: &str, e: &Editor, p: (f32, f32), cx: &mut App) {
    let Drag::Link { from: Some(from), at, .. } = &e.drag else { return };
    let Some((End::Into(to, input), start)) = &e.press else { return };
    if !e.still(*start, *at) || e.still(*start, p) {
        return;
    }
    let on = graph_of(vp, material, cx).is_some_and(|(g, _)| g.node(to).and_then(|n| n.links.get(input)) == Some(from));
    if on {
        edit(vp, material, Edit::Unlink { to: to.clone(), input: input.clone() }, Some("relink".into()), cx);
    }
}

/// Takes back what the drag wrote and ends it.
fn cancel_drag(vp: &Entity<Viewport>, cx: &mut App) {
    drop_pending();
    if matches!(cx.default_global::<Editor>().drag, Drag::Value { .. } | Drag::Field { .. } | Drag::Link { .. }) {
        vp.update(cx, |v, cx| v.revert_step("graph:", cx) || v.revert_step("material:", cx));
    }
    close_step(vp, cx);
    let e = cx.global_mut::<Editor>();
    if let Drag::Box { before, .. } = &e.drag {
        e.selected = before.clone();
    }
    e.stop_drag();
    cx.refresh_windows();
}

/// Ends a drag whose release never came, as over another window. Where it was let go is unknown, so moved nodes and
/// values stay as last shown but no wire is made, cut or spliced.
fn lost_up(vp: &Entity<Viewport>, window: &mut Window, cx: &mut App) {
    let Some(e) = cx.try_global::<Editor>() else { return };
    let last = e.to_graph(e.mouse);
    match e.drag {
        Drag::None => {}
        Drag::Link { .. } | Drag::Cut(_) | Drag::Field { moved: false, .. } => cancel_drag(vp, cx),
        _ => {
            let e = cx.global_mut::<Editor>();
            (e.into, e.over) = (None, None);
            let_go(last, vp, window, cx);
        }
    }
}

fn on_up(ev: &MouseUpEvent, vp: &Entity<Viewport>, window: &mut Window, cx: &mut App) {
    let Some(e) = cx.try_global::<Editor>() else { return };
    let_go(e.to_graph(e.local(ev.position)), vp, window, cx);
}

/// Ends the drag at `p` in graph units.
fn let_go(p: (f32, f32), vp: &Entity<Viewport>, window: &mut Window, cx: &mut App) {
    let Some(e) = cx.try_global::<Editor>().cloned() else { return };
    let Some(material) = e.material.clone() else { return };
    if e.drag == Drag::None {
        return;
    }
    flush(cx);
    // A click on a socket, which leaves its wire alone and asks what to plug in.
    if let Some((end, at)) = e.press.as_ref().filter(|(_, at)| matches!(e.drag, Drag::Link { .. }) && e.still(*at, p)) {
        cancel_drag(vp, cx);
        let what = match end {
            End::Into(to, input) => For::Input { to: to.clone(), input: input.clone(), panel: false },
            End::From(_) => For::Loose(end.clone(), (at.0 + layout::COL_GAP, at.1)),
        };
        let anchor = if matches!(end, End::Into(..)) { Anchor::TopRight } else { Anchor::TopLeft };
        pick_source(vp, &material, what, p, anchor, window, cx);
        return;
    }
    let mut loose = None;
    match &e.drag {
        Drag::Nodes { from, .. } if !e.live.is_empty() => {
            let at = e.live.clone();
            let put = match (&e.into, from.as_slice()) {
                (Some((to, input)), [(node, _)]) => {
                    Edit::Splice { at, node: node.clone(), to: to.clone(), input: input.clone() }
                }
                _ => Edit::Place(at),
            };
            let put = match e.over.clone() {
                Some(frame) => {
                    let g = graph_of(vp, &material, cx).map(|(g, _)| g);
                    let loose = |id: &String| g.as_ref().is_some_and(|g| g.frame_of(id).is_none());
                    let nodes = from.iter().map(|f| f.0.clone()).filter(loose).collect();
                    Edit::Framed { frame, nodes, edit: Box::new(put) }
                }
                None => put,
            };
            edit(vp, &material, put, None, cx);
            cx.global_mut::<Editor>().placed.clear();
        }
        Drag::Link { from, to, .. } => {
            take_off(vp, &material, &e, p, cx);
            if let Some((g, _)) = graph_of(vp, &material, cx) {
                let link = match (from, to, layout::hit(&stacked(&g, &e.selected), p)) {
                    (Some(from), None, Hit::Input(to, input)) => Some((from.clone(), to, input)),
                    (None, Some((to, input)), Hit::Output(from)) => Some((from, to.clone(), input.clone())),
                    // A wire pulled off an input that was fed is only taken out.
                    (_, _, Hit::None) if from.is_none() || matches!(e.press, Some((End::From(_), _))) => {
                        loose = e.press.as_ref().map(|(end, _)| end.clone());
                        None
                    }
                    _ => None,
                };
                if let (Some(from), Hit::Output(of)) = (from, layout::hit(&stacked(&g, &e.selected), p)) {
                    if shader_guide::fits(&g, Some(from), None, &of, None) {
                        edit(vp, &material, Edit::TakeOver { from: from.clone(), of }, None, cx);
                    }
                }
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
        Drag::Field { node, key, lo, hi, start, moved: false, .. } => {
            let text = graph_of(vp, &material, cx)
                .and_then(|(g, _)| g.node(node).map(|n| shown(n, key, *start)))
                .unwrap_or_default();
            let (v, mid, nid, k) = (vp.clone(), material.clone(), node.clone(), key.clone());
            let commit = std::rc::Rc::new(move |x, cx: &mut App| set_typed(&v, &mid, &nid, &k, x, cx));
            value_field::begin(value_field::Entry::new(field_id(node, key), text, (*lo, *hi), commit), cx);
        }
        _ => {}
    }
    close_step(vp, cx);
    cx.global_mut::<Editor>().stop_drag();
    if let Some(end) = loose {
        pick_source(vp, &material, For::Loose(end, p), p, Anchor::TopLeft, window, cx);
    }
    cx.refresh_windows();
}

/// Opens the source picker at `p` of the graph.
fn pick_source(
    vp: &Entity<Viewport>,
    material: &str,
    what: For,
    p: (f32, f32),
    anchor: Anchor,
    window: &mut Window,
    cx: &mut App,
) {
    let e = cx.global::<Editor>();
    let gap = if anchor == Anchor::TopLeft { S_2 } else { -S_2 };
    let at = to_window(e, e.area.origin, p) + point(px(gap), px(S_2));
    source_picker::open(vp, material, what, (at, anchor), window, cx);
}

fn on_wheel(ev: &ScrollEvent, cx: &mut App) {
    let e = cx.default_global::<Editor>();
    if ev.source == ScrollSource::Touch {
        // Note: Started also comes for one finger, to ask whether something here scrolls.
        if ev.touch_phase == TouchPhase::Moved {
            let d = ev.delta.pixel_delta(px(WHEEL_LINE));
            e.pan = (e.pan.0 + d.x.as_f32(), e.pan.1 + d.y.as_f32());
            cx.refresh_windows();
        }
        return;
    }
    let dy = ev.delta.pixel_delta(px(WHEEL_LINE)).y.as_f32();
    if dy == 0.0 {
        return;
    }
    let at = e.local(ev.position);
    e.zoom_at(at, if dy > 0.0 { 1.1 } else { 1.0 / 1.1 });
    cx.refresh_windows();
}

pub fn node_name(kind: &str) -> String {
    match shader_graph::spec(kind) {
        Some(_) => t_(&format!("shader.node.{kind}")),
        None => t_("shader.node.unknown"),
    }
}

/// Whether a text field or dialog holds the keys. The workspace root adds Input itself while the editor wants keys,
/// so only deeper contexts count.
pub fn typed_elsewhere(stack: &[KeyContext]) -> bool {
    stack.iter().any(|c| !c.contains("Workspace") && (c.contains("Input") || c.contains(crate::commands::MODAL)))
}

/// The editor's keys while the pointer is over it or drags from it. True when used.
pub fn key(ks: &Keystroke, vp: &Entity<Viewport>, window: &mut Window, cx: &mut App) -> bool {
    let Some(e) = cx.try_global::<Editor>().cloned() else { return false };
    let Some(material) = e.material.clone().filter(|_| e.shown) else { return false };
    if source_picker::is_open(cx) || material_picker::is_open(cx) || typed_elsewhere(&window.context_stack()) {
        return false;
    }
    let m = &ks.modifiers;
    if let Some(open) = e.choice.clone() {
        let options = graph_of(vp, &material, cx)
            .and_then(|(g, _)| g.node(&open.node).and_then(|n| choice_options(n, &open.key)))
            .unwrap_or_default();
        let last = options.len().saturating_sub(1);
        let active = match ks.key.as_str() {
            "escape" => {
                cx.global_mut::<Editor>().choice = None;
                cx.refresh_windows();
                return true;
            }
            "enter" | "space" => {
                if let Some(v) = options.get(open.active) {
                    pick_choice(vp, &material, &open.node, &open.key, v, cx);
                }
                return true;
            }
            "up" => open.active.saturating_sub(1),
            "down" => (open.active + 1).min(last),
            "home" => 0,
            "end" => last,
            "left" | "right" => {
                let kind = graph_of(vp, &material, cx).and_then(|(g, _)| Some(g.node(&open.node)?.kind.clone()));
                let columns = choice_columns(kind.as_deref().unwrap_or(""), &open.key, options.len());
                beside(&columns, open.active, ks.key == "right")
            }
            _ => return false,
        };
        cx.global_mut::<Editor>().choice = Some(ChoiceMenu { active, ..open });
        cx.refresh_windows();
        return true;
    }
    if m.secondary(cx) && !m.alt && e.drag == Drag::None && e.hovered {
        return node_selection::shortcut(&ks.key, m.shift, vp, &material, window, cx);
    }
    if m.control || m.alt || m.platform {
        return false;
    }
    if ks.key == "escape" && !m.shift && e.drag != Drag::None {
        cancel_drag(vp, cx);
        return true;
    }
    if !e.hovered {
        return false;
    }
    match (ks.key.as_str(), m.shift) {
        // The graph waits for an open colour picker.
        ("a" | "d", true) | ("x" | "delete" | "m" | "f2" | "home", false) if crate::ui::colour_picker::any_open(cx) => {
        }
        ("a", true) => {
            let at = e.to_graph(e.mouse);
            pick_source(vp, &material, For::Add(at), at, Anchor::TopLeft, window, cx);
        }
        ("x" | "delete", false) => node_selection::act(Act::Delete, vp, &material, window, cx),
        ("m", false) => node_selection::act(Act::Mute, vp, &material, window, cx),
        ("d", true) => node_selection::act(Act::Duplicate, vp, &material, window, cx),
        ("f2", false) => node_selection::act(Act::Rename, vp, &material, window, cx),
        ("home", false) => {
            if let Some((g, _)) = graph_of(vp, &material, cx) {
                let size = (e.area.size.width.as_f32(), e.area.size.height.as_f32());
                cx.global_mut::<Editor>().frame(&g, size);
            }
        }
        _ => return false,
    }
    cx.refresh_windows();
    true
}

pub fn socket_colour(t: &Theme, s: Socket) -> Rgb {
    match s {
        Socket::Float | Socket::Switch => t.text_dim,
        Socket::Whole => t.axis_x,
        Socket::Color => t.warn,
        Socket::Vector => t.axis_y,
        Socket::Normal => t.axis_z,
        Socket::Height => t.text,
        Socket::Shader => t.accent,
    }
}

/// The corners of a vector's socket, a soft square where every other one is a dot.
pub(super) const VECTOR_ROUND: f32 = 0.3;

/// The dot before a node's title: the accent on the material and its output, else the colour of what it gives.
pub fn mark_colour(t: &Theme, n: &Node) -> Rgb {
    match n.output() {
        _ if n.kind == PRINCIPLED || n.kind == OUTPUT => t.accent,
        Some(s) => socket_colour(t, s),
        None => t.text_mute,
    }
}

/// A node is the kit's solid float card, with a tighter corner as nodes sit small and many. The card stays opaque
/// while muted, only its contents dim, so nothing behind it shows through.
pub fn node_look(t: &Theme) -> Look {
    let mut l = card::look(t, card::Kind::Solid);
    // Note: --float-bg-solid is slightly translucent, laid on the canvas colour here so wires never show through.
    l.bg = crate::motion::layer(l.bg, t.viewport_bg);
    l.radius = R_MD;
    l.text = FS_11;
    l
}

/// The selection outline, drawn over the card and its rows so no row or field covers it.
pub fn outline_look(t: &Theme, selected: bool) -> Option<Look> {
    selected.then(|| {
        let mut l = Look::new(t);
        l.radius = R_MD;
        l.edge = t.accent;
        l.edge_w = BORDER;
        l.squircle = node_look(t).squircle;
        l.shadow = vec![css_shadow(0., 0., 0., FIELD_RING, t.accent_mix(0.14))];
        l
    })
}

/// What a muted node's header and rows are drawn at.
pub fn content_opacity(muted: bool) -> f32 {
    if muted {
        DISABLED
    } else {
        1.
    }
}

pub fn title_look(t: &Theme) -> Look {
    let mut l = card::title_look(t);
    l.text = FS_12;
    l.weight = W_600;
    l
}

/// A value row's box, the inspector's number field at the row's height.
pub fn field_look(t: &Theme, hover: bool) -> Look {
    let s = if hover { Status::HOVER } else { Status::REST };
    let mut l = field::look(t, field::Kind::Param, field::Check::Fine, s);
    l.radius = R_SM;
    l.squircle = true;
    l.text = FS_11;
    l
}

/// A look drawn at the editor's zoom. Edges and shadows stay at one pixel so a far node still reads.
pub(super) fn zoomed<E: Styled>(l: &Look, z: f32, e: E) -> E {
    let e = e
        .bg(l.bg)
        .text_color(l.fg)
        .text_size(px((l.text * z).max(5.0)))
        .font_weight(l.weight)
        .rounded(px(l.radius * z))
        .opacity(l.opacity)
        .shadow(l.shadow.clone());
    let e = if l.edge_w > 0. { e.border(px(l.edge_w)).border_color(l.edge) } else { e };
    if l.squircle {
        e.squircle()
    } else {
        e
    }
}

fn socket_of(n: &Node, output: &str) -> Socket {
    n.outputs().iter().find(|o| o.0 == output).map_or(Socket::Float, |o| o.1)
}

/// The outputs named for what they give rather than for their kind.
const NAMED_OUTPUTS: [&str; 31] = [
    "alpha",
    "random",
    "joint",
    "turn",
    "warp",
    "cover",
    "unseen",
    "world",
    "body",
    "box",
    "camera",
    "window",
    "facing",
    "view",
    "reflection",
    "distance",
    "depth",
    "direction",
    "close",
    "toward",
    "center",
    "size",
    "x",
    "y",
    "z",
    "pores",
    "rays",
    "fiber",
    "height",
    "along",
    "knot",
];

pub(super) fn output_label(n: &Node, key: &str, s: Socket) -> String {
    if let Some(own) = script::label(n, key, true) {
        return own;
    }
    t_(match s {
        _ if NAMED_OUTPUTS.contains(&key) => return t_(&format!("shader.out.{key}")),
        _ if n.kind == "solidwood" && key == "value" => "shader.out.value",
        Socket::Vector if key != "normal" => "shader.out.vector",
        Socket::Float | Socket::Whole | Socket::Switch => "shader.out.fac",
        Socket::Color => "shader.out.color",
        Socket::Vector | Socket::Normal => "shader.out.normal",
        Socket::Height => "shader.out.displacement",
        Socket::Shader => "shader.out.bsdf",
    })
}

pub fn input_label(key: &str) -> String {
    t_(&format!("shader.in.{key}"))
}

/// [`input_label`] with what the script of a Script node calls it.
pub fn label_on(n: &Node, key: &str) -> String {
    script::label(n, key, false).unwrap_or_else(|| input_label(key))
}

fn about_inputs(key: &str, inputs: &[&str]) -> String {
    let mut names: Vec<String> = Vec::new();
    for label in inputs.iter().map(|k| input_label(k)) {
        if !names.contains(&label) {
            names.push(label);
        }
    }
    crate::i18n::t_with(key, &[("inputs", names.join(", ").into())])
}

/// Says that the nodes behind `inputs` do not fit what the renderers draw.
pub fn too_big(inputs: &[&str]) -> String {
    about_inputs("shader.tooBig", inputs)
}

/// The line naming the inputs the renderers leave undrawn and why, None when they draw all of the graph.
pub fn not_drawn(material: &str, g: &Graph, own: &Finish, lib: &[Value]) -> Option<String> {
    use crate::viewport::shader_program::report;
    let whole = material_parts::made_of(g).map(|_| Whole::new(material, g, own, lib));
    let r = whole.as_ref().and_then(Whole::draw).map_or_else(|| report(g), |d| d.1);
    let line = |key: &str, inputs: &[&str]| (!inputs.is_empty()).then(|| about_inputs(key, inputs));
    let placed = || {
        let (n, output, _) = g.feed(g.through(g.principled()?.links.get("normal")?)?)?;
        shader_graph::gives_place(n, output).then(|| {
            crate::i18n::t_with("shader.placeAsNormal", &[("node", shader_guide::name_of(g, &n.id, node_name).into())])
        })
    };
    let hides = || {
        let n = whole.as_ref()?.hiding(g)?;
        Some(crate::i18n::t_with("shader.layerHides", &[("node", shader_guide::name_of(g, &n.id, node_name).into())]))
    };
    let lines: Vec<String> =
        [line("shader.tooBig", &r.too_big), line("shader.notDrawn", &r.undrawn), placed(), hides()]
            .into_iter()
            .flatten()
            .collect();
    (!lines.is_empty()).then(|| lines.join(". "))
}

/// The graph in drawing order, back to front: the selected nodes last, so a picked or dragged node sits above its
/// neighbours. Hit tests read the same order, so a press lands on the node drawn on top.
pub fn stacked(g: &Graph, selected: &[String]) -> Graph {
    let mut out = g.clone();
    let (mut front, back): (Vec<Node>, Vec<Node>) = out.nodes.drain(..).partition(|n| selected.contains(&n.id));
    out.nodes = back;
    out.nodes.append(&mut front);
    out
}

fn to_window(e: &Editor, origin: Point<Pixels>, p: (f32, f32)) -> Point<Pixels> {
    let a = e.to_area(p);
    point(origin.x + px(a.0), origin.y + px(a.1))
}

fn noodle(e: &Editor, origin: Point<Pixels>, a: (f32, f32), b: (f32, f32), colour: Rgb, window: &mut Window) {
    stroke(e, origin, (a, b), 2.0, colour, window);
}

fn stroke(
    e: &Editor,
    origin: Point<Pixels>,
    (a, b): ((f32, f32), (f32, f32)),
    w: f32,
    colour: Rgb,
    window: &mut Window,
) {
    let (c1, c2) = layout::controls(a, b);
    let mut path = PathBuilder::stroke(px((w * e.zoom).max(BORDER)));
    path.move_to(to_window(e, origin, a));
    path.cubic_bezier_to(to_window(e, origin, b), to_window(e, origin, c1), to_window(e, origin, c2));
    if let Ok(path) = path.build() {
        window.paint_path(path, Hsla::from(colour));
    }
}

/// The colour of grid line `k`, every [`GRID_MAJOR`]th one a little stronger.
pub fn grid_colour(t: &Theme, k: i32) -> Rgb {
    if k.rem_euclid(GRID_MAJOR) == 0 {
        t.float_line()
    } else {
        t.toggle_hover()
    }
}

/// The back layer: the grid, then the wires, all under the nodes. A wire ends at its socket's centre, so the socket
/// drawn over the card hides the end.
fn paint_back(t: &Theme, g: &Graph, e: &Editor, bounds: Bounds<Pixels>, window: &mut Window) {
    let step = GRID * e.zoom;
    let (w, h) = (bounds.size.width.as_f32(), bounds.size.height.as_f32());
    for (vertical, pan, span) in [(true, e.pan.0, w), (false, e.pan.1, h)] {
        let minor = step >= GRID_MIN_STEP;
        let mut k = (-pan / step).ceil() as i32;
        loop {
            let at = pan + k as f32 * step;
            if at > span {
                break;
            }
            if minor || k.rem_euclid(GRID_MAJOR) == 0 {
                let line = if vertical {
                    Bounds::new(point(bounds.origin.x + px(at), bounds.origin.y), size(px(BORDER), bounds.size.height))
                } else {
                    Bounds::new(point(bounds.origin.x, bounds.origin.y + px(at)), size(bounds.size.width, px(BORDER)))
                };
                window.paint_quad(fill(line, Hsla::from(grid_colour(t, k))));
            }
            k += 1;
        }
    }
    for (from, to, input) in g.links() {
        let (Some(a), Some(b)) = (g.source_node(&from), g.node(&to)) else { continue };
        let Some((pa, pb)) = layout::wire(g, &from, &to, &input) else { continue };
        let colour = socket_colour(t, g.gives(&from).unwrap_or(Socket::Float));
        let fade = |c: Rgb| if a.muted { c.alpha(0.35) } else { c };
        let into = b.input(&input).map(|i| socket_colour(t, i.socket));
        match into.filter(|_| g.link_conversion(&to, &input).is_some_and(|c| c != Convert::Same)) {
            Some(into) => converted_noodle(e, bounds.origin, pa, pb, fade(colour), fade(into), window),
            None => noodle(e, bounds.origin, pa, pb, fade(colour), window),
        }
    }
}

/// The front layer, over every node: the wire being dragged and the cut line.
fn paint_front(t: &Theme, g: &Graph, e: &Editor, origin: Point<Pixels>, window: &mut Window) {
    match &e.drag {
        Drag::Link { from: Some(from), at: p, .. } => {
            if let Some(a) = layout::wire_start(g, from) {
                noodle(e, origin, a, *p, t.accent, window);
            }
        }
        Drag::Link { to: Some((to, input)), at: p, .. } => {
            if let Some(b) = layout::wire_end(g, to, input) {
                noodle(e, origin, *p, b, t.accent, window);
            }
        }
        Drag::Nodes { .. } => {
            let wire =
                e.into.as_ref().and_then(|(to, input)| layout::wire(g, g.node(to)?.links.get(input)?, to, input));
            if let Some(ends) = wire {
                stroke(e, origin, ends, 8.0, t.accent.alpha(0.25), window);
                stroke(e, origin, ends, 3.0, t.accent, window);
            }
        }
        Drag::Box { start, at, .. } if !e.still(*start, *at) => {
            let (a, b) = (to_window(e, origin, *start), to_window(e, origin, *at));
            let span = Bounds::from_corners(point(a.x.min(b.x), a.y.min(b.y)), point(a.x.max(b.x), a.y.max(b.y)));
            let tint = Hsla::from(t.accent_tint);
            window.paint_quad(quad(span, px(0.), tint, px(BORDER), Hsla::from(t.accent), BorderStyle::Solid));
        }
        Drag::Cut(points) if points.len() > 1 => {
            let mut path = PathBuilder::stroke(px(CUT_W)).dash_array(&[px(DASH.0), px(DASH.1)]);
            path.move_to(to_window(e, origin, points[0]));
            for p in &points[1..] {
                path.line_to(to_window(e, origin, *p));
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, Hsla::from(t.error));
            }
        }
        _ => {}
    }
}

/// A link whose value converts between socket types, its colour running from the output's socket to the input's.
fn converted_noodle(
    e: &Editor,
    origin: Point<Pixels>,
    a: (f32, f32),
    b: (f32, f32),
    from: Rgb,
    into: Rgb,
    window: &mut Window,
) {
    const STEPS: usize = 16;
    let line = layout::curve(a, b, STEPS);
    for (k, seg) in line.windows(2).enumerate() {
        let mut path = PathBuilder::stroke(px((2.0 * e.zoom).max(BORDER)));
        path.move_to(to_window(e, origin, seg[0]));
        path.line_to(to_window(e, origin, seg[1]));
        if let Ok(path) = path.build() {
            window.paint_path(path, Hsla::from(into.mix((k as f32 + 0.5) / STEPS as f32, from)));
        }
    }
}

/// A row's label, the inspector's `.param-row label`.
fn row_label(t: &Theme, label: String) -> Div {
    div().flex_1().min_w_0().truncate().text_color(rows::label_look(t).fg).child(label)
}

/// The value box of a row, drawn as the inspector's number field. A press or drag across the row still sets the
/// value by where it lands, see [`slider_value`].
fn value_box(t: &Theme, z: f32, id: String, value: impl IntoElement) -> motion::Transition<Stateful<Div>> {
    let (rest, hot) = (field_look(t, false), field_look(t, true));
    let wash = motion::Wash { edge: Some(hot.edge), ..Default::default() };
    let el = zoomed(&rest, z, div().id(SharedString::from(id.clone())));
    motion::hover_wash(SharedString::from(format!("{id}-wash")), el, wash)
        .flex_none()
        .w(px(CHOICE_W * z))
        .h(px(FIELD_H * z))
        .px(px(S_2 * z))
        .flex()
        .items_center()
        .gap(px(S_1 * z))
        .overflow_hidden()
        .whitespace_nowrap()
        .child(value)
}

/// A colour row's swatch, the size of the value boxes so it stays inside its row at every zoom.
pub fn swatch_size(z: f32) -> (f32, f32) {
    (VALUE_W * z, FIELD_H * z)
}

fn swatch(t: &Theme, z: f32, picker: ColourPicker) -> ColourPicker {
    let (w, h) = swatch_size(z);
    picker.swatch(w, h, field_look(t, false).radius * z)
}

/// The kit slider at the editor's zoom, its fill and knob inside the track's span.
fn track(t: &Theme, z: f32, frac: f32) -> Div {
    let knob = KNOB * z;
    div()
        .flex_none()
        .relative()
        .w(px(TRACK_W * z))
        .h(px(knob))
        .flex()
        .items_center()
        .child(
            div()
                .w_full()
                .h(px(TRACK_H * z))
                .rounded(px(R_PILL))
                .bg(t.line)
                .child(div().h_full().w(relative(frac)).rounded(px(R_PILL)).bg(t.accent)),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .left(px((frac * TRACK_W * z) - knob / 2.0))
                .size(px(knob))
                .rounded_full()
                .bg(t.accent)
                .border(px((2.0 * z).max(1.0)))
                .border_color(t.panel_2),
        )
}

/// A float row: its label, a slider track for a fraction, then the value field a click types into.
#[allow(clippy::too_many_arguments)]
fn float_row(t: &Theme, z: f32, n: &Node, key: &str, label: String, v: f32, (lo, hi): (f32, f32), cx: &App) -> Div {
    let id = field_id(&n.id, key);
    let frac = super::slider_frac(lo, hi, v);
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(S_2 * z))
        .child(row_label(t, label))
        .when(value_field::is_fraction(lo, hi), |d| d.child(track(t, z, frac)))
        .child(value_field::field(t, z, &id, shown(n, key, v), (value_field::W, FIELD_H), cx))
}

/// Whether the node gives a whole material, which a lit ball shows and a flat square cannot.
fn makes_material(n: &Node) -> bool {
    n.output() == Some(Socket::Shader)
}

impl Shell {
    /// The balls over the cards of the nodes that give a material.
    fn balls(
        &self,
        material: &str,
        (g, own, library): (&Graph, &Finish, &[Value]),
        seen: impl Fn(&Node) -> bool,
        cx: &App,
    ) -> Vec<Option<std::sync::Arc<RenderImage>>> {
        let scope = (self.viewport.entity_id().as_u64(), self.viewport.read(cx).opened());
        let whole = Whole::new(material, g, own, library);
        let mut wanted = vec![];
        let ball = |n: &Node| {
            let look = whole.look(&n.id).filter(|_| makes_material(n) && layout::preview_shown(n) && seen(n))?;
            let page = page_material(Some(&look));
            let key = previews::key::appearance_key(&page);
            let shown = previews::shown(scope, &material_parts::side_id(material, &n.id), &key, cx);
            wanted.push((key, page));
            match shown {
                Shown::Image(i) | Shown::Held(i) => Some(i),
                Shown::Dot => None,
            }
        };
        let out = g.nodes.iter().map(ball).collect();
        previews::want(Slot::Nodes, wanted, cx);
        out
    }
}

/// The band over a card's header with the node's output picture, an empty well until the GPU has made it.
fn preview_band(t: &Theme, z: f32, n: &Node, pic: Option<std::sync::Arc<RenderImage>>) -> Stateful<Div> {
    let well = field_look(t, false);
    let side = layout::PICTURE * z;
    let frame = zoomed(&well, z, div())
        .size(px(side))
        .overflow_hidden()
        .children(pic.map(|i| img(i).size_full().rounded(px(well.radius * z)).squircle().object_fit(ObjectFit::Cover)));
    div()
        .id(SharedString::from(format!("sh-pic-{}", n.id)))
        .h(px(layout::PREVIEW * z))
        .flex()
        .items_center()
        .justify_center()
        .border_b(px(BORDER))
        .border_color(t.float_line())
        .child(frame)
}

/// The header's preview switch, open eye while the picture shows. A reroute's is for its wires.
fn eye(t: &Theme, z: f32, n: &Node, shown: bool) -> motion::Transition<Stateful<Div>> {
    let tip = t_(match (n.is_reroute(), shown) {
        (true, true) => "shader.wires.hide",
        (true, false) => "shader.wires.show",
        (_, true) => "shader.preview.hide",
        (_, false) => "shader.preview.show",
    });
    let id = SharedString::from(format!("sh-eye-{}", n.id));
    motion::hover_wash(id.clone(), div().id(id), motion::Wash::bg(t.float_line()))
        .flex_none()
        .size(px((layout::EYE - 4.0) * z))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(R_SM * z))
        .squircle()
        .tooltip(tooltip::text(tip))
        .child(crate::ui::icon(if shown { "visible" } else { "hidden" }, (12.0 * z).max(4.0), t.text_mute))
}

/// Which color of the material the Material node's `key` is, and the one it has.
pub fn principled_color(key: &str, f: &Finish) -> (Colour, u32) {
    match shader_graph::principled_store(key) {
        Some(shader_graph::Store::Colour(Colour::Tint)) => (Colour::Tint, f.absorption_color),
        Some(shader_graph::Store::Colour(which)) => (which, which.shown(&Value::Null, f)),
        _ => (Colour::Base, f.base_color),
    }
}

#[allow(clippy::too_many_arguments)]
fn node_box(
    t: &Theme,
    e: &Editor,
    g: &Graph,
    n: &Node,
    name: String,
    f: &Finish,
    vp: &Entity<Viewport>,
    material: &str,
    pic: Option<std::sync::Arc<RenderImage>>,
    cx: &App,
) -> Stateful<Div> {
    let z = e.zoom;
    let (sx, sy) = e.to_area(n.pos);
    let selected = e.selected.contains(&n.id);
    let edge = node_look(t).edge_w;
    // Note: rows in a column would each round to a whole pixel and drift off their sockets, so both are put at their
    // own place. That place is inside the card's edge.
    let slot = |k: usize| {
        let y = layout::top(n) + layout::HEADER + k as f32 * layout::ROW;
        // A reroute's sockets sit at the middle of its header.
        let y = if n.is_reroute() { (layout::HEADER - layout::ROW) / 2.0 } else { y };
        div().absolute().top(px(y * z - edge)).h(px(layout::ROW * z)).flex().items_center()
    };
    let rows = layout::rows(n).into_iter().enumerate().map(|(k, row)| {
        let content: AnyElement = match &row {
            Row::Output(key) => {
                let s = socket_of(n, key);
                div()
                    .flex_1()
                    .flex()
                    .justify_end()
                    .text_color(t.text_dim)
                    .child(output_label(n, key, s))
                    .into_any_element()
            }
            Row::Param(key) => {
                let spec = n.spec().and_then(|s| s.params.iter().find(|p| p.0 == *key)).map(|p| p.1);
                let label = t_(&format!("shader.param.{key}"));
                let id = field_id(&n.id, key);
                match spec {
                    Some(Param::Float { lo, hi, .. } | Param::Whole { lo, hi, .. }) => {
                        float_row(t, z, n, key, label, n.value(key, f), (lo, hi), cx).into_any_element()
                    }
                    Some(Param::Colour(default)) => {
                        let now = shader_graph::colour_param(n, key, default);
                        let (vp, mid, nid, k) = (vp.clone(), material.to_string(), n.id.clone(), key.to_string());
                        let picker = swatch(t, z, ColourPicker::new(SharedString::from(id), now)).on_change(
                            move |rgb, done, cx| {
                                set_param(&vp, &mid, &nid, &k, shader_graph::hex(rgb), cx);
                                if done {
                                    close_step(&vp, cx);
                                }
                            },
                        );
                        div()
                            .flex_1()
                            .flex()
                            .items_center()
                            .gap(px(S_2 * z))
                            .child(row_label(t, label))
                            .child(picker)
                            .into_any_element()
                    }
                    Some(Param::Choice(options)) => {
                        let now = n.text(key).filter(|v| options.contains(v)).unwrap_or(options[0]);
                        let value = div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .child(div().flex_1().min_w_0().truncate().child(t_(&format!("shader.op.{now}"))))
                            .child(crate::ui::icon("caretDown", FS_10 * z, t.text_dim));
                        let open = e.choice.as_ref().is_some_and(|c| c.node == n.id && c.key == *key);
                        div()
                            .flex_1()
                            .flex()
                            .items_center()
                            .gap(px(S_2 * z))
                            .cursor_pointer()
                            .child(row_label(t, label))
                            .child(value_box(t, z, id, value).when(open, |d| d.border_color(t.accent)))
                            .into_any_element()
                    }
                    Some(kind @ (Param::Picture | Param::Code)) => {
                        let (row, glyph) = match kind {
                            Param::Code => (script_node::row(g, n), "code"),
                            _ => (picture_node::file_row(n), "refImage"),
                        };
                        let ink = if row.warns { t.warn } else { t.text_dim };
                        let value = div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(S_1 * z))
                            .child(crate::ui::icon(if row.warns { "warning" } else { glyph }, FS_10 * z, ink))
                            .child(
                                div().min_w_0().truncate().when(row.warns, |d| d.text_color(t.warn)).child(row.text),
                            );
                        let tip = row.note;
                        div()
                            .flex_1()
                            .flex()
                            .items_center()
                            .gap(px(S_2 * z))
                            .cursor_pointer()
                            .child(row_label(t, label))
                            .child(
                                value_box(t, z, id, value)
                                    .when(row.warns, |d| d.border_color(t.warn))
                                    .when_some(tip, |d, tip| d.tooltip(crate::ui::tooltip::text(tip))),
                            )
                            .into_any_element()
                    }
                    Some(Param::Material) => {
                        let own = n.text("material").and_then(|id| material::entry(vp.read(cx).doc(), id));
                        let row = material_parts::name_row(n, own.as_slice());
                        let ink = if row.warns { t.warn } else { t.text_dim };
                        let value = div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(S_1 * z))
                            .child(crate::ui::icon(if row.warns { "warning" } else { "material" }, FS_10 * z, ink))
                            .child(
                                div().min_w_0().truncate().when(row.warns, |d| d.text_color(t.warn)).child(row.text),
                            );
                        let (tip, vp, mid, nid) = (row.note, vp.clone(), material.to_string(), n.id.clone());
                        div()
                            .id(SharedString::from(format!("{id}-row")))
                            .flex_1()
                            .flex()
                            .items_center()
                            .gap(px(S_2 * z))
                            .cursor_pointer()
                            .on_click(move |e, window, cx| {
                                material_parts::choose(&vp, &mid, &nid, e.position(), window, cx)
                            })
                            .child(row_label(t, label))
                            .child(
                                value_box(t, z, id, value)
                                    .when(row.warns, |d| d.border_color(t.warn))
                                    .when_some(tip, |d, tip| d.tooltip(crate::ui::tooltip::text(tip))),
                            )
                            .into_any_element()
                    }
                    Some(Param::Stops) => ramp_editor::bar(t, z, &id, vp, material, n, cx).into_any_element(),
                    Some(Param::Curve) | None => div().into_any_element(),
                }
            }
            Row::Plot(0) => {
                let id = field_id(&n.id, "points");
                curve_editor::plot(t, z, &id, vp, material, n, cx).into_any_element()
            }
            Row::Plot(_) => div().into_any_element(),
            Row::Point => {
                let id = field_id(&n.id, "points");
                curve_editor::point_row(t, z, &id, vp, material, n, cx).into_any_element()
            }
            Row::Stop => {
                let id = field_id(&n.id, "stops");
                ramp_editor::stop_row(t, z, &id, vp, material, n, cx).into_any_element()
            }
            Row::Input(key) => {
                let input = n.input(key).expect("row of an input");
                let label = label_on(n, key);
                let linked = n.links.contains_key(*key);
                match input.socket {
                    Socket::Float | Socket::Whole if !linked => {
                        float_row(t, z, n, key, label, n.value(key, f), (input.lo, input.hi), cx).into_any_element()
                    }
                    Socket::Color if !linked && n.kind != PRINCIPLED && n.kind != OUTPUT => {
                        let own = shader_graph::colour_key(key);
                        let now = shader_graph::colour_param(n, &own, script::default_colour(n, key));
                        let (vp, mid, nid) = (vp.clone(), material.to_string(), n.id.clone());
                        let id = SharedString::from(field_id(&n.id, key));
                        let picker = swatch(t, z, ColourPicker::new(id, now)).on_change(move |rgb, done, cx| {
                            set_param(&vp, &mid, &nid, &own, shader_graph::hex(rgb), cx);
                            if done {
                                close_step(&vp, cx);
                            }
                        });
                        div()
                            .flex_1()
                            .flex()
                            .items_center()
                            .gap(px(S_2 * z))
                            .child(row_label(t, label))
                            .child(picker)
                            .into_any_element()
                    }
                    Socket::Color if !linked && n.kind == PRINCIPLED => {
                        let (vp, mid) = (vp.clone(), material.to_string());
                        let (which, now) = principled_color(key, f);
                        let pid =
                            if which == Colour::Base { format!("sh-base-{mid}") } else { format!("sh-{key}-{mid}") };
                        let picker = swatch(t, z, ColourPicker::new(SharedString::from(pid), now))
                            .on_change(move |rgb, done, cx| set_base_colour(&vp, &mid, which, rgb, done, cx));
                        div()
                            .flex_1()
                            .flex()
                            .items_center()
                            .gap(px(S_2 * z))
                            .child(row_label(t, label))
                            .child(picker)
                            .into_any_element()
                    }
                    Socket::Switch => {
                        let on = n.value(key, f) > 0.5;
                        let (track, knob, x) =
                            switch_look(t, SwitchKind::Param, if on { Status::ON } else { Status::REST });
                        let (w, h) = (track.w.unwrap_or_default(), track.h.unwrap_or_default());
                        let side = knob.w.unwrap_or_default();
                        let knob = zoomed(&knob, z, div()).absolute().size(px(side * z)).left(px(x * z));
                        div()
                            .flex_1()
                            .flex()
                            .items_center()
                            .gap(px(S_2 * z))
                            .child(row_label(t, label))
                            .child(
                                zoomed(&track, z, div())
                                    .relative()
                                    .flex_none()
                                    .w(px(w * z))
                                    .h(px(h * z))
                                    .child(knob.top(px((h * z - 2. * track.edge_w - side * z) / 2.))),
                            )
                            .into_any_element()
                    }
                    _ => row_label(t, label).into_any_element(),
                }
            }
        };
        let key = match row {
            Row::Input(k) => k,
            _ => "",
        };
        let lead = layout::group(n, key).map(|_| {
            let open = layout::is_open(n, key);
            div().flex_none().w(px(CARET * z)).child(crate::ui::icon(
                if open { "caretDown" } else { "caretRight" },
                FS_10 * z,
                t.text_dim,
            ))
        });
        let inner = layout::groups().any(|(lead, rest)| n.input(lead).is_some() && rest.iter().any(|i| i.key == key));
        slot(k)
            .debug_selector(|| format!("sh-row-{}-{k}", n.id))
            .left_0()
            .right_0()
            .px(px(ROW_PAD * z))
            .when(inner, |d| d.pl(px((ROW_PAD + CARET) * z)))
            .when(matches!(row, Row::Plot(0)), |d| d.items_start())
            .children(lead)
            .child(content)
    });
    let look = node_look(t);
    let ring = if selected { t.accent } else { look.edge };
    let wire = match &e.drag {
        Drag::Link { from, to, .. } => {
            Some((from.as_deref(), to.as_ref().map(|(to, key)| (to.as_str(), key.as_str()))))
        }
        _ => None,
    };
    // `end` is what a wire on this socket stores: the node of an input, an output as a link names it.
    let dot = |s: Socket, input: Option<&str>, k: usize, end: &str| {
        let left = input.is_some();
        let fits = wire.map(|(from, to)| {
            // The socket the wire hangs on keeps its look.
            let own = match input {
                Some(key) => to == Some((n.id.as_str(), key)),
                None => from == Some(end),
            };
            (own, shader_guide::fits(g, from, to, end, input))
        });
        let r = layout::SOCKET_R * z * if matches!(fits, Some((_, true))) { 1.3 } else { 1.0 };
        let d = div()
            .debug_selector(|| format!("sh-dot-{}-{k}", n.id))
            .flex_none()
            .size(px(r + r))
            .map(|d| if s == Socket::Vector { d.rounded(px(r * VECTOR_ROUND)).squircle() } else { d.rounded_full() })
            .border(px(BORDER))
            .border_color(ring)
            .bg(socket_colour(t, s))
            .when(s == Socket::Whole, |d| {
                d.flex()
                    .items_center()
                    .justify_center()
                    .child(div().size(px(r * 0.6)).rounded_full().bg(node_look(t).bg))
            })
            .map(|d| match fits {
                Some((_, true)) => {
                    d.border_color(t.accent).shadow(vec![css_shadow(0., 0., 0., FIELD_RING, t.accent_mix(0.35))])
                }
                // Over the opaque card, so what lies under never shows through.
                Some((false, false)) => d.bg(socket_colour(t, s).mix(0.25, node_look(t).bg)),
                _ => d,
            });
        let d = slot(k).child(d);
        if left {
            d.left(-px(r + edge))
        } else {
            d.right(-px(r + edge))
        }
    };
    let mut sockets = vec![];
    for (k, row) in layout::rows(n).iter().enumerate() {
        match row {
            Row::Output(key) => sockets.push(dot(socket_of(n, key), None, k, &n.reference(key))),
            Row::Input(key) => {
                if let Some(i) = n.input(key).filter(|i| i.socket != Socket::Switch) {
                    sockets.push(dot(i.socket, Some(*key), k, &n.id));
                }
            }
            Row::Param(_) | Row::Stop | Row::Plot(_) | Row::Point => {}
        }
    }
    if n.is_reroute() {
        let kept = n.output().unwrap_or(Socket::Float);
        sockets.push(dot(kept, None, 0, &n.id));
        sockets.push(dot(kept, Some("in"), 1, &n.id));
    }
    let title = title_look(t);
    let head = div()
        .h(px(layout::HEADER * z))
        .px(px(ROW_PAD * z))
        .flex()
        .items_center()
        .gap(px(S_1_5 * z))
        .when(!n.is_reroute(), |d| d.border_b(px(BORDER)).border_color(t.float_line()))
        .child(div().flex_none().size(px(S_1_5 * z)).rounded_full().bg(mark_colour(t, n)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px((title.text * z).max(5.0)))
                .font_weight(title.weight)
                .child(name),
        )
        .when(n.muted, |d| d.child(div().flex_none().text_color(t.text_mute).child(t_("shader.muted"))))
        .when(n.is_reroute(), |d| d.child(eye(t, z, n, !n.by_name())))
        .when(layout::previewable(n), |d| d.child(eye(t, z, n, layout::preview_shown(n))));
    let band = layout::preview_shown(n).then(|| preview_band(t, z, n, pic));
    zoomed(&look, z, div().id(SharedString::from(format!("sh-node-{}", n.id))))
        .absolute()
        .left(px(sx))
        .top(px(sy))
        .w(px(layout::width(n) * z))
        .h(px(layout::height(n) * z))
        .child(div().flex().flex_col().opacity(content_opacity(n.muted)).children(band).child(head).children(rows))
        .children(outline_look(t, selected).map(|l| zoomed(&l, z, div()).absolute().inset_0()))
        .children(sockets)
}

/// The open choice field's list, the kit's select list at its own size under the field, over every card and wire.
const COLUMN_W: f32 = 128.0;

fn choice_box(t: &Theme, e: &Editor, g: &Graph, vp: &Entity<Viewport>, material: &str) -> Option<AnyElement> {
    let open = e.choice.as_ref()?;
    let n = g.node(&open.node)?;
    let options = choice_options(n, &open.key)?;
    let (x, y) = e.to_area(choice_anchor(n, &open.key)?);
    let at = point(e.area.origin.x + px(x), e.area.origin.y + px(y + S_1));
    let id = ElementId::from(SharedString::from(format!("sh-choice-{}-{}", n.id, open.key)));
    let columns = choice_columns(&n.kind, &open.key, options.len());
    let wide = columns.len() > 1;
    let mut start = 0;
    let lists = columns.into_iter().enumerate().map(|(column, (caption, len))| {
        let first = start;
        start += len;
        let rows = options.iter().skip(first).take(len).map(|o| Choice::new(*o, t_(&format!("shader.op.{o}"))));
        let (vp, mid, nid, key) = (vp.clone(), material.to_string(), n.id.clone(), open.key.clone());
        let list = ChoiceList::new(child_id(&id, 3 + column), rows.collect(), n.choice(&open.key))
            .active(open.active.checked_sub(first).filter(|k| *k < len))
            .on_change(move |v, _, cx| pick_choice(&vp, &mid, &nid, &key, v, cx));
        let caption = caption.map(|c| {
            div()
                .px(px(S_3))
                .py(px(S_1))
                .text_size(px(FS_11))
                .text_color(t.text_mute)
                .child(t_(&format!("shader.math.{c}")))
        });
        div().flex().flex_col().when(wide, |d| d.min_w(px(COLUMN_W))).children(caption).child(list)
    });
    let body = div().flex().items_start().gap(px(S_1)).children(lists);
    let pop = Popover::new(child_id(&id, 2)).kind(popover::Kind::Select).min_width(CHOICE_W * e.zoom).child(body);
    // A press anywhere else only closes the list, so it does not also act on the card under it.
    let pop = div().child(pop).on_mouse_down_out(|_, _, cx| {
        cx.stop_propagation();
        cx.global_mut::<Editor>().choice = None;
        cx.refresh_windows();
    });
    Some(
        deferred(anchored().position(at).snap_to_window_with_margin(px(S_2)).child(pop))
            .with_priority(Z_MODAL + 1)
            .into_any_element(),
    )
}

/// The card head, laid out as the kit's `.float-card-head`: title, material, a key hint, then Add and close.
fn head(
    t: &Theme,
    vp: &Entity<Viewport>,
    name: String,
    undrawn: Option<String>,
    hide_previews: bool,
    selection: Option<Div>,
) -> Div {
    let vp = vp.clone();
    let tip = t_(if hide_previews { "shader.previews.show" } else { "shader.previews.hide" });
    let previews = IconButton::new("sh-previews", if hide_previews { "hidden" } else { "visible" })
        .card()
        .title(tip)
        .on_click(|_, _, cx| {
            let e = cx.global_mut::<Editor>();
            e.hide_previews = !e.hide_previews;
            cx.refresh_windows();
        });
    let keys = div().id("sh-keys").flex_none().tooltip(tooltip::text(t_("shader.keys"))).child(KeyChip::new("?"));
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(S_2))
        .pt(px(S_2_5))
        .pr(px(S_2_5))
        .pb(px(S_1_5))
        .pl(px(CARD_HEAD_PAD_L))
        .child(card::title_look(t).apply(div()).flex_none().child(t_("shader.title")))
        .child(rows::label_look(t).apply(div()).min_w_0().truncate().child(name))
        .child(keys)
        .when_some(undrawn, |d, line| {
            d.child(div().min_w_0().truncate().text_size(px(FS_11_5)).text_color(t.warn).child(line))
        })
        .child(div().flex_1())
        .children(selection)
        .child(
            Button::new("sh-add", t_("shader.add"))
                .variant(Variant::Secondary)
                .size(ButtonSize::Pref)
                .icon("plus")
                .on_click(move |_, window, cx| {
                    let e = cx.global::<Editor>();
                    let size = e.area.size;
                    let at = e.to_graph((size.width.as_f32() / 3.0, size.height.as_f32() / 3.0));
                    if let Some(material) = e.material.clone() {
                        pick_source(&vp, &material, For::Add(at), at, Anchor::TopLeft, window, cx);
                    }
                }),
        )
        .child(previews)
        .child(IconButton::new("sh-close", "close").card().title(t_("shader.close")).on_click(|_, _, cx| close(cx)))
}

impl Shell {
    /// The editor over the lower stage while the Render workspace shows a material in it.
    pub(in crate::shell) fn shader_editor(&self, t: &Theme, cx: &mut App) -> Option<AnyElement> {
        let render = self.workspace(cx) == crate::viewport::studio::Workspace::Render;
        let material = cx.try_global::<Editor>().and_then(|e| e.material.clone()).filter(|_| render);
        let found = material.as_ref().and_then(|m| graph_of(&self.viewport, m, cx).map(|g| (m.clone(), g)));
        let Some((material, (mut g, mut f))) = found else {
            if cx.has_global::<Editor>() {
                hide(cx);
            }
            return None;
        };
        let e = cx.default_global::<Editor>();
        e.shown = true;
        if prune(e, &material, &g) {
            if let Some(again) = graph_of(&self.viewport, &material, cx) {
                (g, f) = again;
            }
        }
        let e = cx.default_global::<Editor>();
        let e = e.clone();
        let library = material::library(self.viewport.read(cx).doc());
        let names = shader_guide::names(&g, node_name);
        let name_of = |id: &str| names.iter().find(|n| n.0 == id).map(|n| n.1.clone()).unwrap_or_default();
        let g = stacked(&g, &e.selected);
        let name = {
            let doc = self.viewport.read(cx).doc();
            material::entry(doc, &material).map(|m| material::name_of(&m).to_string())
        }
        .unwrap_or_default();
        let vp = self.viewport.clone();
        node_names::prune(&material, &g, cx);
        let selection = node_selection::bar(t, &vp, &material, &e, &g);
        let bar = head(t, &vp, name, not_drawn(&material, &g, &f, &library), e.hide_previews, selection);
        let (gl, el, tl) = (g.clone(), e.clone(), t.clone());
        let back = canvas(
            move |bounds, window, cx| {
                let ed = cx.default_global::<Editor>();
                let moved = ed.area != bounds;
                ed.area = bounds;
                if ed.frame_next && bounds.size.width > Pixels::ZERO {
                    ed.frame_next = false;
                    let mut fit = gl.clone();
                    // Laid out anew, a group's nodes would end up far apart.
                    if fit.frames.is_empty() && fit.overlapping() {
                        ed.placed = fit.arranged();
                        fit.place(&ed.placed);
                    }
                    ed.frame(&fit, (bounds.size.width.as_f32(), bounds.size.height.as_f32()));
                    window.refresh();
                } else if moved {
                    window.refresh();
                }
                gl.clone()
            },
            move |bounds, g, window, _| {
                paint_back(&tl, &g, &el, bounds, window);
                let (vm, vu) = (vp.clone(), vp.clone());
                window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        on_move(ev, &vm, window, cx);
                    }
                });
                window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        on_up(ev, &vu, window, cx);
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
        let (gf, mut ef, tf) = (g.clone(), e.clone(), t.clone());
        // The wire let go over nothing hangs there while its source is picked.
        match source_picker::loose(cx) {
            Some((End::From(from), at)) => ef.drag = Drag::Link { from: Some(from), to: None, at },
            Some((End::Into(to, input), at)) => ef.drag = Drag::Link { from: None, to: Some((to, input)), at },
            None => {}
        }
        let front = canvas(|_, _, _| (), move |bounds, _, window, _| paint_front(&tf, &gf, &ef, bounds.origin, window))
            .absolute()
            .size_full();
        let vp = self.viewport.clone();
        let (vd, vk) = (vp.clone(), vp.clone());
        let seen = |n: &Node| e.on_screen(n) && g.folded_in(&n.id).is_none();
        let pics =
            node_previews::pictures("editor", &material, (&g, &f, &library), |n| !makes_material(n) && seen(n), cx);
        let balls = self.balls(&material, (&g, &f, &library), seen, cx);
        let nodes: Vec<_> = g
            .nodes
            .iter()
            .zip(pics.into_iter().zip(balls).map(|(pic, ball)| ball.or(pic)))
            .filter(|(n, _)| g.folded_in(&n.id).is_none())
            .map(|(n, pic)| node_box(t, &e, &g, n, name_of(&n.id), &f, &vp, &material, pic, cx))
            .collect();
        let well = inner_radius(FLOAT_RADIUS, S_2 + BORDER);
        let area = div()
            .id("sh-area")
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .rounded(px(well))
            .squircle()
            .bg(t.viewport_bg)
            .on_mouse_down(MouseButton::Left, {
                let vp = vd.clone();
                move |ev, window, cx| on_down(ev, &vp, window, cx)
            })
            .on_mouse_down(MouseButton::Middle, {
                let vp = vd.clone();
                move |ev, window, cx| on_down(ev, &vp, window, cx)
            })
            .on_mouse_down(MouseButton::Right, move |ev, window, cx| on_down(ev, &vk, window, cx))
            .on_scroll(|ev, _, cx| {
                cx.stop_propagation();
                on_wheel(ev, cx);
            })
            .on_pinch(|ev, _, cx| {
                cx.stop_propagation();
                let e = cx.default_global::<Editor>();
                e.zoom_at(e.local(ev.position), 1.0 + ev.delta);
                cx.refresh_windows();
            })
            .children(node_frames::areas(t, &e, &g))
            .child(back)
            .children(node_frames::headers(t, &e, &g))
            .children(nodes)
            .children(node_frames::cards(t, &e, &g))
            .children(node_frames::tags(t, &e, &g))
            .child(front)
            .children(choice_box(t, &e, &g, &vd, &material))
            .children(node_names::view(t, &vd, &e, &g, cx))
            // The well's outline goes on last, so no node or wire is drawn over its edge.
            .child(
                div().absolute().inset_0().rounded(px(well)).squircle().border(px(BORDER)).border_color(t.float_line()),
            );
        Some(
            card::look(t, card::Kind::Solid)
                .apply(div().id("shader-editor"))
                .occlude()
                .absolute()
                .left(px(S_3))
                .right(px(S_3))
                .bottom(px(S_3))
                .h(relative(0.45))
                .flex()
                .flex_col()
                .overflow_hidden()
                .child(bar)
                .child(div().flex_1().min_h_0().flex().flex_col().pt(px(S_1)).px(px(S_2)).pb(px(S_2)).child(area))
                .into_any_element(),
        )
    }
}
