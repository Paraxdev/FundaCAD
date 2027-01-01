//! The tool rail: a narrow column of icons whose content follows the mode (model, selection, sketch, a running tool).
//! Hovering it shows each icon's name and keys beside it. A category opens one column of tool rows, a nested family
//! opens a second column beside its row, a variants tile runs its face and shows the rest on a hold, right click or
//! its corner.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Instant;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::layout::{self, Area, RailAt};
use super::rail::model::{self, Effect, Entry, Family, Hold, HoldEvent, Mode, Style, Tool};
use super::rail::{self, Button, COMPACT_GAP, COMPACT_TILE, GAP, SEP, SHADOW_ROOM};
use super::value_popup::room::{self, Side};
use super::Shell;
use crate::i18n::t;
use crate::overlay::MenuRow;
use crate::theme::{Theme, FLOAT_GAP, RAIL_TILE, S_2};
use crate::ui::{tooltip, Control as _, Menu, MenuItem};

/// Between the rail and its flyout.
const FLYOUT_GAP: f32 = 8.;
/// What the name of the running tool or sketch takes beside its tile in a flat rail.
const HEAD_ROOM: f32 = 180.;
/// The widest a nested family's column gets.
const SUB_ROOM: f32 = 280.;

type Spots = Rc<RefCell<Vec<(SharedString, Bounds<Pixels>)>>>;
type Spot = Rc<Cell<Option<Bounds<Pixels>>>>;

#[derive(Default)]
pub(super) struct RailState {
    /// The family whose flyout is up.
    open: Option<SharedString>,
    hold: Hold,
    pressed: bool,
    timer: Option<Task<()>>,
    pen_hover: Option<Task<()>>,
    /// The flyout came up from a hover on a caret, so it goes again once the pointer leaves.
    by_hover: bool,
    /// When the pointer left a hover opened flyout and its tile.
    left: Option<Instant>,
    linger: Option<Task<()>>,
    /// The rail tile the open flyout hangs off.
    anchor: Option<SharedString>,
    /// Each variants family's face, the variant last picked.
    chosen: HashMap<SharedString, SharedString>,
    /// The sketch tool armed now, lit on the rail.
    armed: Option<SharedString>,
    /// The sketch tools this build runs, the rest drawn muted. Empty outside a sketch.
    built: HashSet<SharedString>,
    mode: Option<Mode>,
    rail: Spot,
    /// The flyout's tiles as drawn, a press anywhere else closes it.
    shown: Spots,
    /// The rail's family tiles, to hang the flyout off.
    tiles: Spots,
    /// The flyout's tool rows, what a hold is released over.
    picks: Spots,
    /// The flyout's nested family rows, to hang their second column off.
    nests: Spots,
    /// The flyout as drawn.
    fly: Spot,
    /// The nested family whose second column is up.
    sub: Option<SharedString>,
    /// The height of the tile last pressed for a tool, and when.
    pressed_at: Cell<Option<(Pixels, Instant)>>,
    /// None until the first interaction with the new document.
    over: Option<bool>,
    /// A notice or a panel needs the space beside the phone's icons.
    covered: bool,
    list: ScrollHandle,
}

impl RailState {
    /// Where the rail ends in the window, whose own spots all count in the pixels of its area.
    pub(super) fn right_edge(&self) -> Option<Pixels> {
        self.rail.get().map(|b| b.right() * layout::zoom(Area::Rail))
    }

    /// The height of the tile whose press just started a tool, None for one started by key.
    pub(super) fn take_pressed(&self) -> Option<Pixels> {
        self.pressed_at.take().filter(|(_, at)| at.elapsed().as_secs() < 2).map(|(y, _)| y * layout::zoom(Area::Rail))
    }

    /// A tool in a flyout starts at the tile the flyout hangs off, one picked by a hold at its family's.
    fn note_pressed(&self, action: &str, group: Option<&str>) {
        let tiles = self.tiles.borrow();
        let ids = [Some(action), group, self.anchor.as_deref().filter(|_| self.open.is_some())];
        let tile = ids.into_iter().flatten().find_map(|id| tiles.iter().find(|(k, _)| k == id));
        self.pressed_at.set(tile.map(|(_, b)| (b.top(), Instant::now())));
    }

    fn unhover(&mut self) {
        (self.by_hover, self.left, self.linger) = (false, None, None);
    }

    pub(super) fn opened_document(&mut self) {
        self.over = None;
        self.pen_hover = None;
    }

    /// The names go over the view beside the rail, where the rail at the left has room for them.
    fn labels(&self) -> bool {
        layout::rail() == RailAt::Left
            && self.show_names(crate::ui::compact::on() || cfg!(any(target_os = "android", target_os = "ios")))
    }

    fn show_names(&self, phone: bool) -> bool {
        if self.open.is_some() {
            return false;
        }
        if phone {
            // Introduce the tools before the first tap. Keep the drawing area free in a sketch.
            return !self.covered
                && matches!(self.mode, Some(Mode::Model | Mode::Selection))
                && self.over.unwrap_or(true);
        }
        self.over == Some(true) || matches!(self.mode, Some(Mode::Selection | Mode::Sketch))
    }

    fn point_at(&mut self, at: Point<Pixels>) -> bool {
        let Some(bounds) = self.rail.get() else { return false };
        // Include the visible pills, but not the empty rectangle beside a shorter row.
        let over = bounds.contains(&at)
            && (!crate::ui::compact::on()
                || at.x <= bounds.left() + px(RAIL_TILE)
                || self.tiles.borrow().iter().any(|(_, b)| b.contains(&at)));
        let before = self.labels();
        self.over = Some(over);
        before != self.labels()
    }
}

