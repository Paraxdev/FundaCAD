use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use fundacad_client::transfer::export::{ExportFormat, FlatSource};
use fundacad_client::Doc;
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::{Input, InputEvent, InputState};

use super::body_rows;
use super::canvas_menu::{act, body_picks, command_on, plugin_rows, tidy};
use super::geometry::GeoState;
use super::layout::{self, Part};
use super::tool_card::row_light;
use super::Shell;
use crate::i18n::{self, tr};
use crate::items::{
    self, eye_edit, flat_ids, BodyRef, Category, DoubleClick, Dragged, DropOn, ElementDef, Eye, Filter, Inputs, Kind,
    Memo, Mods, Node, Rename, Same, Selection, VisEdit,
};
use crate::motion::{hover_bg, pop_in, row_bg, Transition};
use crate::overlay::{self, MenuRow};
use crate::selection::Pick;
use crate::settings;
use crate::theme::{
    ActiveTheme as _, Rgb, Theme, FLOAT_CHIP_RADIUS, FS_BODY, FS_MICRO, FS_SMALL, R_LG, R_PILL, S_1, S_2, S_6,
    W_SEMIBOLD,
};
use crate::ui::{compact, float_card, icon, icon_button, solid_card, text};
use crate::viewport::scene::Body;
use crate::viewport::Viewport;

pub(super) const WIDTH: f32 = 264.;
const ROW: f32 = 33.;

/// The head every float card shares: a title and a close button that runs `close`.
pub(super) fn card_head(t: &Theme, id: &'static str, title: String, close: &'static str) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(S_2))
        .pt(px(10.))
        .pr(px(10.))
        .pb(px(6.))
        .pl(px(14.))
        .child(text(t, FS_BODY).font_weight(W_SEMIBOLD).child(title))
        .child(
            icon_button(t, SharedString::from(format!("{id}-close")), "close", 28., 14., t.text_mute)
                .on_click(move |_, window, cx| crate::commands::run(close, window, cx)),
        )
}

#[derive(Clone)]
pub(super) enum Act {
    Vis(Vec<VisEdit>),
    HideSelected,
    RowVis {
        anchor: String,
        category: Category,
        visible: bool,
    },
    RowShowOnly {
        anchor: String,
        category: Category,
    },
    ShowOnly(Category, Vec<String>),
    ShowAll(Category),
    ShowHidden,
    Invert,
    Rename(String),
    Edit(String),
    Filter(Filter),
    Plugin(Rc<dyn Fn(&mut Window, &mut App)>),
    /// The lights and props picked, or with an anchor row what a delete on it takes.
    DeleteStaged(Option<String>),
    /// A new element under `parent` holding `bodies`, its name box opened at once.
    NewElement {
        parent: Option<String>,
        bodies: Vec<String>,
    },
    MoveBodies {
        bodies: Vec<String>,
        to: Option<String>,
    },
    MoveElement {
        id: String,
        to: Option<String>,
    },
    /// Row keys, deleted as one step.
    Delete(Vec<String>),
    ExportSketch(String, ExportFormat),
}

/// The filter and More dropdowns. A row's menu is the shared overlay menu, which has submenus.
enum Menu {
    Filter(Point<Pixels>),
    More(Point<Pixels>),
}

/// The rows a drag carries, and the chip under the pointer meanwhile.
#[derive(Clone)]
pub(super) struct ItemDrag {
    dragged: Dragged,
    icon: &'static str,
    label: SharedString,
}

impl Render for ItemDrag {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.theme();
        text(t, FS_BODY)
            .flex()
            .items_center()
            .gap(px(S_2))
            .h(px(S_6))
            .px(px(S_2))
            .rounded(px(FLOAT_CHIP_RADIUS))
            .squircle()
            .bg(t.panel)
            .shadow(t.float_shadow.clone())
            .opacity(0.9)
            .child(icon(self.icon, crate::ui::tokens::ROW_ICON, t.text))
            .child(self.label.clone())
    }
}

/// What a drag from row `node` carries: the picked bodies when it is one of them, else that body, or an element.
fn drag_of(node: &Node, sel: &Selection) -> Option<Dragged> {
    if let Some(e) = node.k.strip_prefix("e:") {
        return Some(Dragged::Element(e.to_string()));
    }
    node.k.strip_prefix("b:")?;
    let keys = items::act_on(&sel.keys, &node.k);
    Some(Dragged::Bodies(keys.iter().filter_map(|k| k.strip_prefix("b:")).map(str::to_string).collect()))
}

/// Where a drop on row `key` lands, None for a row that takes no drops.
fn drop_on(key: &str) -> Option<DropOn> {
    match key.split_once(':')? {
        ("f", "Bodies") => Some(DropOn::TopLevel),
        ("e", id) => Some(DropOn::Element(id.to_string())),
        ("b", id) => Some(DropOn::Body(id.to_string())),
        _ => None,
    }
}

/// The Move to submenu for bodies: a new element, the top level and every element, the one they are in greyed.
pub(super) fn move_bodies_rows(
    shell: &WeakEntity<Shell>,
    elements: &[ElementDef],
    bodies: &[String],
    filed_in: impl Fn(Option<&str>) -> bool,
) -> MenuRow {
    let mut rows =
        vec![act(shell, i18n::t("items.move.newElement"), Act::NewElement { parent: None, bodies: bodies.to_vec() })];
    if !elements.is_empty() {
        rows.push(MenuRow::Separator);
        let to = |to: Option<&str>| Act::MoveBodies { bodies: bodies.to_vec(), to: to.map(str::to_string) };
        rows.push(disabled(act(shell, i18n::t("items.move.topLevel"), to(None)), filed_in(None)));
        for e in elements {
            let row = act(shell, items::element_path(elements, &e.id), to(Some(&e.id)));
            rows.push(disabled(row, filed_in(Some(&e.id))));
        }
    }
    let label = if bodies.len() > 1 { tr!("items.move.bodiesTo", n = bodies.len()) } else { i18n::t("items.move.to") };
    MenuRow::Submenu { label: label.into(), rows }
}

