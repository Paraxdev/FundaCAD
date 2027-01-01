//! Where the panels stand, in the columns at both sides or over the view, and how a header carries one from place to
//! place.

use std::cell::{Cell, RefCell};

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::super::value_popup::room::{self, Side};
use super::{
    afloat, bare_rail, change, edge, most, now, place, rail, save, scaled, shown, width, zoom, Area, Edge, Layout,
    Part, Place, RailAt, CONTROLS_ROOM, LEAST_H, LIVE, WINDOW_W,
};
use crate::i18n;
use crate::overlay::{MenuItem, MenuRow};
use crate::theme::{Theme, FLOAT_GAP, FLOAT_RADIUS, FS_SMALL, RAIL_TILE, R_PILL, S_1, S_2, S_4};
use crate::ui::{chip, compact, text, tokens::RAIL_BAR, tooltip};

/// How far a press on a header goes before it carries the panel.
const START: f32 = 4.;
/// Let go this near a side of the view, a panel docks there. Over the panels docked there it always does.
const ZONE: f32 = 96.;
/// The height of a floating panel that fills whatever it is given, and of one not drawn yet.
const FLOAT_H: f32 = 420.;
const FLOAT_TOP: f32 = 64.;
const FLOAT_STEP: f32 = 52.;
/// The view cube beside the view controls.
const CUBE_ROOM: f32 = 120.;

/// The panels on screen in this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::shell) struct Shown([bool; 7]);

impl Shown {
    pub(super) const REST: Shown = Shown([true, true, false, false, false, false, false]);

    pub(in crate::shell) fn new(parts: impl IntoIterator<Item = (Part, bool)>) -> Self {
        let mut shown = [false; 7];
        parts.into_iter().for_each(|(p, on)| shown[p as usize] = on);
        Self(shown)
    }

