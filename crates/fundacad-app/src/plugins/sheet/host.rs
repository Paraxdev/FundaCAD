//! The open sheet, drawn over the whole stage: it pans and zooms the page and tells the plugin what is pressed and
//! dragged on it.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::*;
use serde_json::{json, Value};

use super::super::logic::{Event, UiEvent};
use super::super::running::{self, Running};
use super::super::ui_tree::{Kind, Node};
use super::super::{manifest, ready};
use super::paint::{self, Colors, Place};
use super::Sheet;
use crate::theme::{ActiveTheme as _, FLOAT_GAP, S_2};
use crate::ui::tokens::R_LG;
use crate::ui::{Button, Control as _, Variant};
use crate::viewport::motion::{pinch_log, zoom_log, WHEEL_LINE_PX};
use crate::viewport::placing::Carried;
use crate::viewport::Viewport;

const CONTEXT: &str = "PluginSheet";
/// Pixels the pointer goes before a press on an area is a drag.
const DRAG_AFTER: f32 = 3.0;
const MARGIN: f32 = 24.0;
/// Pixels to a millimetre at most, near enough to read a hairline.
const MOST_ZOOM: f32 = 60.0;
/// The part of the fitted zoom the page shrinks to at least.
const LEAST_OF_FIT: f32 = 0.25;

/// Pixels from the pointer within which the plugin may take a point for the one that was meant.
const REACH: f32 = 9.0;
const FINGER_REACH: f32 = 22.0;
/// The pointer's way is told at most this often.
const TRACK_EVERY: Duration = Duration::from_millis(16);

actions!(plugin_sheet, [Escape, Delete]);

/// The sheet on screen: the plugin's id and the surface its page is rendered for.
#[derive(Default)]
pub struct OpenSheet(pub Option<(String, String)>);

impl Global for OpenSheet {}

/// Whether a page covers the model. False too for a sheet whose plugin stopped or whose page is refused.
pub fn is_open(cx: &App) -> bool {
    shown(cx).is_some()
}

/// What a plugin asked with sheet.open or sheet.close. A tool or sketch that is still open refuses the page.
pub fn asked(id: &str, surface: (String, bool), cx: &mut App) {
    if let Some(v) = running::viewport(cx).filter(|_| surface.1) {
        if let Err(why) = v.update(cx, |v, cx| v.leave_model(cx)) {
            v.update(cx, |v, cx| v.say(why, cx));
            let id = id.to_owned();
            return cx.defer(move |cx| running::tell_closed(&id, surface.0, cx));
        }
    }
    let open = &mut cx.default_global::<OpenSheet>().0;
    let was = open.take();
    *open = running::next_panel(was.clone(), id, surface);
    if let Some((of, gone)) = running::displaced(was, open.as_ref()) {
        cx.defer(move |cx| running::tell_closed(&of, gone, cx));
    }
    cx.refresh_windows();
}

/// Forgets the sheet of a plugin that stops.
pub fn drop_of(id: &str, cx: &mut App) {
    let open = &mut cx.default_global::<OpenSheet>().0;
    *open = open.take().filter(|(o, _)| !manifest::same_id(o, id));
}

/// Takes the sheet off the screen and tells its plugin.
pub fn dismiss(cx: &mut App) {
    let Some((id, surface)) = cx.default_global::<OpenSheet>().0.take() else { return };
    running::tell_closed(&id, surface, cx);
    cx.refresh_windows();
}

fn tell(r: &Rc<Running>, surface: &str, action: &str, value: Value, cx: &mut App) {
    let e = UiEvent { surface: surface.into(), node: String::new(), action: action.into(), value: value.to_string() };
    running::send(r, Event::Ui(e), cx);
    cx.refresh_windows();
}

/// The plugin, surface and page on screen, None while none is open or its plugin renders none.
fn shown(cx: &App) -> Option<(Rc<Running>, String, Rc<Node>)> {
    let (id, surface) = cx.try_global::<OpenSheet>()?.0.clone()?;
    let r = running::running(cx, &id).filter(|r| !r.stopped() && ready(cx, running::interned(r.id.clone())))?;
    let tree = r.tree(&surface).filter(|n| page_of(n).is_some())?;
    Some((r, surface, tree))
}