/// The Move to submenu for element `id`, its own subtree left out since a folder cannot go inside itself.
fn move_element_rows(shell: &WeakEntity<Shell>, elements: &[ElementDef], id: &str) -> MenuRow {
    let inside = items::subtree_of(elements, id);
    let top = elements.iter().find(|e| e.id == id).is_some_and(|e| e.parent.is_none());
    let to = |to: Option<&str>| Act::MoveElement { id: id.to_string(), to: to.map(str::to_string) };
    let mut rows = vec![disabled(act(shell, i18n::t("items.move.topLevel"), to(None)), top)];
    for e in elements.iter().filter(|e| !inside.contains(&e.id)) {
        rows.push(act(shell, items::element_path(elements, &e.id), to(Some(&e.id))));
    }
    MenuRow::Submenu { label: i18n::t("items.move.to").into(), rows }
}

fn disabled(row: MenuRow, off: bool) -> MenuRow {
    match row {
        MenuRow::Item(i) => MenuRow::Item(i.disabled(off)),
        other => other,
    }
}

struct Renaming {
    key: String,
    target: Rename,
    before: String,
    input: Entity<InputState>,
    _events: Subscription,
}

/// Every input of `items::nodes` but the document, which `Shell::source_gen` stands for.
#[derive(PartialEq)]
pub(super) struct NodesKey {
    pub(super) doc: u64,
    pub(super) bodies: Same<Body>,
    pub(super) collapse: items::Collapse,
    pub(super) filter: Filter,
    pub(super) errors: HashSet<String>,
    /// Whether the rows of a picture's props belong to them.
    pub(super) props: bool,
    pub(super) language: Same<i18n::Catalog>,
}

/// Reads everything but the document from `key`, so an input left out of the key cannot slip in unseen.
fn build_nodes(doc: &Doc, key: &NodesKey) -> Vec<Node> {
    let built: Vec<BodyRef> = key.bodies.0.iter().map(|b| BodyRef::of(b)).collect();
    let inputs = Inputs { doc, bodies: &built, collapse: &key.collapse, filter: key.filter, errors: &key.errors };
    let mut nodes = items::nodes(&inputs);
    if key.props {
        nodes.extend(items::prop_nodes(&inputs));
    }
    nodes
}

const FILTER_KEY: &str = "items.filter";

/// The filter picked last, not one widened to show a new element.
fn saved_filter() -> Filter {
    let saved = settings::read::<String>(FILTER_KEY);
    items::FILTERS.into_iter().find(|f| Some(f.key()) == saved.as_deref()).unwrap_or_default()
}

pub(super) struct ItemsState {
    nodes: Memo<NodesKey, Vec<Node>>,
    pub(super) collapse: items::Collapse,
    pub(super) filter: Filter,
    pub(super) selection: Selection,
    solo: items::Solo,
    menu: Option<Menu>,
    renaming: Option<Renaming>,
    list: ScrollHandle,
    /// The row the list scrolls to when it next draws.
    reveal: Cell<Option<String>>,
    pub(super) focus: FocusHandle,
    pub(super) geo: GeoState,
    /// The view's picks the rows last followed, its selection's revision and the row of its light or prop.
    followed: (u64, Option<String>),
    /// The view's `dropped_revision` the rows last answered.
    dropped: u64,
}

impl ItemsState {
    pub(super) fn new(cx: &mut Context<Shell>) -> Self {
        Self::showing(saved_filter(), cx.focus_handle())
    }

    fn showing(filter: Filter, focus: FocusHandle) -> Self {
        Self {
            nodes: Memo::default(),
            collapse: items::Collapse::default(),
            filter,
            selection: Selection::default(),
            solo: items::Solo::default(),
            menu: None,
            renaming: None,
            list: ScrollHandle::new(),
            reveal: Cell::new(None),
            focus,
            geo: GeoState::default(),
            followed: Default::default(),
            dropped: 0,
        }
    }

    #[cfg(test)]
    pub(super) fn is_renaming(&self) -> bool {
        self.renaming.is_some()
    }

    pub(super) fn has_keys(&self, window: &Window) -> bool {
        self.focus.is_focused(window)
    }

    /// Closes the open dropdown of the shown tab, true when there was one.
    pub(super) fn close_menu(&mut self) -> bool {
        self.menu.take().is_some() | self.geo.menu.take().is_some()
    }

    /// Row keys such as b:body1 repeat across documents, so all but the filter starts anew with one.
    pub(super) fn forget(&mut self, v: &Viewport) {
        *self = Self {
            followed: view_picks(v),
            dropped: v.dropped_revision(),
            ..Self::showing(self.filter, self.focus.clone())
        };
    }
}

fn view_picks(v: &Viewport) -> (u64, Option<String>) {
    let light = v.selected_light().map(|id| format!("l:{id}"));
    (v.selection_revision(), light.or_else(|| v.selected_prop().map(|id| format!("pr:{id}"))))
}

/// The row of each pick that has one. A face, an edge or a sketch's area has none.
pub(super) fn pick_keys(picks: &[Pick]) -> Vec<String> {
    picks
        .iter()
        .filter_map(|p| match p {
            Pick::Body { body } => Some(format!("b:{body}")),
            Pick::Sketch { feature } => Some(format!("s:{feature}")),
            Pick::Plane { id } if matches!(id.as_str(), "XY" | "XZ" | "YZ") => Some(format!("o:{id}")),
            Pick::Plane { id } => Some(format!("p:{id}")),
            Pick::Face { .. } | Pick::Edge { .. } | Pick::Area { .. } => None,
        })
        .collect()
}

fn mods(m: &Modifiers) -> Mods {
    Mods { toggle: m.control || m.platform, range: m.shift }
}

fn folder_category(key: &str) -> Option<Category> {
    match key {
        "f:Bodies" => Some(Category::Bodies),
        "f:Sketches" => Some(Category::Sketches),
        "f:Planes" => Some(Category::Planes),
        "f:Datums" => Some(Category::Datums),
        "f:Lights" => Some(Category::Lights),
        "f:Props" => Some(Category::Props),
        _ => None,
    }
}

/// The change an eye makes, a folder head's eye standing for every body under it.
/// "Hide 2 items" for undo, which a diff of the document cannot word.
fn vis_label(edits: &[VisEdit]) -> String {
    let changes: Vec<bool> = edits.iter().flat_map(|(_, c, _)| c.iter().map(|(_, v)| *v)).collect();
    let n = changes.len();
    let show = match (changes.iter().all(|v| *v), changes.iter().all(|v| !v)) {
        (true, _) => "yes",
        (_, true) => "no",
        _ => return i18n::t("items.vis.title"),
    };
    tr!("items.vis.changed", show = show, n = n)
}