    pub(super) fn has(self, part: Part) -> bool {
        self.0[part as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Panel(Part),
    Rail,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Drop {
    Dock(Place, usize),
    Float(f32, f32),
    Rail(RailAt),
}

#[derive(Clone, Copy)]
struct Move {
    what: What,
    from: Point<Pixels>,
    /// From the panel's top left corner to the press.
    grab: Point<Pixels>,
    height: f32,
    to: Option<Drop>,
}

thread_local! {
    /// The stage in the window, and the panels and their headers as last laid out.
    static STAGE: Cell<Bounds<Pixels>> = Cell::default();
    static CARDS: Cell<[Bounds<Pixels>; 7]> = Cell::default();
    static HEADS: Cell<[Bounds<Pixels>; 7]> = Cell::default();
    static MOVE: Cell<Option<Move>> = const { Cell::new(None) };
    /// The floating panel pressed last stands over the others.
    static RAISED: RefCell<Vec<Part>> = const { RefCell::new(Vec::new()) };
}

fn note(cell: &'static std::thread::LocalKey<Cell<[Bounds<Pixels>; 7]>>, part: Part) -> Canvas<()> {
    let record = move |b: Bounds<Pixels>, window: &mut Window, _: &mut App| {
        let (mut all, b) = (cell.get(), window.from_area(b));
        if std::mem::replace(&mut all[part as usize], b) != b {
            cell.set(all);
            window.on_next_frame(|window, _| window.refresh());
        }
    };
    canvas(record, |_, _, _, _| {}).absolute().top_0().left_0().size_full()
}

/// A cover over the stage that tells where it lies.
pub(in crate::shell) fn measure_stage() -> Canvas<()> {
    let record = |b: Bounds<Pixels>, window: &mut Window, _: &mut App| {
        if STAGE.replace(b) != b {
            window.on_next_frame(|window, _| window.refresh());
        }
    };
    canvas(record, |_, _, _, _| {}).absolute().top_0().left_0().size_full()
}

/// How wide and how high the stage is.
pub(super) fn stage() -> (f32, f32) {
    let s = STAGE.get().size;
    match s.width > Pixels::ZERO {
        true => (s.width.as_f32(), s.height.as_f32()),
        false => (WINDOW_W.get(), 2. * FLOAT_H),
    }
}

/// From where to where in the stage its floating panels reach into the lowest `high` of it.
pub(in crate::shell) fn floating_low(high: Pixels) -> Vec<(f32, f32)> {
    let s = STAGE.get();
    let low = room::floats().into_iter().filter(|b| b.bottom() > s.bottom() - high);
    low.map(|b| ((b.left() - s.left()).as_f32(), (b.right() - s.left()).as_f32())).collect()
}

/// The other panels shown in the column at `side`.
fn others(side: Place, part: Part) -> Vec<Part> {
    now().at_side(side, |p| p.seat() != part.seat() && shown(p))
}

/// What the other panels docked at `side` take, with the gap after them.
fn taken(side: Place, part: Part) -> f32 {
    let w = others(side, part).into_iter().map(super::taken).fold(0., f32::max);
    if w > 0. {
        w + FLOAT_GAP
    } else {
        0.
    }
}

/// Where the free part of the stage begins and ends for a floating `part`, between the docked panels, the rail and the
/// view controls.
fn free(part: Part) -> (f32, f32) {
    let beside = |on: RailAt| if rail() == on { bare_rail() } else { 0. };
    // The rail keeps a gap to the empty column.
    let left = taken(Place::Left, part).max(if rail() == RailAt::Left { FLOAT_GAP } else { 0. });
    let right = taken(Place::Right, part) + beside(RailAt::Right) + CONTROLS_ROOM;
    (FLOAT_GAP + left + beside(RailAt::Left), stage().0 - FLOAT_GAP - right)
}

/// `at` held in the stage for a floating `part` this large, in its free part as long as it fits there.
fn held(part: Part, at: (f32, f32), w: f32, h: f32) -> (f32, f32) {
    let (stage_w, stage_h) = stage();
    let (left, right) = free(part);
    let (left, right) = if right - left >= w { (left, right) } else { (FLOAT_GAP, stage_w - FLOAT_GAP) };
    let bottom = stage_h - FLOAT_GAP - h;
    (at.0.min(right - w).max(left).round(), at.1.min(bottom).max(FLOAT_GAP).round())
}

/// A floating panel's corner and size in the stage, the height None for one as tall as what it holds.
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: Option<f32>,
    most_h: f32,
}

/// The height somebody gave a floating panel, or one that has none of its own, in the pixels of the panels.
fn height(part: Part) -> Option<f32> {
    let most = ((stage().1 - 2. * FLOAT_GAP) / zoom(Area::Panels)).max(LEAST_H);
    now().spot(part).height.or(part.fills().then_some(FLOAT_H)).map(|h| h.min(most))
}

/// Where a panel floats that never did: near the side it came from, under the prompts at the top, and with its header
/// clear of the others.
fn first_at(part: Part, w: f32, stage_w: f32) -> (f32, f32) {
    let x = match part.home() {
        Some(Place::Left) => 0.,
        Some(_) => free(part).1 - w - CUBE_ROOM,
        None => (stage_w - w) / 2.,
    };
    let below = match part {
        Part::Render | Part::Stress => 1.,
        Part::Plugins => 2.,
        _ => 0.,
    };
    (x, FLOAT_TOP + below * FLOAT_STEP)
}

fn rect(part: Part) -> Rect {
    let (stage_w, stage_h) = stage();
    let z = zoom(Area::Panels);
    let (w, h) = (width(part) * z, height(part).map(|h| h * z));
    let tall = h.unwrap_or(match CARDS.get()[part as usize].size.height.as_f32() {
        0. => FLOAT_H,
        seen => seen,
    });
    let (x, y) = held(part, now().spot(part).at.unwrap_or_else(|| first_at(part, w, stage_w)), w, tall);
    Rect { x, y, w, h, most_h: (stage_h - 2. * FLOAT_GAP).max(LEAST_H) }
}

/// The frame inside a floating panel's box or a column, which grows with a height somebody gave it.
pub(crate) fn fitted<E: Styled>(part: Part, el: E) -> E {
    let el = el.min_h_0();
    match place(part) == Some(Place::Float) && height(part).is_some() {
        true => el.flex_1(),
        false => el,
    }
}

/// The box around the card of `part`, which gives way in a column and grows with a floating panel.
pub(crate) fn frame(part: Part, card: Div) -> Div {
    fitted(part, card.relative().flex_shrink_1().flex().flex_col())
}

fn take(panels: &mut Vec<(Part, AnyElement)>, at: Place) -> Vec<(Part, AnyElement)> {
    let (mut here, rest): (Vec<_>, Vec<_>) = panels.drain(..).partition(|(p, _)| place(*p) == Some(at));
    *panels = rest;
    let l = now();
    here.sort_by_key(|(p, _)| l.rank(*p));
    here
}

/// The panels docked at `side`, taken from `panels`, with `more` under them. None with nothing to show.
pub(in crate::shell) fn column(
    side: Place,
    panels: &mut Vec<(Part, AnyElement)>,
    more: Vec<AnyElement>,
    cx: &App,
) -> Option<Div> {
    let here = take(panels, side);
    let (n, first) = (here.len(), here.first().map(|(p, _)| *p));
    if n == 0 && more.is_empty() {
        return None;
    }
    let full = here.iter().any(|(p, _)| p.fills()) || first.is_none();
    let z = zoom(Area::Panels);
    // Each keeps to its share of the height, what one leaves goes to the one that fills.
    let share = ((stage().1 - FLOAT_GAP) / n.max(1) as f32 - FLOAT_GAP) / z;
    let cells = here.into_iter().map(|(p, el)| {
        let name = format!("docked-{}", p.key());
        let cell = div().debug_selector(move || name).relative().flex().flex_col().min_h_0();
        let cell = match (p.fills(), n) {
            (true, _) => cell.flex_1(),
            (false, 1) => cell,
            (false, _) => cell.flex_none().max_h(px(share)),
        };
        cell.child(el).child(note(&CARDS, p))
    });
    let edge = first.map(|p| {
        let at = if side == Place::Left { Edge::Right } else { Edge::Left };
        edge(p, at, width(p), most(p), cx)
    });
    let cells = div().min_h_0().flex().flex_col().gap(px(FLOAT_GAP / z)).children(cells).children(more);
    let cells = scaled(Area::Panels, cells.when(full, |d| d.flex_1()));
    let column = div().relative().max_h_full().flex().flex_col().when(full, |d| d.h_full());
    Some(column.child(cells).children(edge))
}

fn float_key(part: Part) -> &'static str {
    match part {
        Part::Items => "float-items",
        Part::History => "float-history",
        Part::Sketch => "float-sketch",
        Part::Render => "float-render",
        Part::Parameters => "float-parameters",
        Part::Stress => "float-stress",
        Part::Plugins => "float-plugins",
    }
}

/// The floating panels among `panels`, the one pressed last on top.
pub(in crate::shell) fn floats(panels: &mut Vec<(Part, AnyElement)>, cx: &App) -> Vec<AnyElement> {
    let mut here = take(panels, Place::Float);
    RAISED.with_borrow(|r| here.sort_by_key(|(p, _)| r.iter().position(|q| q == p).map_or(0, |i| i + 1)));
    for part in Part::ALL {
        if here.iter().all(|(p, _)| *p != part) {
            room::set_box(float_key(part), Side::Left, None);
        }
    }
    here.into_iter().map(|(part, el)| float(part, el, cx)).collect()
}

fn float(part: Part, el: AnyElement, cx: &App) -> AnyElement {
    let Rect { x, y, w, h, most_h } = rect(part);
    let key = float_key(part);
    let measure = move |b: Bounds<Pixels>, window: &mut Window, _: &mut App| {
        let side = if b.center().x < STAGE.get().center().x { Side::Left } else { Side::Right };
        if room::set_box(key, side, Some(b)) {
            window.on_next_frame(|window, _| window.refresh());
        }
    };
    let edges = [Edge::Left, Edge::Right, Edge::Bottom, Edge::Corner];
    let edges = edges.map(|e| edge(part, e, width(part), most(part), cx));
    div()
        .id(key)
        .debug_selector(move || key.into())
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(w))
        .max_h(px(most_h))
        .when_some(h, |d, h| d.h(px(h)))
        .flex()
        .flex_col()
        .capture_any_mouse_down(move |_, window, _| {
            RAISED.with_borrow_mut(|r| {
                r.retain(|p| *p != part);
                r.push(part);
            });
            window.refresh();
        })
        .child(scaled(Area::Panels, fitted(part, div()).flex().flex_col().child(el)))
        .child(canvas(measure, |_, _, _, _| {}).absolute().top_0().left_0().size_full())
        .child(note(&CARDS, part))
        .children(edges)
        .into_any_element()
}