fn page_of(n: &Node) -> Option<&Sheet> {
    match &n.kind {
        Kind::Sheet(s) => Some(s),
        _ => None,
    }
}

/// Where the person looks: pixels to a millimetre and the page's corner from the middle of the stage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub zoom: f32,
    pub from: [f32; 2],
}

impl Look {
    /// The whole page in the part of `stage` that `clear` leaves free at its edges.
    pub fn fit(page: [f32; 2], stage: [f32; 2], clear: Edges<f32>) -> Look {
        let room = [(stage[0] - clear.left - clear.right).max(40.), (stage[1] - clear.top - clear.bottom).max(40.)];
        let zoom = (room[0] / page[0]).min(room[1] / page[1]).min(MOST_ZOOM);
        let from = [clear.left - clear.right - page[0] * zoom, clear.top - clear.bottom - page[1] * zoom];
        Look { zoom, from: from.map(|v| v / 2.) }
    }

    pub fn panned(self, by: [f32; 2]) -> Look {
        Look { from: [self.from[0] + by[0], self.from[1] + by[1]], ..self }
    }

    /// Scaled by e^`log` about `at`, a point from the middle of the stage.
    pub fn zoomed(self, log: f32, at: [f32; 2], least: f32) -> Look {
        let zoom = (self.zoom * log.exp()).clamp(least.min(MOST_ZOOM), MOST_ZOOM);
        let f = zoom / self.zoom;
        Look { zoom, from: [at[0] + (self.from[0] - at[0]) * f, at[1] + (self.from[1] - at[1]) * f] }
    }

    /// Held so that a corner of the page never leaves the stage.
    pub fn held(self, page: [f32; 2], stage: [f32; 2]) -> Look {
        let keep = |k: usize| {
            let (half, side) = (stage[k] / 2., page[k] * self.zoom);
            let edge = MARGIN.min(half);
            self.from[k].clamp(edge - half - side, half - edge)
        };
        Look { from: [keep(0), keep(1)], ..self }
    }

    pub fn place(self, stage: Bounds<Pixels>) -> Place {
        let c = stage.center();
        Place { zoom: self.zoom, origin: point(c.x + px(self.from[0]), c.y + px(self.from[1])) }
    }
}

enum Held {
    Pan(Point<Pixels>),
    Area { id: String, from: Point<Pixels>, moved: bool },
}

pub struct SheetHost {
    viewport: WeakEntity<Viewport>,
    focus: FocusHandle,
    /// None shows the whole page.
    look: Option<Look>,
    /// The sheet `look` and `over` belong to.
    of: Option<(String, String)>,
    stage: Rc<Cell<Bounds<Pixels>>>,
    bar_h: Rc<Cell<f32>>,
    over: Option<String>,
    held: Option<Held>,
    tracked: Option<Instant>,
    /// The document as the plugin last heard of it: what is open and how often it changed.
    heard: (u64, u64),
    _watch: Subscription,
}

impl SheetHost {
    pub fn new(viewport: &Entity<Viewport>, cx: &mut Context<Self>) -> Self {
        cx.bind_keys([
            KeyBinding::new("escape", Escape, Some(CONTEXT)),
            KeyBinding::new("delete", Delete, Some(CONTEXT)),
            KeyBinding::new("backspace", Delete, Some(CONTEXT)),
        ]);
        let v = viewport.read(cx);
        let heard = (v.opened(), v.changes());
        Self {
            viewport: viewport.downgrade(),
            focus: cx.focus_handle(),
            look: None,
            of: None,
            stage: Rc::default(),
            bar_h: Rc::default(),
            over: None,
            held: None,
            tracked: None,
            heard,
            _watch: cx.observe(viewport, |this, _, cx| this.follow(cx)),
        }
    }