/// A floating menu at `pos`, closed by a press anywhere else.
pub(crate) fn popup(
    t: &Theme,
    pos: Point<Pixels>,
    close: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
    rows: Vec<AnyElement>,
) -> impl IntoElement {
    deferred(
        anchored().position(pos).snap_to_window_with_margin(px(S_2)).child(pop_in(
            SharedString::from(format!("popup:{}:{}", f32::from(pos.x) as i32, f32::from(pos.y) as i32)),
            solid_card(t)
                .bg(t.float_bg_solid)
                .min_w(px(180.))
                .p(px(S_1))
                .relative()
                .children(crate::guide::spots::here(crate::guide::spots::MENU, None))
                .on_mouse_down_out(crate::guide::outside(close))
                .children(rows),
        )),
    )
    .with_priority(1)
}

pub(crate) fn menu_row(
    t: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
) -> Transition<Stateful<Div>> {
    let id = id.into();
    let row = text(t, FS_SMALL)
        .id(id.clone())
        .h(px(compact::press(28.)))
        .px(px(10.))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(S_2))
        .rounded(px(FLOAT_CHIP_RADIUS))
        .squircle()
        .child(label.into())
        .when(on, |d| d.child(icon("check", 12., t.accent)));
    hover_bg(id, row, Rgb::TRANSPARENT, t.hover_wash)
}

/// A field-like chip that opens a dropdown, used by the filter and the Geometry pickers.
pub(crate) fn picker(t: &Theme, id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    let id = id.into();
    text(t, FS_MICRO)
        .debug_selector(|| id.to_string())
        .id(id)
        .font_weight(W_SEMIBOLD)
        .h(px(compact::press(30.)))
        .px(px(11.))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(S_1))
        .rounded(px(FLOAT_CHIP_RADIUS))
        .squircle()
        .bg(t.field_bg)
        .border_1()
        .border_color(t.field_edge)
        .child(div().min_w_0().truncate().child(label.into()))
        .child(icon("caretDown", 10., t.text_dim))
}

impl Shell {
    /// Lights the rows of what the view has picked once that changed. Rows picked here stand while they still say what
    /// the view does, and while a tool runs the view's picks are the tool's.
    pub(super) fn items_follow_view(&mut self, cx: &App) {
        let v = self.viewport.read(cx);
        // A hidden body leaves the view's selection, yet its row still names what was hidden.
        if self.items.dropped != v.dropped_revision() {
            self.items.dropped = v.dropped_revision();
            let there = |id: &str| v.bodies().iter().any(|b| b.id == id);
            self.items.selection.keys.retain(|k| k.strip_prefix("b:").is_none_or(there));
        }
        let now = view_picks(v);
        if now == self.items.followed || v.running().is_some_and(|r| !r.ambient) {
            return;
        }
        let picks = &v.selection().picks;
        let sel = &self.items.selection;
        let stands = match &now.1 {
            Some(key) => sel.has(key),
            None => {
                let doc = self.source.as_ref();
                !picks.is_empty() && doc.is_some_and(|d| super::tool_card::item_picks(d, &sel.keys) == *picks)
            }
        };
        if !stands {
            let keys = now.1.clone().map_or_else(|| pick_keys(picks), |key| vec![key]);
            let anchor = keys.last().cloned();
            self.items.selection = Selection { keys, anchor };
        }
        self.items.followed = now;
    }

    pub(super) fn built(&self, cx: &App) -> Vec<BodyRef> {
        self.viewport.read(cx).bodies().iter().map(|b| BodyRef::of(b)).collect()
    }

    fn nodes_key(&self, cx: &App) -> NodesKey {
        let viewport = self.viewport.read(cx);
        NodesKey {
            doc: self.source_gen,
            bodies: Same(viewport.bodies().to_vec()),
            collapse: self.items.collapse.clone(),
            filter: self.items.filter,
            errors: viewport.feature_issues().iter().filter(|i| !i.warning).map(|i| i.feature_id.clone()).collect(),
            props: viewport.props_on(),
            language: Same(vec![i18n::current()]),
        }
    }

    fn item_nodes(&self, cx: &App) -> Rc<Vec<Node>> {
        let empty = Doc::new();
        let doc = self.source.as_ref().unwrap_or(&empty);
        self.items.nodes.get(self.nodes_key(cx), |key| build_nodes(doc, key))
    }

    fn set_vis(&mut self, edits: Vec<VisEdit>, cx: &mut Context<Self>) {
        let label = vis_label(&edits);
        let edited = self.viewport.update(cx, |v, cx| {
            v.edit_step(
                None,
                Some(label),
                move |d| {
                    for (category, changes, groups) in &edits {
                        items::set_visibility(d, *category, changes, groups)?;
                    }
                    Ok(())
                },
                cx,
            )
        });
        if let Err(why) = edited {
            log::info!("the visibility change was not applied: {why}");
        }
    }

    fn rows_of(&self, category: Category, cx: &App) -> BTreeMap<String, bool> {
        let empty = Doc::new();
        items::vis_rows(self.source.as_ref().unwrap_or(&empty), &self.built(cx), category)
    }