/// The top left corner a floating `part` has now, and its height in the pixels of the panels.
pub(super) fn floating(part: Part) -> ((f32, f32), f32) {
    let r = rect(part);
    ((r.x, r.y), CARDS.get()[part as usize].size.height.as_f32() / zoom(Area::Panels))
}

fn carry(what: What, ev: &MouseDownEvent, window: &Window) {
    let from = window.from_area_at(ev.position);
    let (origin, height) = match what {
        What::Panel(p) if place(p).is_some() => {
            let b = CARDS.get()[p as usize];
            (b.origin, b.size.height.as_f32())
        }
        What::Panel(p) => {
            let pad = px(S_4 * zoom(Area::Panels));
            (HEADS.get()[p as usize].origin - point(pad, pad), FLOAT_H)
        }
        What::Rail => (from, 0.),
    };
    MOVE.set(Some(Move { what, from, grab: from - origin, height, to: None }));
}

fn carried(what: What) -> bool {
    MOVE.get().is_some_and(|m| m.what == what && m.to.is_some())
}

/// Makes `head` carry its panel, and gives it the menu with the same moves.
pub(crate) fn handle(part: Part, head: Div) -> AnyElement {
    if compact::on() {
        return head.into_any_element();
    }
    let name = format!("panel-head-{}", part.key());
    head.id(SharedString::from(name.clone()))
        .debug_selector(move || name)
        .relative()
        .cursor(if carried(What::Panel(part)) { CursorStyle::ClosedHand } else { CursorStyle::OpenHand })
        .child(note(&HEADS, part))
        .child(super::super::tool_float::touch_drag())
        .on_mouse_down(MouseButton::Left, move |ev, window, _| {
            carry(What::Panel(part), ev, window);
            window.refresh();
        })
        .on_mouse_down(MouseButton::Right, move |ev, window, cx| {
            cx.stop_propagation();
            crate::overlay::open_menu(window, cx, ev.position, panel_rows(part));
        })
        .into_any_element()
}