#[derive(Clone)]
enum Act {
    Run(SharedString),
    Deselect,
    ExitSketch,
    CancelTool,
    Foot(&'static str),
}

/// The button over the list that names what the rail is showing.
struct Head {
    button: Button,
    act: Act,
}

fn contains(spots: &Spots, at: Point<Pixels>) -> Option<SharedString> {
    spots.borrow().iter().find(|(_, b)| b.contains(&at)).map(|(k, _)| k.clone())
}

fn measure(spots: Spots, key: SharedString) -> impl IntoElement {
    canvas(
        move |b, _, _| {
            let mut s = spots.borrow_mut();
            s.retain(|(k, _)| *k != key);
            s.push((key, b));
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// Fits the rail again when its height changes, as FundaCAD 1's ResizeObserver did: the fit reads the last frame's
/// height, so a resize would otherwise keep the old fit until something else redraws.
fn measure_rail(cell: Spot) -> impl IntoElement {
    canvas(
        move |b, window, _| {
            if cell.replace(Some(b)).is_none_or(|old| old.size != b.size) {
                window.request_animation_frame();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

fn model_entries(cx: &App) -> Vec<Entry> {
    let hint = |a: &str| crate::commands::hint(cx, a);
    let built: Vec<(&str, SharedString)> =
        crate::commands::available(cx).into_iter().map(|c| (c.id, c.label)).collect();
    let off = |a: &str| crate::plugins::RAIL_TOOLS.contains(&a) && !built.iter().any(|(b, _)| *b == a);
    let mut out = model::without(model::model_rail(&hint), &off);
    out.extend(model::print_family(&built, t("rail.print").into(), &hint).map(Entry::Family));
    out
}

/// The rail's tools as menu rows, those of the sketch while one is open.
pub(super) fn tool_rows(cx: &App) -> Vec<MenuRow> {
    fn rows(entries: Vec<Entry>, live: &[crate::commands::Command]) -> Vec<MenuRow> {
        let row = |e| match e {
            Entry::Gap(_) => MenuRow::Separator,
            Entry::Family(f) => MenuRow::Submenu { label: f.label, rows: rows(f.items, live) },
            Entry::Tool(t) => {
                let off = !live.iter().any(|c| *c.id == *t.action);
                MenuRow::Item(crate::overlay::MenuItem::tool(t.action, t.label, t.keys).disabled(off))
            }
        };
        entries.into_iter().map(row).collect()
    }
    let entries = match crate::commands::mode(cx) {
        crate::commands::Mode::Model => model_entries(cx),
        crate::commands::Mode::Sketch => model::sketch_rail(&|a| crate::commands::hint(cx, a)),
    };
    rows(entries, &crate::commands::available(cx))
}

impl Shell {
    fn rail_mode(&self, cx: &App) -> Mode {
        let v = self.viewport.read(cx);
        let selected = model::Counts::of(v.selection()).primary().is_some();
        model::mode(v.sketching(), v.running().is_some(), selected)
    }

    fn rail_entries(&self, mode: Mode, cx: &App) -> Vec<Entry> {
        let hint = |a: &str| crate::commands::hint(cx, a);
        match mode {
            Mode::Model => model_entries(cx),
            Mode::Sketch => model::sketch_rail(&hint),
            Mode::Running => Vec::new(),
            Mode::Selection => {
                let v = self.viewport.read(cx);
                let counts = model::Counts::of(v.selection());
                let built = crate::commands::available(cx);
                let has = |id: &str| built.iter().any(|c| c.id == id);
                let mut out = Vec::new();
                if v.can_sketch_on_selection() {
                    let sketch = model::ribbon_tool("sketch").map(|s| model::tool(&s, &hint));
                    out.extend(sketch.map(|s| Entry::Tool(Tool { action: "sketch-on-face".into(), ..s })));
                }
                out.extend(
                    model::offers(counts)
                        .into_iter()
                        .filter(|id| has(id))
                        .filter_map(model::ribbon_tool)
                        .map(|t| Entry::Tool(model::tool(&t, &hint))),
                );
                if let Some((kind, n)) = counts.primary() {
                    let offers = crate::plugins::offers::tools_for(cx, &built, kind.pick(), n);
                    out.extend(model::plugin_tiles(offers, &hint));
                }
                if counts.primary().is_some_and(|(k, _)| k == model::Kind::Body) && has("isolate") {
                    out.push(Entry::Tool(Tool {
                        action: "isolate".into(),
                        label: crate::i18n::tr!("rail.look.isolate", n = counts.body).into(),
                        glyph: "isolate".into(),
                        keys: None,
                        variant: None,
                    }));
                }
                out
            }
        }
    }

    fn rail_head(&self, mode: Mode, cx: &App) -> Option<Head> {
        let v = self.viewport.read(cx);
        let button =
            |id: &str, glyph: &str, label: String, sub: Option<String>, keys: Option<&str>, lit: bool| Button {
                id: id.to_owned().into(),
                glyph: glyph.to_owned().into(),
                label: label.into(),
                sub: sub.map(Into::into),
                keys: keys.map(|k| SharedString::from(k.to_owned())),
                lit,
                menu: false,
                muted: false,
                keep_sub: true,
            };
        match mode {
            Mode::Model => None,
            Mode::Sketch => {
                let name =
                    v.sketch_rail().map(|(n, _, _)| n).filter(|n| !n.is_empty()).unwrap_or_else(|| t("rail.newSketch"));
                let b = button("finish", "close", t("rail.exitSketching"), Some(name), None, false);
                Some(Head { button: b, act: Act::ExitSketch })
            }
            Mode::Running => {
                let run = v.running()?;
                let feat = v.doc().and_then(|d| crate::tools::feature(d, &run.feature)).and_then(|f| f.as_object());
                let kind = feat.and_then(|f| f.get("type").and_then(|t| t.as_str())).unwrap_or_default();
                let glyph = model::ribbon_tool(kind)
                    .filter(|_| feat.is_some_and(|f| !f.contains_key("kind")))
                    .map(|t| t.glyph)
                    .or_else(|| feat.map(|f| crate::document::meta(f).0))
                    .unwrap_or("dot")
                    .to_owned();
                let chrome = super::tool_chrome::current(v, cx)?;
                let b = super::tool_chrome::chip::head(&chrome, glyph);
                Some(Head { button: b, act: Act::CancelTool })
            }
            Mode::Selection => {
                let sub = model::summary(model::Counts::of(v.selection()));
                let b = button("deselect", "select-all", t("rail.deselectAll"), sub, Some("Esc"), false);
                Some(Head { button: b, act: Act::Deselect })
            }
        }
    }

    fn rail_act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        if let Act::Run(a) = &act {
            self.rail.note_pressed(a, None);
        }
        self.run_act(act, window, cx);
    }

    fn run_act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        self.close_flyout(cx);
        match act {
            Act::Run(a) if a == "sketch-on-face" => self.viewport.update(cx, |v, cx| v.sketch_on_selection(cx)),
            Act::Run(a) => crate::commands::run_later(a, window, cx),
            Act::Deselect => self.viewport.update(cx, |v, cx| v.clear_selection(cx)),
            Act::ExitSketch => self.viewport.update(cx, |v, cx| v.finish_sketch(cx)),
            Act::CancelTool => self.viewport.update(cx, |v, cx| v.finish(false, cx)),
            Act::Foot(label) => self.rail_tool(label, window, cx),
        }
    }

    fn armed(&self, action: &str) -> bool {
        self.rail.armed.as_deref() == Some(action)
    }

    fn muted(&self, action: &str) -> bool {
        !self.rail.built.is_empty() && !self.rail.built.contains(action)
    }

    fn close_flyout(&mut self, cx: &mut Context<Self>) {
        let r = &mut self.rail;
        r.unhover();
        if r.open.is_some() || r.hold != Hold::Idle {
            (r.open, r.sub, r.hold, r.pressed, r.timer) = (None, None, Hold::Idle, false, None);
            r.picks.borrow_mut().clear();
            r.shown.borrow_mut().clear();
            r.nests.borrow_mut().clear();
            cx.notify();
        }
    }

    fn toggle_category(&mut self, id: SharedString, cx: &mut Context<Self>) {
        let again = self.rail.open.as_ref() == Some(&id);
        self.close_flyout(cx);
        if !again {
            self.rail.open = Some(id);
            cx.notify();
        }
    }

    fn send_hold(&mut self, ev: HoldEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (next, effect) = model::hold_step(&self.rail.hold, ev);
        self.rail.hold = next;
        if !matches!(self.rail.hold, Hold::Pressing { .. }) {
            self.rail.timer = None;
        }
        if self.rail.hold == Hold::Idle {
            self.rail.pressed = false;
        }
        cx.notify();
        let entries = if matches!(effect, Effect::RunDefault(_)) {
            self.rail_entries(self.rail_mode(cx), cx)
        } else {
            Vec::new()
        };
        if matches!(effect, Effect::Open(_) | Effect::Close) {
            self.rail.unhover();
        }
        match effect {
            Effect::None => {}
            Effect::Open(id) => self.rail.open = Some(id),
            Effect::Close => {
                (self.rail.open, self.rail.sub) = (None, None);
                self.rail.picks.borrow_mut().clear();
            }
            Effect::RunDefault(id) => {
                let chosen = self.rail.chosen.get(&id).map(|s| s.as_ref());
                let face = model::find(&entries, &id)
                    .and_then(|f| model::face_of(f, chosen, |a| !self.muted(a)))
                    .map(|f| f.action.clone());
                if let Some(face) = face {
                    self.rail.note_pressed(&face, Some(&id));
                    self.run_act(Act::Run(face), window, cx);
                }
            }
            Effect::Pick { action, .. } if self.muted(&action) => self.close_flyout(cx),
            Effect::Pick { group, action } => {
                self.rail.note_pressed(&action, Some(&group));
                self.rail.chosen.insert(group, action.clone());
                self.run_act(Act::Run(action), window, cx);
            }
        }
    }

    fn press_family(&mut self, f: &Family, right: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (group, variants) = (f.id.clone(), f.items.len() > 1);
        if right {
            return self.send_hold(HoldEvent::ContextMenu { group, variants }, window, cx);
        }
        self.send_hold(HoldEvent::Press { group, variants }, window, cx);
        self.rail.pressed = matches!(self.rail.hold, Hold::Pressing { .. });
        if !self.rail.pressed {
            return;
        }
        self.rail.timer = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(model::HOLD).await;
            let _ = this.update_in(cx, |s, window, cx| s.send_hold(HoldEvent::Hold, window, cx));
        }));
    }

    fn rail_release(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.rail.pressed {
            return;
        }
        let over = self.rail.hold.group().cloned().zip(contains(&self.rail.picks, at));
        self.send_hold(HoldEvent::Release { over }, window, cx);
    }

    /// A press outside the rail and its flyout closes the flyout, as FundaCAD 1's Popover.
    fn rail_press_outside(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if self.rail.point_at(at) {
            cx.notify();
        }
        let inside = press_inside(&self.rail.rail, &self.rail.shown, at) || crate::guide::holds(at);
        if self.rail.open.is_some() && !inside {
            self.rail_cancel(cx);
        }
    }

    /// Esc closes an open nested column first, then the flyout, and is kept from everything else when the flyout was
    /// pressed open and no field has focus. Returns whether it was kept.
    pub(super) fn rail_escape(&mut self, typing: bool, cx: &mut Context<Self>) -> bool {
        if !typing && self.rail.open.is_some() && self.close_sub(cx) {
            return true;
        }
        let (_, swallow) = model::escape(self.rail.open.is_some(), self.rail.by_hover, typing);
        self.rail_cancel(cx);
        swallow
    }

    fn hover_inside(&self, at: Point<Pixels>) -> bool {
        let r = &self.rail;
        let tile = r.anchor.as_ref().and_then(|a| r.tiles.borrow().iter().find(|(k, _)| k == a).map(|(_, b)| *b));
        rail::press_inside(tile, r.shown.borrow().iter().map(|(_, b)| *b), at)
    }

    /// A hover opened flyout closes once the pointer has been off its tile and the flyout for the grace time.
    fn rail_hover(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if self.rail.point_at(at) {
            cx.notify();
        }
        if !self.rail.by_hover || self.rail.open.is_none() {
            return;
        }
        let inside = self.hover_inside(at);
        let (left, close) = model::hover_step(true, inside, self.rail.left, Instant::now());
        if close {
            return self.rail_cancel(cx);
        }
        let started = left.is_some() && self.rail.left.is_none();
        self.rail.left = left;
        if left.is_none() {
            self.rail.linger = None;
        } else if started {
            self.rail.linger = Some(cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(model::HOVER_GRACE).await;
                let _ = this.update_in(cx, |s, window, cx| {
                    let Some(at) = s.rail.left else { return };
                    let inside = s.hover_inside(window.mouse_position().map(|v| v / layout::zoom(Area::Rail)));
                    let now = Instant::now().max(at + model::HOVER_GRACE);
                    if model::hover_step(s.rail.by_hover, inside, Some(at), now).1 {
                        s.rail_cancel(cx);
                    }
                });
            }));
        }
    }

    /// Escape, a press outside, or the window going to the back: a press in flight never turns into a hold.
    pub(super) fn rail_cancel(&mut self, cx: &mut Context<Self>) {
        let (next, _) = model::hold_step(&self.rail.hold, HoldEvent::Cancel);
        self.close_flyout(cx);
        self.rail.hold = next;
        self.rail.over = Some(false);
        self.rail.pen_hover = None;
    }

    /// Opens a nested family's second column, in place of any other.
    fn open_sub(&mut self, id: SharedString, cx: &mut Context<Self>) {
        if self.rail.sub.as_ref() != Some(&id) {
            self.rail.sub = Some(id);
            cx.notify();
        }
    }

    fn close_sub(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.rail.sub.take().is_some();
        if open {
            self.rail.nests.borrow_mut().clear();
            cx.notify();
        }
        open
    }

    fn rail_button(&self, t: &Theme, b: Button, act: Act, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let id = SharedString::from(format!("rail:{}", b.id));
        // The tile and the pill occlude the view, which would hide the row's own hitbox, so a cover on top takes the click.
        let cover = div().id(id.clone()).debug_selector(move || id.to_string()).absolute().inset_0();
        let cover = self.named(cover, &b);
        let cover = if b.muted {
            cover
        } else {
            cover
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, window, cx| this.rail_act(act.clone(), window, cx)))
        };
        let key = b.id.clone();
        rail::button(t, b, compact, self.rail.labels())
            .relative()
            .child(cover)
            .child(measure(self.rail.tiles.clone(), key))
            .into_any_element()
    }

    /// `cover` with the tile's name in a tooltip where no label shows beside it.
    fn named(&self, cover: Stateful<Div>, b: &Button) -> Stateful<Div> {
        match layout::rail() {
            RailAt::Top if b.keep_sub => cover,
            RailAt::Right | RailAt::Top if self.rail.open.is_none() => cover.tooltip(tooltip::text(b.words())),
            _ => cover,
        }
    }

    fn family_button(&self, t: &Theme, f: &Family, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let open = self.rail.open.as_ref();
        let holding = self.rail.hold.group() == Some(&f.id);
        let chosen = self.rail.chosen.get(&f.id).map(|s| s.as_ref());
        let face = if f.style == Style::Variants { model::face_of(f, chosen, |a| !self.muted(a)) } else { None };
        let b = Button {
            id: f.id.clone(),
            glyph: face.map_or(f.glyph.clone(), |t| t.glyph.clone()),
            label: f.label.clone(),
            sub: face.map(|t| t.short()).filter(|s| **s != f.label).cloned(),
            keys: face.and_then(|t| t.keys.clone()),
            lit: open == Some(&f.id) || holding || face.is_some_and(|t| self.armed(&t.action)),
            menu: f.style == Style::Category,
            muted: face.is_some_and(|t| self.muted(&t.action)),
            keep_sub: false,
        };
        let size = if compact { COMPACT_TILE } else { RAIL_TILE };
        let cover =
            div().id(ElementId::Name(format!("rail-family:{}", f.id).into())).absolute().inset_0().cursor_pointer();
        let cover = self.named(cover, &b);
        let group = f.id.clone();
        let variants = f.style == Style::Variants;
        let cover = cover.on_hover(cx.listener(move |this, over: &bool, window, cx| {
            this.rail.pen_hover = None;
            if !*over || last_pointer() != PointerKind::Pen || this.rail.pressed {
                return;
            }
            let group = group.clone();
            // Leave time to read a name before the pen opens its category.
            let delay = if crate::ui::compact::on() && this.rail.labels() { 450 } else { 150 };
            this.rail.pen_hover = Some(cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(std::time::Duration::from_millis(delay)).await;
                let _ = this.update_in(cx, |s, window, cx| {
                    if last_pointer() != PointerKind::Pen || s.rail.pressed || s.rail.open.as_ref() == Some(&group) {
                        return;
                    }
                    if variants {
                        s.show_variants(group, true, window, cx);
                    } else {
                        s.toggle_category(group, cx);
                        s.rail.by_hover = true;
                    }
                });
            }));
        }));
        let cover = match f.style {
            Style::Category => {
                let (left, right) = (f.id.clone(), f.id.clone());
                cover
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_category(left.clone(), cx)))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, _, _, cx| this.toggle_category(right.clone(), cx)),
                    )
            }
            Style::Variants => {
                let (left, right) = (f.clone(), f.clone());
                cover
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.press_family(&left, false, window, cx);
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.press_family(&right, true, window, cx);
                        }),
                    )
            }
        };
        let el = rail::button(t, b, compact, self.rail.labels()).relative().child(cover);
        let el = match f.style {
            Style::Variants => el.child(self.caret(t, f, size, cx)),
            Style::Category => el,
        };
        el.child(measure(self.rail.tiles.clone(), f.id.clone())).into_any_element()
    }

    /// A variants tile's corner caret: a hover on it shows the variants until the pointer leaves, a press pins them or
    /// closes pinned ones, the rest of the tile runs the face.
    fn caret(&self, t: &Theme, f: &Family, size: f32, cx: &mut Context<Self>) -> AnyElement {
        const ZONE: f32 = 15.;
        let (press, hover) = (f.id.clone(), f.id.clone());
        let at = px(size - ZONE - 3.);
        let mark = div().absolute().left(at).top(at).size(px(ZONE));
        let mark = mark.child(super::value_popup::corner_caret(t.text_mute));
        if crate::ui::compact::on() {
            // Too small for a finger, which holds the tile instead.
            return mark.into_any_element();
        }
        mark.id(ElementId::Name(format!("rail-caret:{}", f.id).into()))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.show_variants(press.clone(), false, window, cx);
                }),
            )
            .on_hover(cx.listener(move |this, on: &bool, window, cx| {
                if *on {
                    this.show_variants(hover.clone(), true, window, cx);
                }
            }))
            .into_any_element()
    }

    fn show_variants(&mut self, group: SharedString, hover: bool, window: &mut Window, cx: &mut Context<Self>) {
        match (self.rail.open.as_ref() == Some(&group), hover, self.rail.by_hover) {
            (false, ..) => {
                self.send_hold(HoldEvent::ContextMenu { group, variants: true }, window, cx);
                self.rail.by_hover = hover;
            }
            (true, true, _) => {}
            (true, false, true) => {
                self.rail.unhover();
                cx.notify();
            }
            (true, false, false) => self.rail_cancel(cx),
        }
    }

    fn entry(&self, t: &Theme, e: &Entry, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        match e {
            Entry::Tool(tool) => {
                let b = Button { lit: self.armed(&tool.action), muted: self.muted(&tool.action), ..tool_button(tool) };
                self.rail_button(t, b, Act::Run(tool.action.clone()), compact, cx)
            }
            Entry::Family(f) => self.family_button(t, f, compact, cx),
            Entry::Gap(_) => rail::gap(t, compact, layout::rail() == RailAt::Top).into_any_element(),
        }
    }

    pub(super) fn tool_rail(&mut self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let mode = self.rail_mode(cx);
        let v = self.viewport.read(cx);
        // The hint of what to pick goes where the names would be.
        let picks = v.picking_plane() || v.section_aiming();
        self.rail.covered = crate::ui::compact::on()
            && (picks
                || self.params.read(cx).open
                || self.bench.overlay.read(cx).has_notice()
                || self.sheet().is_some());
        if self.rail.mode.replace(mode).is_some_and(|m| m != mode) {
            // A mode swap replaces every button, so a flyout would be hanging off nothing.
            self.close_flyout(cx);
            self.rail.pen_hover = None;
            self.rail.tiles.borrow_mut().clear();
        }
        let entries = self.rail_entries(mode, cx);
        if self.rail.open.as_ref().is_some_and(|id| model::find(&entries, id).is_none_or(|f| f.items.is_empty())) {
            self.close_flyout(cx);
        }
        self.rail.armed = self.viewport.read(cx).sketch_rail().and_then(|(_, a, _)| a).map(SharedString::from);
        self.rail.built = match mode {
            Mode::Sketch => crate::commands::available(cx).into_iter().map(|c| SharedString::from(c.id)).collect(),
            _ => HashSet::new(),
        };
        if let Some(a) = &self.rail.armed {
            model::follow_armed(&entries, &mut self.rail.chosen, a);
        }
        let head = self.rail_head(mode, cx);
        let foot: Vec<(Button, Act)> = match mode {
            Mode::Sketch => {
                let on = self.viewport.read(cx).sketch_rail().is_some_and(|(_, _, c)| c);
                vec![(foot_button("construction", "offset", "Construction", Some(on)), Act::Run("construction".into()))]
            }
            _ => {
                let f = self.rail_foot(cx);
                vec![
                    (foot_button("isolate", "isolate", "Isolate", f.on("Isolate")), Act::Foot("Isolate")),
                    (
                        foot_button("section", "section", "Section View", f.on("Section View")),
                        Act::Foot("Section View"),
                    ),
                    (foot_button("measure", "measure", "Measure", None), Act::Foot("Measure")),
                ]
            }
        };

        let (side, phone) = (layout::rail(), crate::ui::compact::on());
        let flat = side == RailAt::Top;
        let held = head.as_ref().filter(|_| flat).map_or(0., |_| HEAD_ROOM);
        let along = |b: Bounds<Pixels>| if flat { b.size.width } else { b.size.height };
        let length = self.rail.rail.get().map_or(f32::MAX, |b| along(b).as_f32()) - held;
        let rows = usize::from(mode != Mode::Sketch) + usize::from(head.is_some()) + model::rows(&entries);
        let rail::Fit { compact, scrolls } = match phone {
            // A finger's tiles never shrink, the list scrolls instead, its foot with it.
            true => rail::Fit { compact: false, scrolls: true },
            false => rail::fit(length, rows, model::gaps(&entries), foot.len()),
        };
        // How long the head's name is shows only once it is laid out.
        let scrolls = scrolls || flat;
        let gap = if compact { COMPACT_GAP } else { GAP };

        let search = Button {
            id: "search".into(),
            glyph: "search".into(),
            label: crate::i18n::t("rail.search").into(),
            sub: None,
            keys: crate::commands::hint(cx, "find"),
            lit: false,
            menu: false,
            muted: false,
            keep_sub: false,
        };
        let search = self.rail_button(t, search, Act::Run("find".into()), compact, cx);
        let head = head.map(|mut h| {
            h.button.keep_sub &= side != RailAt::Right;
            self.rail_button(t, h.button, h.act, compact, cx)
        });
        // Exit sketch heads the sketch rail on its own, Search keeps its key there to save a row.
        let mut list: Vec<AnyElement> = match mode {
            Mode::Sketch => head.into_iter().collect(),
            _ => [search].into_iter().chain(head).collect(),
        };
        let tile = if compact { COMPACT_TILE } else { RAIL_TILE };
        let sep = div().relative().flex_none().map(|d| match flat {
            true => d.w(px(SEP)).h(px(tile)),
            false => d.h(px(SEP)),
        });
        list.push(sep.child(layout::rail_grip(t, tile, cx)).into_any_element());
        list.extend(entries.iter().map(|e| self.entry(t, e, compact, cx)));
        let mut foot: Vec<AnyElement> =
            foot.into_iter().map(|(b, act)| self.rail_button(t, b, act, compact, cx)).collect();

        if phone {
            list.push(rail::gap(t, false, false).into_any_element());
            list.append(&mut foot);
        }
        // Beside the rail at the left the foot's names keep a value box away, elsewhere there are none.
        let bare = phone || side != RailAt::Left;
        if bare {
            room::clear_foot();
        }
        if flat {
            room::set_box("rail", Side::Left, None);
        }
        let flyout = self.flyout(&entries, compact, window, cx);
        let e = cx.entity().downgrade();
        let listen = canvas(
            |_, _, _| {},
            move |_, _, window, _| {
                let up = e.clone();
                window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && ev.button == MouseButton::Left {
                        let _ = up.update(cx, |s, cx| s.rail_release(ev.position, window, cx));
                    }
                });
                let moved = e.clone();
                window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = moved.update(cx, |s, cx| s.rail_hover(ev.position, window, cx));
                    }
                });
                let drag = e.clone();
                window.on_mouse_event(move |ev: &TouchDragEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && ev.phase == TouchPhase::Started {
                        let _ = drag.update(cx, |s, cx| s.rail_press_outside(ev.start_position, cx));
                    }
                });
                let down = e.clone();
                window.on_mouse_event(move |ev: &MouseDownEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = down.update(cx, |s, cx| s.rail_press_outside(ev.position, cx));
                    }
                });
            },
        )
        .absolute()
        .size_full();

        let turned = |d: Div| if flat { d.flex_row().items_center() } else { d.flex_col() };
        div()
            .relative()
            .map(|d| if flat { d.w_full().h(px(tile)) } else { d.h_full() })
            .child(measure_rail(self.rail.rail.clone()))
            .child(listen)
            .child(
                div()
                    .size_full()
                    .flex()
                    .map(turned)
                    .justify_between()
                    .gap(px(FLOAT_GAP))
                    .child(
                        div()
                            .id("rail-list")
                            .flex_shrink_1()
                            .min_h_0()
                            .min_w_0()
                            // Note: the list's own wheel handling would act on its whole box, the shadow room too,
                            // so over the Items card and the view it would scroll along with them, and an occluding
                            // tile would hide it. The wheel cover below scrolls it instead.
                            .map(|d| if flat { d.overflow_x_hidden() } else { d.overflow_y_hidden() })
                            .track_scroll(&self.rail.list)
                            .p(px(SHADOW_ROOM))
                            .m(px(-SHADOW_ROOM))
                            // FundaCAD 1's .scrolls rule: without the bottom overhang the clip ends a gap above the foot.
                            .when(scrolls, |d| if flat { d.mr_0() } else { d.mb_0() })
                            // A phone's has no foot, it runs on over the gap under it.
                            .when(phone, |d| d.pb(px(S_2)).mb(px(-S_2)))
                            .flex()
                            .map(|d| if flat { d.flex_row().items_center() } else { d.flex_col() })
                            // The head's label would make every tile under it as wide, over the view.
                            .when(phone, |d| d.items_start())
                            .gap(px(gap))
                            .children(list)
                            .when(!flat, |d| {
                                let at = if side == RailAt::Right { Side::Right } else { Side::Left };
                                d.child(room::measure_box("rail", at))
                            }),
                    )
                    .when(!phone, |d| {
                        d.child(
                            div()
                                .relative()
                                .flex_none()
                                .flex()
                                .map(turned)
                                .gap(px(gap))
                                .children(foot)
                                .when(!bare, |d| d.child(room::measure(room::set_foot))),
                        )
                    }),
            )
            .child(div().absolute().inset_0().when(phone, |d| d.right_auto().w(px(RAIL_TILE))).on_scroll(cx.listener(
                move |this, e: &ScrollEvent, window, cx| {
                    if phone && this.rail.point_at(e.position) {
                        cx.notify();
                    }
                    let list = &this.rail.list;
                    if flat {
                        // A wheel turns up and down, and the bar runs sideways.
                        let by = e.delta.pixel_delta(window.line_height());
                        if e.starts_touch_along(true, list.max_offset().x > Pixels::ZERO) {
                            window.prevent_default();
                        }
                        let mut at = list.offset();
                        let by = if by.x.abs() > by.y.abs() { by.x } else { by.y };
                        let x = (at.x + by).clamp(-list.max_offset().x, Pixels::ZERO);
                        if x != at.x {
                            at.x = x;
                            list.set_offset(at);
                            cx.notify();
                        }
                        return cx.stop_propagation();
                    }
                    if !scrolls || e.position.y > list.bounds().bottom() {
                        return;
                    }
                    if e.starts_touch_along(false, list.max_offset().y > px(0.)) {
                        window.prevent_default();
                    }
                    let mut at = list.offset();
                    let y = (at.y + e.delta.pixel_delta(window.line_height()).y).clamp(-list.max_offset().y, px(0.));
                    if y != at.y {
                        at.y = y;
                        list.set_offset(at);
                        cx.notify();
                    }
                    cx.stop_propagation();
                },
            )))
            .children(flyout)
    }

    /// The open family as one column of cards split at its gaps, wrapped into more columns only when the window is too
    /// short, and a nested family's variants as a second column beside its row.
    fn flyout(
        &mut self,
        entries: &[Entry],
        compact: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let id = self.rail.open.clone()?;
        let family = model::find(entries, &id)?.clone();
        if family.items.is_empty() {
            return None;
        }
        self.rail.anchor = Some(id.clone());
        let anchor = self.rail.tiles.borrow().iter().find(|(k, _)| *k == id).map(|(_, b)| b.origin);
        let side = layout::rail();
        let size = if compact { COMPACT_TILE } else { RAIL_TILE };
        let win = window.viewport_size().map(|v| v / layout::zoom(Area::Rail));
        // Under a bar the flyout has what is left of the window.
        let rail = self.rail.rail.get().map(|b| match side {
            RailAt::Top => {
                let top = b.top() + px(size + FLYOUT_GAP);
                Bounds::new(point(b.left(), top), gpui::size(b.size.width, win.height - top - px(FLOAT_GAP)))
            }
            _ => b,
        });
        let rail_h = rail.map_or(win.height.as_f32(), |b| b.size.height.as_f32());
        let cards = model::cards(&family.items);
        let cols = model::pack(&cards.iter().map(|c| c.len()).collect::<Vec<_>>(), model::flyout_rows(rail_h));
        let col_h = |col: &Vec<(usize, usize, usize)>| {
            col.iter().map(|(_, from, to)| (to - from) as f32 * model::flyout_row() + model::FLYOUT_CARD).sum::<f32>()
        };
        let tallest = cols.iter().map(col_h).fold(0f32, f32::max);
        let top = match (anchor, rail) {
            (Some(a), Some(r)) => (a.y - r.origin.y).as_f32().min(rail_h - tallest).max(0.),
            _ => 0.,
        };
        let across = self.rail.fly.get().map_or(0., |b| b.size.width.as_f32());
        let left = match (anchor, rail) {
            (Some(a), Some(r)) => (a.x - r.left()).as_f32().min(r.size.width.as_f32() - across).max(0.),
            _ => 0.,
        };
        self.rail.picks.borrow_mut().clear();
        self.rail.shown.borrow_mut().clear();
        let columns: Vec<AnyElement> = cols
            .iter()
            .map(|col| {
                let col_cards = col.iter().map(|&(c, from, to)| {
                    let rows = cards[c][from..to].iter().map(|e| self.flyout_row(&family, e, cx));
                    self.rail_card(format!("{id}:{c}:{from}"), rows.collect())
                });
                div().flex().flex_col().gap(px(6.)).children(col_cards).into_any_element()
            })
            .collect();
        let sub = self.sub_column(&family, rail, rail_h, win.width, cx);
        let fly = self.rail.fly.clone();
        let measure = move |b: Bounds<Pixels>, window: &mut Window, _: &mut App| {
            let old = fly.replace(Some(b));
            if side == RailAt::Top && old.is_none_or(|old| old.size != b.size) {
                window.request_animation_frame();
            }
        };
        let flyout = div()
            .id(ElementId::Name(format!("rail-flyout:{id}").into()))
            .debug_selector(|| "rail-flyout".into())
            .absolute()
            .map(|d| match side {
                RailAt::Left => d.left(px(size + FLYOUT_GAP)).top(px(top)),
                RailAt::Right => d.right(px(size + FLYOUT_GAP)).top(px(top)),
                RailAt::Top => d.top(px(size + FLYOUT_GAP)).left(px(left)),
            })
            .flex()
            .items_start()
            .gap(px(6.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(canvas(measure, |_, _, _, _| {}).absolute().size_full())
            .children(columns)
            .children(sub);
        Some(flyout.into_any_element())
    }

    /// One card of the flyout, measured so a press on it stays inside.
    fn rail_card(&self, key: String, rows: Vec<AnyElement>) -> AnyElement {
        let id = ElementId::Name(format!("rail-card:{key}").into());
        div()
            .relative()
            .child(Menu::new(id).children(rows))
            .child(measure(self.rail.shown.clone(), key.into()))
            .into_any_element()
    }

    /// A tool row that runs it, or a nested family's row that opens its variants beside it.
    fn flyout_row(&self, family: &Family, e: &Entry, cx: &mut Context<Self>) -> AnyElement {
        match e {
            Entry::Tool(tool) => self.tool_row(family, tool, cx),
            Entry::Family(f) => {
                let open = self.rail.sub.as_ref() == Some(&f.id);
                let chosen = self.rail.chosen.get(&f.id).map(|s| s.as_ref());
                let glyph = model::face_of(f, chosen, |a| !self.muted(a)).map_or(f.glyph.clone(), |t| t.glyph.clone());
                let item = MenuItem::new(ElementId::Name(format!("rail-nest:{}", f.id).into()), f.label.clone())
                    .dense()
                    .icon(glyph)
                    .submenu()
                    .selected(open);
                let (hover, press) = (f.id.clone(), f.id.clone());
                div()
                    .id(ElementId::Name(format!("rail-nest-row:{}", f.id).into()))
                    .relative()
                    .cursor_pointer()
                    .on_hover(cx.listener(move |this, on: &bool, _, cx| {
                        if *on {
                            this.open_sub(hover.clone(), cx);
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_sub(press.clone(), cx)))
                    .child(item)
                    .child(measure(self.rail.nests.clone(), f.id.clone()))
                    .into_any_element()
            }
            Entry::Gap(_) => div().into_any_element(),
        }
    }

    fn tool_row(&self, family: &Family, tool: &Tool, cx: &mut Context<Self>) -> AnyElement {
        let chosen = self.rail.chosen.get(&family.id).map(|s| s.as_ref());
        let face = family.style == Style::Variants
            && model::face_of(family, chosen, |a| !self.muted(a)).is_some_and(|f| f.action == tool.action);
        let mut item = MenuItem::new(ElementId::Name(format!("rail-row:{}", tool.action).into()), tool.short().clone())
            .dense()
            .icon(tool.glyph.clone())
            .selected(self.armed(&tool.action) || face)
            .disabled(self.muted(&tool.action));
        if let Some(k) = &tool.keys {
            item = item.keys(k.clone());
        }
        let (fam, action) = (family.clone(), tool.action.clone());
        let top = self.rail.open.as_ref() == Some(&family.id);
        div()
            .id(ElementId::Name(format!("rail-pick:{action}").into()))
            .relative()
            .cursor_pointer()
            .when(top, |d| {
                d.on_hover(cx.listener(|this, on: &bool, _, cx| {
                    if *on {
                        this.close_sub(cx);
                    }
                }))
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                if this.muted(&action) {
                    return;
                }
                if fam.style == Style::Variants {
                    this.rail.chosen.insert(fam.id.clone(), action.clone());
                }
                this.rail_act(Act::Run(action.clone()), window, cx);
            }))
            .child(item)
            .child(measure(self.rail.picks.clone(), tool.action.clone()))
            .into_any_element()
    }

    /// The open nested family's variants beside its row's column, level with the row, and wrapped and clamped so all of
    /// it stays within the rail's height.
    fn sub_column(
        &self,
        family: &Family,
        rail: Option<Bounds<Pixels>>,
        rail_h: f32,
        window_w: Pixels,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let sub = self.rail.sub.as_ref()?;
        let nest = family.items.iter().find_map(|e| match e {
            Entry::Family(f) if f.id == *sub => Some(f.clone()),
            _ => None,
        })?;
        let row = self.rail.nests.borrow().iter().find(|(k, _)| k == sub).map(|(_, b)| *b)?;
        let fly = self.rail.fly.get()?;
        let edge = crate::ui::tokens::FLOAT_LIST_PAD + 1.;
        let cols = model::pack(&[nest.items.len()], model::flyout_rows(rail_h));
        let tallest = cols.iter().flatten().map(|(_, from, to)| to - from).max().unwrap_or(0);
        let h = tallest as f32 * model::flyout_row() + model::FLYOUT_CARD;
        let ceiling = rail.map_or(0., |r| r.origin.y / px(1.));
        let floor = ceiling + rail_h;
        let at = ((row.origin.y / px(1.)) - edge).min(floor - h).max(ceiling);
        let left = match crate::ui::compact::now().upright {
            // No room beside the family's own column, so the variants stand over it.
            true => RAIL_TILE,
            false => (row.right() - fly.origin.x) / px(1.) + edge + 6.,
        };
        let cards = cols.iter().flatten().map(|&(_, from, to)| {
            let rows = nest.items[from..to].iter().map(|e| self.flyout_row(&nest, e, cx)).collect();
            self.rail_card(format!("{}:sub:{from}", nest.id), rows)
        });
        let back = match layout::rail() {
            RailAt::Left => false,
            RailAt::Right => true,
            RailAt::Top => row.right() + px(SUB_ROOM) > window_w,
        };
        let right = (fly.right() - row.left()).as_f32() + edge + 6.;
        let column = div()
            .absolute()
            .map(|d| if back { d.right(px(right)) } else { d.left(px(left)) })
            .top(px(at - fly.origin.y / px(1.)))
            .flex()
            .items_start()
            .gap(px(6.))
            .children(cards.collect::<Vec<_>>());
        Some(column.into_any_element())
    }
}

fn tool_button(tool: &Tool) -> Button {
    Button {
        id: tool.action.clone(),
        glyph: tool.glyph.clone(),
        label: tool.label.clone(),
        sub: None,
        keys: tool.keys.clone(),
        lit: false,
        menu: false,
        muted: false,
        keep_sub: false,
    }
}

fn foot_button(id: &str, glyph: &str, label: &'static str, on: Option<bool>) -> Button {
    Button {
        id: id.to_owned().into(),
        glyph: glyph.to_owned().into(),
        label: rail::spoken(label),
        sub: on.map(|on| rail::spoken(if on { "On" } else { "Off" })),
        keys: None,
        lit: on == Some(true),
        menu: false,
        muted: false,
        keep_sub: false,
    }
}

fn press_inside(rail: &Spot, shown: &Spots, at: Point<Pixels>) -> bool {
    rail::press_inside(rail.get(), shown.borrow().iter().map(|(_, b)| *b), at)
}

#[cfg(test)]
#[path = "rail_menu_tests.rs"]
mod tests;
