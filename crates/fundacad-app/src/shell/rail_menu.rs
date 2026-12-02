//! The tool rail as FundaCAD 1's ToolRail.vue: its content follows the mode (model, selection, sketch, a running
//! tool), a category opens a flyout grid of tiles, a variants family runs its face and shows the rest on a hold or a
//! right click.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Instant;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::rail::model::{self, Effect, Entry, Family, Hold, HoldEvent, Mode, Style, Tool};
use super::rail::{self, Button, COMPACT_GAP, COMPACT_TILE, GAP, SEP, SHADOW_ROOM};
use super::Shell;
use crate::i18n::t;
use crate::motion::glass_in_after;
use crate::theme::{Theme, FLOAT_GAP, RAIL_TILE, T_STAGGER};

type Spots = Rc<RefCell<Vec<(SharedString, Bounds<Pixels>)>>>;
type Spot = Rc<Cell<Option<Bounds<Pixels>>>>;

#[derive(Default)]
pub(super) struct RailState {
    /// The family whose flyout is up.
    open: Option<SharedString>,
    hold: Hold,
    pressed: bool,
    timer: Option<Task<()>>,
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
    /// The flyout's tool tiles, what a hold is released over.
    picks: Spots,
    list: ScrollHandle,
}

impl RailState {
    fn unhover(&mut self) {
        (self.by_hover, self.left, self.linger) = (false, None, None);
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
            if cell.replace(Some(b)).is_none_or(|old| old.size.height != b.size.height) {
                window.request_animation_frame();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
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
            Mode::Model => {
                let built: Vec<(&str, SharedString)> =
                    crate::commands::available(cx).into_iter().map(|c| (c.id, c.label)).collect();
                let off = |a: &str| crate::plugins::RAIL_TOOLS.contains(&a) && !built.iter().any(|(b, _)| *b == a);
                let mut out = model::without(model::model_rail(&hint), &off);
                out.extend(model::print_family(&built, t("rail.print").into(), &hint).map(Entry::Family));
                out
            }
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
                if counts.primary().is_some_and(|(k, _)| k == model::Kind::Body) && has("isolate") {
                    out.push(Entry::Tool(Tool {
                        action: "isolate".into(),
                        label: crate::i18n::tr!("rail.look.isolate", n = counts.body).into(),
                        glyph: "isolate".into(),
                        keys: None,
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
        self.close_flyout(cx);
        match act {
            Act::Run(a) if a == "sketch-on-face" => self.viewport.update(cx, |v, cx| v.sketch_on_selection(cx)),
            Act::Run(a) => crate::commands::run(&a, window, cx),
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
            (r.open, r.hold, r.pressed, r.timer) = (None, Hold::Idle, false, None);
            r.picks.borrow_mut().clear();
            r.shown.borrow_mut().clear();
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
        let entries = self.rail_entries(self.rail_mode(cx), cx);
        if matches!(effect, Effect::Open(_) | Effect::Close) {
            self.rail.unhover();
        }
        match effect {
            Effect::None => {}
            Effect::Open(id) => self.rail.open = Some(id),
            Effect::Close => {
                // Closing a family kept inside a category leaves the category up.
                self.rail.open = self.rail.open.as_ref().and_then(|o| parent_of(&entries, o));
                self.rail.picks.borrow_mut().clear();
            }
            Effect::RunDefault(id) => {
                let chosen = self.rail.chosen.get(&id).map(|s| s.as_ref());
                let face = model::find(&entries, &id)
                    .and_then(|f| model::face_of(f, chosen, |a| !self.muted(a)))
                    .map(|f| f.action.clone());
                if let Some(face) = face {
                    self.rail_act(Act::Run(face), window, cx);
                }
            }
            Effect::Pick { group, action } => {
                self.rail.chosen.insert(group, action.clone());
                self.rail_act(Act::Run(action), window, cx);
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
        if self.rail.open.is_some() && !press_inside(&self.rail.rail, &self.rail.shown, at) {
            self.rail_cancel(cx);
        }
    }

    /// Esc closes an open flyout, and is kept from everything else when the flyout was pressed open and no field has
    /// focus. Returns whether it was kept.
    pub(super) fn rail_escape(&mut self, typing: bool, cx: &mut Context<Self>) -> bool {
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
                    let inside = s.hover_inside(window.mouse_position());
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
    }

    fn rail_button(&self, t: &Theme, b: Button, act: Act, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let id = ElementId::Name(format!("rail:{}", b.id).into());
        // The tile and the pill occlude the view, which would hide the row's own hitbox, so a cover on top takes the click.
        let cover = div()
            .id(id)
            .absolute()
            .inset_0()
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| this.rail_act(act.clone(), window, cx)));
        rail::button(t, b, compact).relative().child(cover).into_any_element()
    }

    fn family_button(
        &self,
        t: &Theme,
        f: &Family,
        compact: bool,
        in_flyout: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let open = self.rail.open.as_ref();
        let holding = self.rail.hold.group() == Some(&f.id);
        let nested_open = open.is_some_and(|o| model::find(&f.items, o).is_some());
        let chosen = self.rail.chosen.get(&f.id).map(|s| s.as_ref());
        let face = if f.style == Style::Variants { model::face_of(f, chosen, |a| !self.muted(a)) } else { None };
        let b = Button {
            id: f.id.clone(),
            glyph: face.map_or(f.glyph.clone(), |t| t.glyph.clone()),
            label: f.label.clone(),
            sub: face.filter(|t| t.label != f.label).map(|t| t.label.clone()),
            keys: face.and_then(|t| t.keys.clone()),
            lit: open == Some(&f.id) || holding || nested_open || face.is_some_and(|t| self.armed(&t.action)),
            menu: f.style == Style::Category,
            muted: face.is_some_and(|t| self.muted(&t.action)),
            keep_sub: false,
        };
        let size = if compact { COMPACT_TILE } else { RAIL_TILE };
        let cover =
            div().id(ElementId::Name(format!("rail-family:{}", f.id).into())).absolute().inset_0().cursor_pointer();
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
        let el = rail::button(t, b, compact).relative().child(cover);
        let el = match f.style {
            Style::Variants => el.child(self.caret(t, f, size, cx)),
            Style::Category => el,
        };
        let el = if in_flyout { el } else { el.child(measure(self.rail.tiles.clone(), f.id.clone())) };
        el.into_any_element()
    }

    /// A variants tile's corner caret: a hover on it shows the variants until the pointer leaves, a press pins them or
    /// closes pinned ones, the rest of the tile runs the face.
    fn caret(&self, t: &Theme, f: &Family, size: f32, cx: &mut Context<Self>) -> impl IntoElement {
        const ZONE: f32 = 15.;
        let (press, hover) = (f.id.clone(), f.id.clone());
        div()
            .id(ElementId::Name(format!("rail-caret:{}", f.id).into()))
            .absolute()
            .left(px(size - ZONE - 3.))
            .top(px(size - ZONE - 3.))
            .size(px(ZONE))
            .cursor_pointer()
            .child(super::value_popup::corner_caret(t.text_mute))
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
            Entry::Family(f) => self.family_button(t, f, compact, false, cx),
            Entry::Section { label, .. } => rail::section(t, label, false, compact).into_any_element(),
        }
    }

    pub(super) fn tool_rail(&mut self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let mode = self.rail_mode(cx);
        if self.rail.mode.replace(mode).is_some_and(|m| m != mode) {
            // A mode swap replaces every button, so a flyout would be hanging off nothing.
            self.close_flyout(cx);
            self.rail.tiles.borrow_mut().clear();
        }
        let entries = self.rail_entries(mode, cx);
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

        let height = self.rail.rail.get().map_or(f32::MAX, |b| b.size.height / px(1.));
        let rows = 1 + usize::from(head.is_some()) + model::rows(&entries);
        let rail::Fit { compact, scrolls } = rail::fit(height, rows, model::sections(&entries), foot.len());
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
        let mut list: Vec<AnyElement> = vec![self.rail_button(t, search, Act::Run("find".into()), compact, cx)];
        list.extend(head.map(|h| self.rail_button(t, h.button, h.act, compact, cx)));
        list.push(div().flex_none().h(px(SEP)).into_any_element());
        let first = entries.iter().position(|e| matches!(e, Entry::Section { .. }));
        list.extend(entries.iter().enumerate().map(|(i, e)| match e {
            Entry::Section { label, .. } if Some(i) == first => {
                rail::section(t, label, true, compact).into_any_element()
            }
            e => self.entry(t, e, compact, cx),
        }));
        let foot: Vec<AnyElement> = foot.into_iter().map(|(b, act)| self.rail_button(t, b, act, compact, cx)).collect();

        let flyout = self.flyout(t, &entries, compact, window, cx);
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

        div()
            .relative()
            .h_full()
            .child(measure_rail(self.rail.rail.clone()))
            .child(listen)
            .child(
                div()
                    .h_full()
                    .flex()
                    .flex_col()
                    .justify_between()
                    .gap(px(FLOAT_GAP))
                    .child(
                        div()
                            .id("rail-list")
                            .flex_shrink_1()
                            .min_h_0()
                            // Note: the list's own wheel handling would act on its whole box, the shadow room too,
                            // so over the Items card and the view it would scroll along with them, and an occluding
                            // tile would hide it. The wheel cover below scrolls it instead.
                            .overflow_y_hidden()
                            .track_scroll(&self.rail.list)
                            .p(px(SHADOW_ROOM))
                            .m(px(-SHADOW_ROOM))
                            // FundaCAD 1's .scrolls rule: without the bottom overhang the clip ends a gap above the foot.
                            .when(scrolls, |d| d.mb_0())
                            .flex()
                            .flex_col()
                            .gap(px(gap))
                            .children(list)
                            .child(super::value_popup::room::measure_box("rail", super::value_popup::room::Side::Left)),
                    )
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .flex()
                            .flex_col()
                            .gap(px(gap))
                            .children(foot)
                            .child(super::value_popup::room::measure(super::value_popup::room::set_foot)),
                    ),
            )
            .child(div().absolute().inset_0().on_scroll(cx.listener(move |this, e: &ScrollEvent, window, cx| {
                let list = &this.rail.list;
                if !scrolls || e.position.y > list.bounds().bottom() {
                    return;
                }
                let mut at = list.offset();
                let y = (at.y + e.delta.pixel_delta(window.line_height()).y).clamp(-list.max_offset().y, px(0.));
                if y != at.y {
                    at.y = y;
                    list.set_offset(at);
                    cx.notify();
                }
                cx.stop_propagation();
            })))
            .children(flyout)
    }

    /// The open family's tools as FundaCAD 1's rail flyout: a grid of rail tiles filled down then across, each gliding
    /// in after the one before it.
    fn flyout(
        &mut self,
        t: &Theme,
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
        let top_id = top_of(entries, &id).unwrap_or(id.clone());
        self.rail.anchor = Some(top_id.clone());
        let anchor = self.rail.tiles.borrow().iter().find(|(k, _)| *k == top_id).map(|(_, b)| b.origin.y);
        let rail = self.rail.rail.get();
        let win_h = window.viewport_size().height / px(1.);
        let rows = model::flyout_rows(family.items.len(), family.rows, win_h);
        let tile = if compact { COMPACT_TILE } else { RAIL_TILE };
        let grid_h = rows as f32 * tile + rows.saturating_sub(1) as f32 * GAP;
        let rail_h = rail.map_or(win_h, |b| b.size.height / px(1.));
        let top = match (anchor, rail) {
            (Some(a), Some(r)) => ((a - r.origin.y) / px(1.)).min(rail_h - grid_h).max(0.),
            _ => 0.,
        };
        self.rail.picks.borrow_mut().clear();
        self.rail.shown.borrow_mut().clear();
        let mut cols: Vec<Vec<AnyElement>> = Vec::new();
        for (i, e) in family.items.iter().enumerate() {
            let el = match e {
                Entry::Tool(tool) => {
                    let (fam, action) = (family.clone(), tool.action.clone());
                    let pick = ElementId::Name(format!("rail-pick:{action}").into());
                    let cover = div().id(pick).absolute().inset_0().cursor_pointer().on_click(cx.listener(
                        move |this, _, window, cx| {
                            if fam.style == Style::Variants {
                                this.rail.chosen.insert(fam.id.clone(), action.clone());
                            }
                            this.rail_act(Act::Run(action.clone()), window, cx);
                        },
                    ));
                    let b =
                        Button { lit: self.armed(&tool.action), muted: self.muted(&tool.action), ..tool_button(tool) };
                    rail::button(t, b, compact)
                        .relative()
                        .child(cover)
                        .child(measure(self.rail.picks.clone(), tool.action.clone()))
                        .into_any_element()
                }
                Entry::Family(f) => self.family_button(t, f, compact, true, cx),
                Entry::Section { .. } => continue,
            };
            let glide = ElementId::Name(format!("rail-fly-in:{id}:{}", e.key()).into());
            if i % rows == 0 {
                cols.push(Vec::new());
            }
            let el = div().relative().child(el).child(measure(self.rail.shown.clone(), e.key().clone()));
            let el = glass_in_after(glide, T_STAGGER * i as u32, el).into_any_element();
            cols.last_mut().expect("pushed above").push(el);
        }
        let grid = div()
            .id(ElementId::Name(format!("rail-flyout:{id}").into()))
            .absolute()
            .left_full()
            .top(px(top))
            .ml(px(6.))
            .flex()
            .items_start()
            .gap(px(14.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(cols.into_iter().map(|c| div().flex().flex_col().items_start().gap(px(GAP)).children(c)));
        Some(grid.into_any_element())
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

/// The category a family kept inside it belongs to.
fn parent_of(entries: &[Entry], id: &str) -> Option<SharedString> {
    entries.iter().find_map(|e| match e {
        Entry::Family(f) if f.items.iter().any(|i| matches!(i, Entry::Family(c) if c.id == id)) => Some(f.id.clone()),
        _ => None,
    })
}

/// The rail tile a family hangs off: its own, or its category's.
fn top_of(entries: &[Entry], id: &str) -> Option<SharedString> {
    entries.iter().find_map(|e| match e {
        Entry::Family(f) if f.id == id || model::find(&f.items, id).is_some() => Some(f.id.clone()),
        _ => None,
    })
}