/// The spot of the tool rail that carries it, a line that shows under the pointer.
pub(in crate::shell) fn rail_grip(t: &Theme, tile: f32, cx: &App) -> AnyElement {
    if compact::on() {
        return div().into_any_element();
    }
    let flat = rail() == RailAt::Top;
    let held = carried(What::Rail);
    let line = div()
        .rounded(px(R_PILL))
        .bg(if held { t.accent_hot } else { t.text_mute })
        .map(|d| if flat { d.w(px(S_1)).h(px(tile / 2.)) } else { d.h(px(S_1)).w(px(tile / 2.)) })
        .when(!held && !crate::ui::for_fingers(cx), |d| d.invisible().group_hover("rail-grip", |s| s.visible()));
    let grip = div()
        .id("rail-grip")
        .debug_selector(|| "rail-grip".into())
        .group("rail-grip")
        .absolute()
        .map(|d| match flat {
            true => d.top_0().h(px(tile)).left(px(-S_1)).right(px(-S_1)),
            false => d.left_0().w(px(tile)).top(px(-S_1)).bottom(px(-S_1)),
        })
        .flex()
        .items_center()
        .justify_center()
        .occlude()
        .cursor(if held { CursorStyle::ClosedHand } else { CursorStyle::OpenHand })
        .tooltip(tooltip::text(i18n::t("layout.rail.tip")))
        .child(line)
        .child(super::super::tool_float::touch_drag())
        .on_mouse_down(MouseButton::Left, |ev, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
            carry(What::Rail, ev, window);
        })
        .on_mouse_down(MouseButton::Right, |ev, window, cx| {
            cx.stop_propagation();
            crate::overlay::open_menu(window, cx, ev.position, rail_rows());
        });
    grip.into_any_element()
}

fn row(label: &str, on: bool, run: impl Fn(&mut Layout) + 'static) -> MenuRow {
    let mut item = MenuItem::call(i18n::t(label), move |window, _| {
        change(&run);
        window.refresh();
    });
    item.checked = Some(on);
    MenuRow::Item(item)
}