    /// What works on the model and another document, which has other drawings, close the sheet. An edit is told to the
    /// plugin.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let Some(v) = self.viewport.upgrade() else { return };
        let (now, working) = {
            let v = v.read(cx);
            ((v.opened(), v.changes()), v.doc().is_none() || v.uses_model())
        };
        let was = std::mem::replace(&mut self.heard, now);
        let Some((id, _)) = cx.try_global::<OpenSheet>().and_then(|o| o.0.clone()) else { return };
        if working || was.0 != now.0 {
            return cx.defer(dismiss);
        }
        if was != now {
            cx.defer(move |cx| {
                if let Some(r) = running::running(cx, &id) {
                    running::send(&r, Event::DocumentChanged, cx);
                    cx.refresh_windows();
                }
            });
        }
    }

    fn sizes(&self, page: &Sheet) -> ([f32; 2], [f32; 2]) {
        let s = self.stage.get().size;
        ([page.width, page.height], [s.width.as_f32(), s.height.as_f32()])
    }

    /// What the buttons and the panel take off the stage, and the margin beside them.
    fn clear(&self, cx: &App) -> Edges<f32> {
        let compact = crate::ui::compact::on();
        let margin = if compact { FLOAT_GAP } else { MARGIN };
        let (right, bottom) = match (running::panel_shown(cx), compact) {
            (false, _) => (0., 0.),
            (true, true) => crate::shell::sheets::stand_clear(),
            (true, false) => {
                let z = crate::shell::layout::zoom(crate::shell::layout::Area::Panels);
                let width = running::panel_place(self.stage.get().size.width.as_f32() / z, true).2;
                ((width + 2. * FLOAT_GAP) * z, 0.)
            }
        };
        Edges {
            top: FLOAT_GAP + self.bar_h.get() + FLOAT_GAP,
            right: right + margin,
            bottom: bottom + margin,
            left: margin,
        }
    }

    fn fitted(&self, page: &Sheet, cx: &App) -> Look {
        let (p, stage) = self.sizes(page);
        Look::fit(p, stage, self.clear(cx))
    }

    /// A part dragged off the panel is on its way to the model, so the page makes room.
    fn part_over(&self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let (stage, clear) = (self.stage.get(), self.clear(cx));
        let end = stage.bottom_right() - point(px(clear.right), px(clear.bottom));
        if stage.contains(&at) && at.x < end.x && at.y < end.y {
            cx.defer(dismiss);
        }
    }

    fn looking(&self, page: &Sheet, cx: &App) -> Look {
        self.look.unwrap_or_else(|| self.fitted(page, cx))
    }

    fn at(&self, p: Point<Pixels>, page: &Sheet, cx: &App) -> [f32; 2] {
        self.looking(page, cx).place(self.stage.get()).off(p)
    }

    /// REACH in millimetres of the page.
    fn reach(&self, page: &Sheet, cx: &App) -> f32 {
        let px = if crate::ui::compact::on() { FINGER_REACH } else { REACH };
        px / self.looking(page, cx).zoom
    }

    fn track(&mut self, to: Point<Pixels>, cx: &mut Context<Self>) {
        if self.tracked.is_some_and(|t| t.elapsed() < TRACK_EVERY) {
            return;
        }
        let Some((r, surface, tree)) = shown(cx) else { return };
        let Some(page) = page_of(&tree).filter(|p| p.track) else { return };
        self.tracked = Some(Instant::now());
        let value = json!({"at": self.at(to, page, cx), "reach": self.reach(page, cx)});
        cx.defer(move |cx| tell(&r, &surface, "move", value, cx));
    }

    fn pan(&mut self, by: Point<Pixels>, cx: &mut Context<Self>) {
        let Some((.., tree)) = shown(cx) else { return };
        let Some(page) = page_of(&tree) else { return };
        let (p, stage) = self.sizes(page);
        self.look = Some(self.looking(page, cx).panned([by.x.as_f32(), by.y.as_f32()]).held(p, stage));
        cx.notify();
    }

    fn zoom(&mut self, log: f32, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some((.., tree)) = shown(cx) else { return };
        let Some(page) = page_of(&tree) else { return };
        let (p, stage) = self.sizes(page);
        let from = at - self.stage.get().center();
        let least = self.fitted(page, cx).zoom * LEAST_OF_FIT;
        let look = self.looking(page, cx).zoomed(log, [from.x.as_f32(), from.y.as_f32()], least);
        self.look = Some(look.held(p, stage));
        cx.notify();
    }

    fn scrolled(&mut self, e: &ScrollEvent, cx: &mut Context<Self>) {
        let fingers = e.source == ScrollSource::Touch;
        let nav = crate::prefs::navigation::current();
        if fingers || nav.touchpad(matches!(e.delta, ScrollDelta::Pixels(_)), e.modifiers.control) {
            return self.pan(e.delta.pixel_delta(px(20.)), cx);
        }
        self.zoom(zoom_log(e.delta.pixel_delta(px(WHEEL_LINE_PX)).y.as_f32()), e.position, cx);
    }

    fn pressed(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        cx.stop_propagation();
        if e.button != MouseButton::Left {
            self.held = Some(Held::Pan(e.position));
            return cx.notify();
        }
        let Some((r, surface, tree)) = shown(cx) else { return };
        let Some(page) = page_of(&tree) else { return };
        let at = self.at(e.position, page, cx);
        let area = page.area_at(at).map(str::to_owned);
        self.held = Some(match &area {
            Some(id) => Held::Area { id: id.clone(), from: e.position, moved: false },
            None => Held::Pan(e.position),
        });
        let value = json!({"area": area, "at": at, "reach": self.reach(page, cx), "clicks": e.click_count});
        cx.defer(move |cx| tell(&r, &surface, "press", value, cx));
        cx.notify();
    }

    fn moved(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) {
        if e.pressed_button.is_none() {
            self.held = None;
        }
        match &mut self.held {
            Some(Held::Pan(last)) => {
                let by = e.position - std::mem::replace(last, e.position);
                self.pan(by, cx);
            }
            Some(Held::Area { from, moved, .. }) => {
                let by = e.position - *from;
                *moved |= by.magnitude() > f64::from(DRAG_AFTER);
                if *moved {
                    self.dragged("drag", e.position, cx);
                }
            }
            None => {
                let over = shown(cx).and_then(|(.., tree)| {
                    let page = page_of(&tree)?;
                    page.area_at(self.at(e.position, page, cx)).map(str::to_owned)
                });
                if over != self.over {
                    self.over = over;
                    cx.notify();
                }
                self.track(e.position, cx);
            }
        }
    }

    fn dragged(&self, action: &'static str, to: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(Held::Area { id, from, .. }) = &self.held else { return };
        let Some((r, surface, tree)) = shown(cx) else { return };
        let Some(page) = page_of(&tree) else { return };
        let (a, b) = (self.at(*from, page, cx), self.at(to, page, cx));
        let value = json!({"area": id, "at": b, "by": [b[0] - a[0], b[1] - a[1]]});
        cx.defer(move |cx| tell(&r, &surface, action, value, cx));
    }

    fn released(&mut self, e: &MouseUpEvent, cx: &mut Context<Self>) {
        if matches!(self.held, Some(Held::Area { moved: true, .. })) {
            self.dragged("drop", e.position, cx);
        }
        if self.held.take().is_some() {
            cx.notify();
        }
    }

    fn key(&mut self, key: &'static str, cx: &mut Context<Self>) {
        if let Some((r, surface, _)) = shown(cx) {
            cx.defer(move |cx| tell(&r, &surface, "key", json!({"key": key}), cx));
        }
    }

    fn bar(&self, cx: &mut Context<Self>) -> Div {
        let back = Button::new("plugin-sheet-back", crate::i18n::t("plugins.sheet.back"))
            .variant(Variant::Secondary)
            .icon("caretLeft")
            .on_click(|_, _, cx| dismiss(cx));
        let fit = cx.listener(|this, _: &ClickEvent, _, cx| {
            this.look = None;
            cx.notify();
        });
        let fit = Button::new("plugin-sheet-fit", crate::i18n::t("plugins.sheet.fit"))
            .variant(Variant::Secondary)
            .icon("view-fit")
            .disabled(self.look.is_none())
            .on_click(fit);
        let height = self.bar_h.clone();
        let measure = canvas(move |b, _, _| height.set(b.size.height.as_f32()), |_, _, _, _| {});
        // The buttons' own fill is a wash, through which a page under them would show.
        let paper = cx.theme().panel;
        let solid = |b: Button| div().rounded(px(R_LG)).squircle().bg(paper).child(b);
        div()
            .absolute()
            .top(px(FLOAT_GAP))
            .left(px(FLOAT_GAP))
            .flex()
            .gap(px(S_2))
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(measure.absolute().size_full())
            .child(solid(back))
            .child(solid(fit))
    }

    /// The page itself, and the claim on a finger that starts on an area, which would pan the page otherwise.
    fn canvas(&self, tree: Rc<Node>, outlines: paint::Outlines, cx: &mut Context<Self>) -> impl IntoElement {
        let host = cx.entity();
        let stage = self.stage.clone();
        canvas(
            move |bounds, window, _| {
                stage.set(bounds);
                window.insert_hitbox(bounds, HitboxBehavior::Normal)
            },
            move |bounds, hit, window, cx| {
                let Some(page) = page_of(&tree) else { return };
                let (place, over) = {
                    let h = host.read(cx);
                    (h.looking(page, cx).place(bounds), h.over.clone())
                };
                let t = cx.theme();
                let colors = Colors { accent: t.accent.into(), hover: t.text_mute.into() };
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    paint::page(page, &outlines, over.as_deref(), place, &colors, window, cx);
                });
                let tree = tree.clone();
                window.on_mouse_event(move |e: &TouchDragEvent, phase, window, _| {
                    let starts = phase == DispatchPhase::Bubble && e.phase == TouchPhase::Started;
                    if starts && hit.is_hovered_at(e.start_position, window) {
                        let at = place.off(e.start_position);
                        if page_of(&tree).is_some_and(|p| p.area_at(at).is_some()) {
                            window.prevent_default();
                        }
                    }
                });
            },
        )
        .absolute()
        .size_full()
    }
}