    pub(super) fn act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        self.items.menu = None;
        match act {
            Act::Vis(edits) => {
                for (c, _, _) in &edits {
                    self.items.solo.forget(*c);
                }
                self.set_vis(edits, cx);
            }
            Act::HideSelected => {
                let edits = items::hide_selected(&self.item_nodes(cx), &self.items.selection);
                for (c, _, _) in &edits {
                    self.items.solo.forget(*c);
                }
                self.set_vis(edits, cx);
            }
            Act::RowVis { anchor, category, visible } => {
                let eyes = items::picked_eyes(&self.item_nodes(cx), &self.items.selection, &anchor, category);
                self.items.solo.forget(category);
                self.set_vis(vec![items::eyes_edit(category, &eyes, visible)], cx);
            }
            Act::RowShowOnly { anchor, category } => {
                let eyes = items::picked_eyes(&self.item_nodes(cx), &self.items.selection, &anchor, category);
                let keys: Vec<String> = eyes.iter().flat_map(flat_ids).collect();
                self.items.solo.forget(category);
                let changes = items::show_only(&self.rows_of(category, cx), &keys);
                self.set_vis(vec![(category, changes, HashMap::new())], cx);
            }
            Act::ShowOnly(c, keys) => {
                self.items.solo.forget(c);
                let changes = items::show_only(&self.rows_of(c, cx), &keys);
                self.set_vis(vec![(c, changes, HashMap::new())], cx);
            }
            Act::ShowAll(c) => {
                self.items.solo.forget(c);
                let changes = items::all(self.rows_of(c, cx).into_keys(), true);
                self.set_vis(vec![(c, changes, HashMap::new())], cx);
            }
            Act::ShowHidden => {
                self.items.solo.forget(Category::Bodies);
                let hidden = self.rows_of(Category::Bodies, cx).into_iter().filter(|(_, v)| !v).map(|(k, _)| k);
                self.set_vis(vec![(Category::Bodies, items::all(hidden, true), HashMap::new())], cx);
            }
            Act::Invert => {
                self.items.solo.forget(Category::Bodies);
                let changes = items::invert(&self.rows_of(Category::Bodies, cx));
                self.set_vis(vec![(Category::Bodies, changes, HashMap::new())], cx);
            }
            Act::Rename(key) => self.start_rename(&key, window, cx),
            Act::Edit(id) => {
                self.open_step_after_edit(&id, window, cx);
            }
            Act::Filter(f) => {
                self.items.filter = f;
                settings::write(FILTER_KEY, &f.key());
            }
            Act::Plugin(run) => run(window, cx),
            Act::DeleteStaged(anchor) => {
                let keys = &self.items.selection.keys;
                let lights = items::light_targets(keys, anchor.as_deref());
                let props = items::prop_targets(keys, anchor.as_deref());
                self.viewport.update(cx, |v, cx| v.delete_staged(&lights, &props, cx));
                self.items.selection = Selection::default();
            }
            Act::NewElement { parent, bodies } => self.new_element(parent, bodies, window, cx),
            Act::MoveBodies { bodies, to } => {
                let label = tr!("items.undo.moveBodies", n = bodies.len());
                self.element_edit(label, move |d| items::set_bodies_element(d, &bodies, to.as_deref()), cx);
            }
            Act::MoveElement { id, to } => {
                let els = self.elements();
                let name = els.iter().find(|e| e.id == id).map(|e| e.name.clone()).unwrap_or_default();
                let label = tr!("items.undo.moveElement", name = name);
                self.element_edit(label, move |d| items::set_element_parent(d, &id, to.as_deref()), cx);
            }
            Act::Delete(keys) => self.ask_delete_items(keys, window, cx),
            Act::ExportSketch(id, format) => {
                let sources = self.source.as_ref().map(super::transfer::logic::flat_sources).unwrap_or_default();
                let found =
                    sources.into_iter().find(|s| matches!(s, FlatSource::Sketch { sketch, .. } if *sketch == id));
                if let Some(src) = found {
                    self.open_export_with(Some((src, format)), window, cx);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn elements(&self) -> Vec<ElementDef> {
        self.source.as_ref().map(|d| items::elements_of(d)).unwrap_or_default()
    }

    /// One element edit as one undo step, a running step edit ended first and a refusal said in the status line.
    fn element_edit(
        &mut self,
        label: String,
        f: impl Fn(&mut Doc) -> Result<(), String> + Send + Sync + 'static,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.end_edit_for(&[], cx) {
            return false;
        }
        self.viewport.update(cx, |v, cx| match v.edit_step(None, Some(label), f, cx) {
            Ok(_) => true,
            Err(why) => {
                v.say(why, cx);
                false
            }
        })
    }

    /// Opens the Bodies folder and every element from the top down to `parent`, so a row under it is drawn.
    fn open_to(&mut self, parent: Option<&str>, elements: &[ElementDef]) {
        if !self.items.filter.shows(items::Section::Bodies) {
            self.items.filter = Filter::All;
        }
        self.items.collapse.expand("f:Bodies");
        for e in parent.map(|p| items::ancestry_of(elements, p)).unwrap_or_default() {
            self.items.collapse.expand(&format!("e:{e}"));
        }
    }

    fn new_element(
        &mut self,
        parent: Option<String>,
        bodies: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let els = self.elements();
        let id = items::next_element_id(&els);
        let name = items::fresh_element_name(&els, parent.as_deref(), &i18n::t("items.element.name"));
        let (i, n, p) = (id.clone(), name.clone(), parent.clone());
        let label = i18n::t("items.element.new");
        if self.element_edit(label, move |d| items::add_element(d, &i, &n, p.as_deref(), &bodies), cx) {
            self.open_to(parent.as_deref(), &els);
            self.items.collapse.expand(&format!("e:{id}"));
            self.begin_rename(&format!("e:{id}"), Rename::Element(id), name, window, cx);
        }
    }

    /// Deletes the bodies, elements and steps behind `keys`, and with them `lights` and `props`, as one undo step, a
    /// step being edited ended first.
    pub(super) fn delete_rows_of_items(
        &mut self,
        keys: Vec<String>,
        lights: Vec<String>,
        props: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        let (steps, bodies, elements) = items::delete_targets(&keys);
        let n = steps.len() + bodies.len() + elements.len();
        // Remove Body goes in at the marker, which an open edit holds rolled back, so that edit ends first.
        let mut touched = steps.clone();
        if !bodies.is_empty() {
            touched.extend(self.viewport.read(cx).editing_step().map(str::to_owned));
        }
        if n == 0 || !self.end_edit_for(&touched, cx) {
            return;
        }
        let doc = self.viewport.read(cx).doc().cloned().unwrap_or_default();
        let gone = crate::timeline::in_order(&doc, &steps);
        let label = tr!("items.undo.delete", n = n + lights.len() + props.len());
        let edit = move |d: &mut Doc| {
            items::delete_rows(d, &keys)?;
            crate::viewport::props::remove_staged(d, &lights, &props);
            Ok(())
        };
        if !self.element_edit(label, edit, cx) {
            return;
        }
        self.items.selection = Selection::default();
        self.viewport.update(cx, |v, cx| {
            v.clear_selection(cx);
            v.select_light(None, cx);
        });
        if !gone.is_empty() {
            let line =
                crate::timeline::labels::deleted_line(&doc, &gone, &crate::timeline::deps::dependents(&doc, &gone));
            self.timeline.rows = self.timeline.rows.after_delete(&gone);
            self.viewport.update(cx, |v, cx| v.say(line, cx));
        }
    }

    /// A drop of `dragged` on row `on`, one undo step.
    fn drop_items(&mut self, dragged: &Dragged, on: &DropOn, cx: &mut Context<Self>) {
        let els = self.elements();
        if !items::can_drop(&els, dragged, on) {
            return;
        }
        let new_id = items::next_element_id(&els);
        let new_name = items::fresh_element_name(&els, None, &i18n::t("items.element.name"));
        let label = match dragged {
            Dragged::Bodies(ids) => tr!("items.undo.moveBodies", n = ids.len()),
            Dragged::Element(id) => {
                let name = els.iter().find(|e| &e.id == id).map(|e| e.name.clone()).unwrap_or_default();
                tr!("items.undo.moveElement", name = name)
            }
        };
        let (dragged, on2, made) = (dragged.clone(), on.clone(), format!("e:{new_id}"));
        if self.element_edit(label, move |d| items::drop_edit(d, &dragged, &on2, (&new_id, &new_name)), cx) {
            self.items.collapse.expand(&made);
            if let DropOn::Element(e) = on {
                self.open_to(Some(e), &els);
            }
            cx.notify();
        }
    }

    fn eye_down(&mut self, eye: &Eye, alt: bool, cx: &mut Context<Self>) {
        if !alt {
            self.items.solo.forget(eye.category);
            self.set_vis(vec![eye_edit(eye, !eye.visible)], cx);
            return;
        }
        let rows = self.rows_of(eye.category, cx);
        let changes = if eye.ids.is_empty() {
            self.items.solo.toggle(eye.category, &eye.key, &rows)
        } else {
            self.items.solo.forget(eye.category);
            items::show_only(&rows, &eye.ids)
        };
        self.set_vis(vec![(eye.category, changes, HashMap::new())], cx);
    }

    fn row_click(&mut self, node: &Node, ev: &ClickEvent, nodes: &[Node], window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.items.focus, cx);
        self.items.menu = None;
        let m = mods(&ev.modifiers());
        if node.kind == Kind::Row && !node.k.starts_with("l:") {
            let pick = self.row_pick(&node.k);
            if self.sketch_takes(pick.as_ref(), ev.click_count(), cx) {
                return;
            }
        }
        if ev.click_count() >= 2 && !m.toggle && !m.range {
            match items::double_click(node) {
                DoubleClick::Open(id) => {
                    let editing = self.viewport.read(cx).editing_step().map(str::to_owned);
                    match (self.open_step_after_edit(&id, window, cx), editing) {
                        (Some(false), _) if node.k.starts_with("j:") || node.k.starts_with("m:") => {
                            return self.open_feature(&id, cx)
                        }
                        (Some(false), _) => self.start_rename(&node.k, window, cx),
                        (Some(true), _) | (None, None) => self.pick_opened(id, cx),
                        (None, Some(editing)) => self.pick_opened(editing, cx),
                    }
                    return cx.notify();
                }
                DoubleClick::Rename => return self.start_rename(&node.k, window, cx),
                DoubleClick::Nothing => {}
            }
        }
        match &node.kind {
            Kind::Folder { .. } if node.k.starts_with("f:") => self.items.collapse.toggle(&node.k),
            Kind::Folder { members, .. } => {
                let members: Vec<String> = members.iter().map(|id| format!("b:{id}")).collect();
                let keys = items::select_group(&self.items.selection.keys, &members, m);
                self.items.selection = Selection { keys, anchor: None };
            }
            Kind::Row => {
                let prefix = node.k.split_once(':').map_or("", |(p, _)| p);
                let order: Vec<String> = nodes
                    .iter()
                    .filter(|n| n.kind == Kind::Row && n.k.split_once(':').is_some_and(|(p, _)| p == prefix))
                    .map(|n| n.k.clone())
                    .collect();
                self.items.selection = items::select_row(&self.items.selection, &order, &node.k, m);
            }
            Kind::Empty => {}
        }
        if !m.toggle && !m.range && self.joint_row_opens(&node.k, window, cx) {
            return;
        }
        self.picks_from_items(cx);
        // The view shows one light or prop, so one clicked out of several hands over to the last one still picked.
        let one = |prefix, mut picked: Vec<String>| {
            node.k.strip_prefix(prefix).and_then(|id| match picked.iter().position(|l| l == id) {
                Some(at) => Some(picked.swap_remove(at)),
                None => picked.pop(),
            })
        };
        let light = one("l:", items::light_targets(&self.items.selection.keys, None));
        let prop = one("pr:", items::prop_targets(&self.items.selection.keys, None));
        self.viewport.update(cx, |v, cx| {
            if v.selected_light() != light.as_deref() {
                v.select_light(light, cx);
            }
            v.select_prop(prop, cx);
        });
        if self.viewport.read(cx).running().is_none() {
            self.items.followed = view_picks(self.viewport.read(cx));
        }
        cx.notify();
    }

    fn row_pick(&self, key: &str) -> Option<Pick> {
        super::tool_card::item_picks(self.source.as_ref()?, &[key.to_string()]).pop()
    }

    /// A plain click on a joint's row brings up its handles, or its value rows in History where it has none. False
    /// for any other row, and while an edit the click must not end runs.
    fn joint_row_opens(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(id) = key.strip_prefix("j:") else { return false };
        let v = self.viewport.read(cx);
        if v.editing_step().is_some() && !v.running().is_some_and(|r| r.ambient) {
            return false;
        }
        match self.open_step_after_edit(id, window, cx) {
            Some(true) => {
                self.viewport.update(cx, |v, cx| {
                    v.clear_selection(cx);
                    v.select_light(None, cx);
                });
                self.items.followed = view_picks(self.viewport.read(cx));
            }
            Some(false) => {
                self.picks_from_items(cx);
                self.open_feature(id, cx);
            }
            None => {}
        }
        cx.notify();
        true
    }

    fn row_menu(
        &mut self,
        node: &Node,
        pos: Point<Pixels>,
        nodes: &[Node],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.items.menu = None;
        let shell = cx.weak_entity();
        let row = |label: String, a: Act| act(&shell, label, a);
        let els = self.elements();
        if node.kind == Kind::Row {
            let keys = items::act_on(&self.items.selection.keys, &node.k);
            self.items.selection = Selection { keys, anchor: Some(node.k.clone()) };
        }
        let picked = self.items.selection.keys.clone();
        let mut rows: Vec<MenuRow> = Vec::new();
        if node.k == "f:Bodies" {
            rows.push(row(i18n::t("items.element.new"), Act::NewElement { parent: None, bodies: Vec::new() }));
        }
        if let Some(id) = node.k.strip_prefix("e:") {
            let inside = Act::NewElement { parent: Some(id.to_string()), bodies: Vec::new() };
            rows.push(row(i18n::t("items.element.newInside"), inside));
            if let Kind::Folder { members, .. } = &node.kind {
                if !members.is_empty() {
                    rows.push(move_bodies_rows(&shell, &els, members, |to| to == Some(id)));
                }
            }
            rows.push(move_element_rows(&shell, &els, id));
            rows.push(MenuRow::Separator);
        }
        if let (Some(_), Some(doc)) = (node.k.strip_prefix("b:"), self.source.as_ref()) {
            let bodies: Vec<String> = picked.iter().filter_map(|k| k.strip_prefix("b:")).map(str::to_string).collect();
            rows.push(move_bodies_rows(&shell, &els, &bodies, |to| items::all_filed_in(doc, &bodies, to)));
            rows.push(body_rows::materials(&self.viewport, &bodies, pos, cx));
            rows.extend(body_rows::import_colors(&self.viewport, &bodies, cx));
            rows.push(MenuRow::Separator);
            rows.extend(plugin_rows(cx, &self.viewport, body_picks(&bodies)));
            rows.push(MenuRow::Separator);
        }
        let plane = node.k.strip_prefix("o:").or_else(|| node.k.strip_prefix("p:"));
        if let Some(id) = plane {
            let one = picked.len() <= 1;
            let label = i18n::t(if one { "items.plane.cutAll" } else { "items.plane.cutAllOne" });
            let pick = Pick::Plane { id: id.to_string() };
            rows.push(disabled(command_on(cx, &self.viewport, "split", label, Some(pick)), !one));
            rows.push(MenuRow::Separator);
        }
        if let Some(c) = folder_category(&node.k) {
            rows.push(row(c.show_all_label().to_string(), Act::ShowAll(c)));
        }
        if let Some(eye) = &node.eye {
            let category = eye.category;
            let n = items::picked_eyes(nodes, &self.items.selection, &node.k, category).len();
            let edit = |visible: bool| Act::RowVis { anchor: node.k.clone(), category, visible };
            let (show, hide) = if n > 1 {
                (tr!("items.vis.showThese", n = n), tr!("items.vis.hideThese", n = n))
            } else {
                (i18n::t("items.row.show"), i18n::t("items.row.hide"))
            };
            rows.push(row(show, edit(true)));
            rows.push(row(hide, edit(false)));
            rows.push(row(tr!("items.vis.showOnly", n = n), Act::RowShowOnly { anchor: node.k.clone(), category }));
            if folder_category(&node.k).is_none() {
                rows.push(row(category.show_all_label().to_string(), Act::ShowAll(category)));
            }
            rows.push(MenuRow::Separator);
        }
        if let Some(id) = node.k.strip_prefix("s:") {
            if picked.len() <= 1 {
                rows.push(row(i18n::t("items.row.edit"), Act::Edit(id.to_string())));
                let pick = Pick::Sketch { feature: id.to_string() };
                rows.push(command_on(cx, &self.viewport, "move", i18n::t("tool.move"), Some(pick)));
            }
            for (key, format) in
                [("items.sketch.exportDxf", ExportFormat::Dxf), ("items.sketch.exportSvg", ExportFormat::Svg)]
            {
                rows.push(row(i18n::t(key), Act::ExportSketch(id.to_string(), format)));
            }
            rows.push(MenuRow::Separator);
        }
        if let (Some(body), Some(doc)) = (node.k.strip_prefix("b:"), self.source.clone()) {
            let mut owners: Vec<String> = Vec::new();
            for b in self.viewport.read(cx).bodies().iter().filter(|b| b.id == body) {
                for o in b.face_owners.iter().flatten() {
                    if !owners.contains(o) {
                        owners.push(o.clone());
                    }
                }
            }
            for r in crate::plugins::body_menu(cx, &doc, &owners) {
                rows.push(row(r.label.to_string(), Act::Plugin(r.run)));
            }
            rows.push(MenuRow::Separator);
        }
        if node.rename.is_some() {
            rows.push(row(i18n::t("items.row.rename"), Act::Rename(node.k.clone())));
        }
        if node.k.starts_with("l:") || node.k.starts_with("pr:") {
            rows.push(row(i18n::t("items.row.delete"), Act::DeleteStaged(Some(node.k.clone()))));
        } else {
            let keys = if node.kind == Kind::Row { picked } else { vec![node.k.clone()] };
            let (steps, bodies, elements) = items::delete_targets(&keys);
            if !(steps.is_empty() && bodies.is_empty() && elements.is_empty()) {
                let only_bodies = steps.is_empty() && elements.is_empty();
                let label = match only_bodies {
                    true => tr!("ctx.body.delete", n = bodies.len()),
                    false => i18n::t("items.row.delete"),
                };
                rows.push(row(label, Act::Delete(keys)));
            }
        }
        let rows = tidy(rows);
        if !rows.is_empty() {
            overlay::open_menu(window, cx, pos, rows);
        }
        cx.notify();
    }

    /// Clears a filter hiding bodies and opens every folder above `body`, so its row is drawn and can be renamed.
    pub(super) fn reveal_body(&mut self, body: &str, cx: &App) {
        if !self.items.filter.shows(items::Section::Bodies) {
            self.items.filter = Filter::All;
        }
        let key = format!("b:{body}");
        self.items.reveal.set(Some(key.clone()));
        loop {
            let nodes = self.item_nodes(cx);
            if nodes.iter().any(|n| n.k == key) {
                return;
            }
            let shut = nodes.iter().find(|n| match &n.kind {
                Kind::Folder { collapsed: true, members, .. } => n.k == "f:Bodies" || members.iter().any(|m| m == body),
                _ => false,
            });
            match shut.map(|n| n.k.clone()) {
                Some(k) => self.items.collapse.toggle(&k),
                None => return,
            }
        }
    }

    fn start_rename(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let nodes = self.item_nodes(cx);
        let Some(node) = nodes.iter().find(|n| n.k == key) else { return };
        let Some(target) = node.rename.clone() else { return };
        let before = node.label.clone();
        self.begin_rename(key, target, before, window, cx);
    }

    /// Puts a name box on the row `key`, which renames `target` from `before` on Enter or when it loses focus.
    pub(super) fn begin_rename(
        &mut self,
        key: &str,
        target: Rename,
        before: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(before.clone()));
        let events = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.commit_rename(window, cx);
            }
        });
        input.update(cx, |i, cx| {
            i.focus(window, cx);
            i.select_all(window, cx);
        });
        self.items.renaming = Some(Renaming { key: key.to_string(), target, before, input, _events: events });
        cx.notify();
    }

    fn commit_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = self.items.renaming.take() else { return };
        // A blur arrives after what was clicked has the focus, which it keeps.
        let held = r.input.focus_handle(cx).is_focused(window);
        let name = r.input.read(cx).value().to_string();
        if name.trim() != r.before.trim() {
            let target = r.target.clone();
            let label = Some(tr!("step.label.rename", step = r.before.trim()));
            let edited = self
                .viewport
                .update(cx, |v, cx| v.edit_step(None, label, move |d| items::rename(d, &target, &name), cx));
            if let Err(why) = edited {
                log::info!("the rename was not applied: {why}");
            }
        }
        if held {
            window.focus(&self.items.focus, cx);
        }
        cx.notify();
    }

    fn cancel_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.items.renaming.take().is_some() {
            window.focus(&self.items.focus, cx);
            cx.notify();
        }
    }

    fn key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if ev.keystroke.key != "f2" || self.items.renaming.is_some() {
            return;
        }
        let nodes = self.item_nodes(cx);
        let Some(key) = items::f2_rename(&self.items.selection, &nodes).map(|n| n.k.clone()) else { return };
        self.start_rename(&key, window, cx);
    }

    /// The name box on row `key` while it is being renamed.
    pub(super) fn rename_box(&self, t: &Theme, key: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let r = self.items.renaming.as_ref().filter(|r| r.key == key)?;
        Some(
            div()
                .flex_1()
                .min_w_0()
                .h(px(24.))
                .px(px(6.))
                .flex()
                .items_center()
                .rounded(px(R_LG))
                .squircle()
                .bg(t.field_bg)
                .border_1()
                .border_color(t.accent)
                .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                    if ev.keystroke.key == "escape" {
                        cx.stop_propagation();
                        this.cancel_rename(window, cx);
                    }
                }))
                .child(
                    Input::new(&r.input)
                        .appearance(false)
                        .bordered(false)
                        .focus_bordered(false)
                        .text_size(px(FS_BODY))
                        .p_0(),
                )
                .into_any_element(),
        )
    }

    fn item_row(
        &self,
        t: &Theme,
        nodes: &Rc<Vec<Node>>,
        i: usize,
        picked: &items::Picked,
        elements: &Rc<Vec<ElementDef>>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let node = &nodes[i];
        if node.kind == Kind::Empty {
            return text(t, FS_SMALL)
                .h(px(compact::press(ROW)))
                .flex()
                .items_center()
                .pl(px(items::row_indent(node.depth)))
                .text_color(t.text_mute)
                .child(node.label.clone())
                .into_any_element();
        }
        let folder = node.is_folder();
        let selected = picked.row(node)
            || node.k.strip_prefix("l:").is_some_and(|id| self.viewport.read(cx).selected_light() == Some(id))
            || node.k.strip_prefix("pr:").is_some_and(|id| self.viewport.read(cx).selected_prop() == Some(id));
        let hidden = node.eye.as_ref().is_some_and(|e| !e.visible);
        let indent = if folder { items::folder_indent(node.depth) } else { items::row_indent(node.depth) };
        let color: Hsla = if node.error {
            t.error.into()
        } else if node.dim || node.suppressed || hidden {
            t.text_mute.into()
        } else if folder {
            t.text.into()
        } else {
            t.text_dim.into()
        };
        let label: AnyElement = match self.rename_box(t, &node.k, cx) {
            Some(b) => b,
            None => text(t, FS_BODY)
                .id(SharedString::from(format!("name-{}", node.k)))
                .debug_selector(|| format!("name-{}", node.k))
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(color)
                .when(folder, |d| d.font_weight(W_SEMIBOLD))
                .when(node.suppressed, |d| d.line_through())
                .tooltip(crate::ui::tooltip::text(node.label.clone()))
                .child(node.label.clone())
                .into_any_element(),
        };
        let caret = folder.then(|| {
            let collapsed = matches!(node.kind, Kind::Folder { collapsed: true, .. });
            let key = node.k.clone();
            div()
                .id(SharedString::from(format!("caret-{}", node.k)))
                .size(px(14.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.items.collapse.toggle(&key);
                    cx.notify();
                }))
                .child(icon(if collapsed { "caretRight" } else { "caretDown" }, 12., t.text_mute))
        });
        let badge = match &node.kind {
            Kind::Folder { count, .. } => Some(
                text(t, FS_MICRO)
                    .font_weight(W_SEMIBOLD)
                    .flex_none()
                    .min_w(px(20.))
                    .h(px(16.))
                    .px(px(5.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(R_PILL))
                    .bg(t.raised)
                    .text_color(t.text_dim)
                    .child(count.to_string()),
            ),
            _ => None,
        };
        let raised = t.raised;
        let eye = node.eye.as_ref().map(|eye| {
            let visible = eye.visible;
            let eye_nodes = nodes.clone();
            let eye = div()
                .id(SharedString::from(format!("eye-{}", node.k)))
                .debug_selector(|| format!("eye-{}", node.k))
                .size(px(20.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(FLOAT_CHIP_RADIUS))
                .squircle()
                .tooltip(crate::ui::tooltip::text(i18n::t("items.eye.tip")))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        if let Some(eye) = &eye_nodes[i].eye {
                            this.eye_down(eye, ev.modifiers.alt, cx);
                        }
                    }),
                )
                .child(icon(if visible { "visible" } else { "hidden" }, 14., t.text_mute));
            hover_bg(SharedString::from(format!("eye-bg-{}", node.k)), eye, Rgb::TRANSPARENT, raised)
        });
        let (click_nodes, menu_nodes) = (nodes.clone(), nodes.clone());
        let row = div()
            .id(SharedString::from(format!("row-{}", node.k)))
            .debug_selector(|| format!("row-{}", node.k))
            .flex_none()
            .h(px(compact::press(ROW)))
            .flex()
            .items_center()
            .pl(px(indent))
            .pr(px(6.))
            .gap(px(8.))
            .rounded(px(FLOAT_CHIP_RADIUS))
            .squircle()
            .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                this.row_click(&click_nodes[i], ev, &click_nodes, window, cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    window.focus(&this.items.focus, cx);
                    this.row_menu(&menu_nodes[i], ev.position, &menu_nodes, window, cx);
                    // Else the tree under the row takes the focus back from the menu on this same press.
                    window.prevent_default();
                }),
            )
            .children(caret)
            .child(icon(
                node.icon,
                crate::ui::tokens::ROW_ICON,
                if node.error { t.error.into() } else { Hsla::from(t.text_dim) },
            ))
            .child(label)
            .children(badge)
            .children(eye);
        let renaming = self.items.renaming.is_some();
        let plane = node.k.strip_prefix("o:").or_else(|| node.k.strip_prefix("p:"));
        let row = match plane {
            Some(id) => row.on_hover(row_light(&self.viewport, id)),
            None => row,
        };
        let row = match drag_of(node, &self.items.selection).filter(|_| !renaming) {
            Some(dragged) => {
                let carried = ItemDrag { dragged, icon: node.icon, label: node.label.clone().into() };
                row.on_drag(carried, |c, _, _, cx| cx.new(|_| c.clone()))
            }
            None => row,
        };
        let row = match drop_on(&node.k) {
            Some(on) => {
                let (wash, els, on2) = (t.accent_wash, elements.clone(), on.clone());
                row.drag_over::<ItemDrag>(
                    move |s, c, _, _| {
                        if items::can_drop(&els, &c.dragged, &on2) {
                            s.bg(wash)
                        } else {
                            s
                        }
                    },
                )
                .on_drop(cx.listener(move |this, c: &ItemDrag, _, cx| this.drop_items(&c.dragged, &on, cx)))
            }
            None => row,
        };
        let id = SharedString::from(format!("row-bg-{}", node.k));
        row_bg(id, row, selected, t.hover_wash, t.accent_wash).into_any_element()
    }

    fn items_menu(&self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (pos, acts): (Point<Pixels>, Vec<(String, Act, bool)>) = match self.items.menu.as_ref()? {
            Menu::Filter(pos) => (
                *pos,
                items::FILTERS
                    .iter()
                    .map(|f| (f.label().to_string(), Act::Filter(*f), *f == self.items.filter))
                    .collect(),
            ),
            Menu::More(pos) => {
                let sel = &self.items.selection;
                let mut acts = Vec::new();
                if self.item_nodes(cx).iter().any(|n| n.eye.is_some() && sel.has(&n.k)) {
                    acts.push((i18n::t("items.more.hideSelected"), Act::HideSelected, false));
                }
                acts.push((i18n::t("items.more.showHidden"), Act::ShowHidden, false));
                acts.push((i18n::t("items.more.invert"), Act::Invert, false));
                (*pos, acts)
            }
        };
        let rows = acts
            .into_iter()
            .enumerate()
            .map(|(i, (label, act, on))| {
                menu_row(t, ("items-menu", i), label, on)
                    .on_click(cx.listener(move |this, _, window, cx| this.act(act.clone(), window, cx)))
                    .into_any_element()
            })
            .collect();
        let close = cx.listener(|this, _: &MouseDownEvent, _, cx| {
            this.items.menu = None;
            cx.notify();
        });
        Some(popup(t, pos, close, rows).into_any_element())
    }

    pub(super) fn items_card(&mut self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let tab = |i: usize, label: &'static str, cx: &mut Context<Self>| {
            let on = self.items_tab == i;
            text(t, FS_BODY)
                .id(label)
                .font_weight(W_SEMIBOLD)
                .pt(px(S_1))
                .px(px(S_2))
                .pb(px(6.))
                .when(compact::on(), |d| d.h(px(compact::TARGET)).flex().items_center())
                .relative()
                .text_color(if on { t.text } else { t.text_dim })
                .when(on, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left(relative(0.25))
                            .right(relative(0.25))
                            .bottom_0()
                            .h(px(2.))
                            .rounded(px(R_PILL))
                            .bg(t.accent),
                    )
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.items_tab = i;
                    this.items.menu = None;
                    this.items.geo.menu = None;
                    this.viewport.update(cx, |v, cx| v.set_highlight(None, cx));
                    cx.notify();
                }))
                .child(i18n::t(label))
        };
        let tabs = div().flex().pl(px(5.)).child(tab(0, "items.tab.items", cx)).child(tab(1, "items.tab.geometry", cx));
        let card = float_card(t)
            .relative()
            .children(crate::guide::spots::here(crate::guide::spots::BROWSER, None))
            .w(px(crate::ui::compact::card_w(layout::width(Part::Items))))
            .flex_1()
            .min_h_0()
            .when(!compact::on(), |d| {
                d.child(layout::handle(Part::Items, card_head(t, "Items", i18n::t("items.title"), "toggle-items")))
            })
            .child(tabs);
        if self.items_tab == 1 {
            return card.child(self.geometry_tab(t, window, cx));
        }

        let filter = picker(t, "items-filter", self.items.filter.label()).mx(px(14.)).mt(px(S_2)).on_click(
            cx.listener(|this, ev: &ClickEvent, _, cx| {
                this.items.menu = Some(Menu::Filter(ev.position()));
                cx.notify();
            }),
        );
        let nodes = self.item_nodes(cx);
        let picked = items::Picked::new(&self.items.selection);
        let elements = Rc::new(self.elements());
        let mut rows: Vec<AnyElement> =
            (0..nodes.len()).map(|i| self.item_row(t, &nodes, i, &picked, &elements, cx)).collect();
        let params = self.param_section(t, window, cx);
        let at = super::items_params::insert_at(&nodes);
        if let Some(i) = self.items.reveal.take().and_then(|key| nodes.iter().position(|n| n.k == key)) {
            self.items.list.scroll_to_item(if i < at { i } else { i + params.len() });
        }
        rows.splice(at..at, params);
        rows.extend(self.ref_image_rows(t, cx));
        let more = icon_button(t, "items-more", "more", 24., 15., t.text_mute)
            .debug_selector(|| "items-more".into())
            .tooltip(crate::ui::tooltip::text(i18n::t("items.more.tip")))
            .on_click(cx.listener(|this, ev: &ClickEvent, _, cx| {
                this.items.menu = Some(Menu::More(ev.position()));
                cx.notify();
            }));
        let menu = self.items_menu(t, cx);
        card.track_focus(&self.items.focus)
            .on_key_down(cx.listener(Self::key_down))
            .child(filter)
            .child(
                div()
                    .id("items-groups")
                    .debug_selector(|| "items-groups".into())
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.items.list)
                    .pt(px(14.))
                    .px(px(S_2))
                    .flex()
                    .flex_col()
                    .children(rows),
            )
            .child(div().flex().justify_end().p(px(S_2)).child(more))
            .children(menu)
    }
}

#[cfg(test)]
#[path = "items_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "joint_tool_tests.rs"]
mod joint_tool_tests;

#[cfg(test)]
#[path = "mechanism_tool_tests.rs"]
mod mechanism_tool_tests;