/// The moves of `part`, for the menu of its header and the View menu.
fn panel_rows(part: Part) -> Vec<MenuRow> {
    let at = place(part);
    let [left, right] = [Place::Left, Place::Right].map(|side| others(side, part).len());
    let mut rows = vec![
        row("layout.to.left", at == Some(Place::Left), move |l| l.dock(part, Place::Left, left)),
        row("layout.to.right", at == Some(Place::Right), move |l| l.dock(part, Place::Right, right)),
        row("layout.to.float", at == Some(Place::Float), move |l| {
            let at = l.spot(part).at;
            l.float(part, at);
        }),
        MenuRow::Separator,
    ];
    let moved = now().spot(part).place.is_some() || now().spot(part).order.is_some();
    let home = MenuItem::call(i18n::t("layout.to.default"), move |window, _| {
        change(|l| l.send_home(part));
        window.refresh();
    });
    rows.push(MenuRow::Item(home.disabled(!moved)));
    rows
}

fn rail_rows() -> Vec<MenuRow> {
    let labels = ["layout.to.left", "layout.to.right", "layout.to.top"];
    RailAt::ALL.iter().zip(labels).map(|(&(at, _), label)| row(label, rail() == at, move |l| l.rail = at)).collect()
}

/// The moves of everything on screen, one submenu each. A phone has its own layout.
pub(super) fn view_rows() -> Vec<MenuRow> {
    if compact::on() {
        return vec![];
    }
    let moved = |p: &Part| shown(*p) || p.home().is_some() && *p != Part::Render && p.seat() == *p;
    let submenu = |label: String, rows| MenuRow::Submenu { label: label.into(), rows };
    let panels = Part::ALL.into_iter().filter(moved).map(|p| submenu(p.name(), panel_rows(p)));
    let rail = submenu(i18n::t("layout.rail"), rail_rows());
    std::iter::once(MenuRow::Separator).chain(panels).chain([rail]).collect()
}

fn land(m: &Move, at: Point<Pixels>) -> Drop {
    let (stage_w, _) = stage();
    let at = at - STAGE.get().origin;
    let (x, y) = (at.x.as_f32(), at.y.as_f32());
    let part = match m.what {
        What::Rail if y < ZONE => return Drop::Rail(RailAt::Top),
        What::Rail => return Drop::Rail(if x < stage_w / 2. { RailAt::Left } else { RailAt::Right }),
        What::Panel(p) => p,
    };
    let zone = |side: Place| match part {
        Part::Render => ZONE,
        _ => (FLOAT_GAP + taken(side, part)).clamp(ZONE, (stage_w / 3.).max(ZONE)),
    };
    let side = match x {
        x if x < zone(Place::Left) => Place::Left,
        x if x > stage_w - zone(Place::Right) => Place::Right,
        _ => {
            let to = (x - m.grab.x.as_f32(), y - m.grab.y.as_f32());
            let (x, y) = held(part, to, width_afloat(part), m.height.min(stage().1 - 2. * FLOAT_GAP));
            return Drop::Float(x, y);
        }
    };
    let middle = |p: &Part| (CARDS.get()[*p as usize].center().y - STAGE.get().origin.y).as_f32();
    Drop::Dock(side, others(side, part).iter().filter(|p| middle(p) < y).count())
}

/// What `part` would take over the view.
fn width_afloat(part: Part) -> f32 {
    let w = now().spots[part as usize].width.unwrap_or(part.default_width());
    w.min(afloat()) * zoom(Area::Panels)
}