impl Render for SheetHost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some((r, surface, tree)) = shown(cx) else {
            self.of = None;
            return div().into_any_element();
        };
        let of = Some((r.id.clone(), surface));
        if self.of != of {
            (self.of, self.look, self.over, self.held) = (of, None, None, None);
            window.focus(&self.focus, cx);
        }
        let cursor = match (&self.held, &self.over) {
            (Some(Held::Pan(_)), _) => CursorStyle::ClosedHand,
            (_, Some(_)) => CursorStyle::PointingHand,
            _ => CursorStyle::Arrow,
        };
        let t = cx.theme().clone();
        div()
            .id("plugin-sheet")
            .absolute()
            .size_full()
            .occlude()
            .bg(t.viewport_bg)
            .cursor(cursor)
            .track_focus(&self.focus)
            .key_context(CONTEXT)
            .on_action(cx.listener(|this, _: &Escape, _, cx| this.key("escape", cx)))
            .on_action(cx.listener(|this, _: &Delete, _, cx| this.key("delete", cx)))
            .on_any_mouse_down(cx.listener(|this, e, w, cx| this.pressed(e, w, cx)))
            .on_mouse_move(cx.listener(|this, e, _, cx| this.moved(e, cx)))
            .capture_any_mouse_up(cx.listener(|this, e, _, cx| this.released(e, cx)))
            .on_drag_move(cx.listener(|this, e: &DragMoveEvent<Carried>, _, cx| this.part_over(e.event.position, cx)))
            .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| this.scrolled(e, cx)))
            .on_pinch(cx.listener(|this, e: &PinchEvent, _, cx| this.zoom(pinch_log(e.delta), e.position, cx)))
            .child(self.canvas(tree, r.outlines(), cx))
            .child(self.bar(cx))
            .into_any_element()
    }
}