/// Where what is being carried would land, over the whole stage.
pub(in crate::shell) fn ghost(t: &Theme) -> Option<AnyElement> {
    let m = MOVE.get()?;
    let (stage_w, stage_h) = stage();
    let tall = stage_h - 2. * FLOAT_GAP;
    let at_side = |side: Place, x: f32, w: f32| if side == Place::Left { x } else { stage_w - x - w };
    let (x, y, w, h, label) = match (m.what, m.to?) {
        // It follows the pointer itself.
        (What::Panel(p), Drop::Float(..)) if place(p) == Some(Place::Float) => return None,
        (What::Panel(p), Drop::Float(x, y)) => (x, y, width_afloat(p), m.height.min(tall), "layout.to.float"),
        (What::Panel(p), Drop::Dock(side, i)) => {
            let beside = if p == Part::Render { vec![] } else { others(side, p) };
            let w = beside.iter().copied().chain([p]).map(super::taken).fold(0., f32::max);
            let h = (tall + FLOAT_GAP) / (beside.len() + 1) as f32 - FLOAT_GAP;
            let y = FLOAT_GAP + i as f32 * (h + FLOAT_GAP);
            let label = if side == Place::Left { "layout.to.left" } else { "layout.to.right" };
            (at_side(side, FLOAT_GAP, w), y, w, h, label)
        }
        (_, Drop::Rail(RailAt::Top)) => {
            let h = RAIL_BAR * zoom(Area::Rail) - FLOAT_GAP;
            (FLOAT_GAP, FLOAT_GAP, stage_w - 2. * FLOAT_GAP, h, "layout.to.top")
        }
        (_, Drop::Rail(at)) => {
            let (side, label) = match at {
                RailAt::Right => (Place::Right, "layout.to.right"),
                _ => (Place::Left, "layout.to.left"),
            };
            let docked = now().at_side(side, shown).into_iter().map(|p| super::taken(p) + FLOAT_GAP);
            let (x, w) = (FLOAT_GAP + docked.fold(0., f32::max), RAIL_TILE * zoom(Area::Rail));
            (at_side(side, x, w), FLOAT_GAP, w, tall, label)
        }
        (What::Rail, _) => return None,
    };
    let words = chip(t)
        .px(px(S_2))
        .py(px(S_1))
        .whitespace_nowrap()
        .child(text(t, FS_SMALL).text_color(t.text).child(i18n::t(label)));
    let ghost = div()
        .debug_selector(|| "layout-ghost".into())
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(w))
        .h(px(h))
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .border_color(t.accent)
        .bg(t.accent_wash)
        .rounded(px(FLOAT_RADIUS))
        .squircle()
        .child(words);
    Some(ghost.into_any_element())
}

pub(super) fn cancel() -> bool {
    MOVE.take().is_some_and(|m| m.to.is_some())
}

fn put_down() -> bool {
    LIVE.set(None);
    let Some((what, to)) = MOVE.take().and_then(|m| Some((m.what, m.to?))) else { return false };
    let mut l = now();
    match (what, to) {
        (What::Panel(p), Drop::Dock(side, i)) => l.dock(p, side, i),
        (What::Panel(p), Drop::Float(x, y)) => l.float(p, Some((x, y))),
        (What::Rail, Drop::Rail(at)) => l.rail = at,
        _ => return false,
    }
    save(l);
    true
}

/// Follows a header or the rail's grip carried anywhere in the window.
pub(super) fn follow(window: &mut Window) {
    if MOVE.get().is_some_and(|m| m.to.is_some()) {
        window.set_window_cursor_style(CursorStyle::ClosedHand);
    }
    window.on_mouse_event(|e: &MouseMoveEvent, phase, window, cx| {
        let Some(mut m) = MOVE.get().filter(|_| phase == DispatchPhase::Capture) else { return };
        if e.pressed_button != Some(MouseButton::Left) {
            // Let go outside the window, past the side it was carried to.
            put_down();
            return window.refresh();
        }
        let by = e.position - m.from;
        if m.to.is_none() && by.x.as_f32().hypot(by.y.as_f32()) < START {
            return;
        }
        // Read from where everything stood before the panel followed the pointer.
        LIVE.set(None);
        let to = land(&m, e.position);
        if let (What::Panel(p), Drop::Float(x, y)) = (m.what, to) {
            if place(p) == Some(Place::Float) {
                let mut l = now();
                l.float(p, Some((x, y)));
                LIVE.set(Some(l));
            }
        }
        m.to = Some(to);
        MOVE.set(Some(m));
        cx.stop_propagation();
        window.refresh();
    });
    window.on_mouse_event(|e: &MouseUpEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture && e.button == MouseButton::Left && MOVE.get().is_some() && put_down() {
            cx.stop_propagation();
            window.refresh();
        }
    });
}

#[cfg(test)]
#[path = "host_tests.rs"]
mod tests;
