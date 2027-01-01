//! The compact shell: the view keeps the window, and one card at a time stands over it as a sheet, at the right of a
//! window held sideways and at the bottom of an upright one. A tool's sheet that would hide what was picked goes to
//! the nearest free side. A bar switches between them, and the running tool's buttons stay at the bottom corner under
//! the thumb.

#[cfg(test)]
#[path = "sheets_tests.rs"]
pub(super) mod tests;

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::regions::Panel;
use super::tool_float::{save_place, saved_place};
use super::tool_place::{choose, Ask, Steady, MODEL_COST};
use super::value_popup::room::{self, Side};
use super::{view_cube, Shell};
use crate::i18n::t as t_;
use crate::motion::{self, Paint};
use crate::theme::{Rgb, Theme, FS_SMALL, R_MD, S_1, S_2, W_MEDIUM, W_SEMIBOLD};
use crate::ui::compact::{self, TARGET};
use crate::ui::{float_group, icon, icon_button, text, Button, Control as _};
use crate::viewport::studio::Workspace;

const GAP: f32 = S_2;
/// The least height a tool's sheet is still of use at, its handle and two rows.
const STRIP: f32 = 3. * TARGET;
const RAIL_W: f32 = crate::theme::RAIL_TILE;
const SHADOW: f32 = 16.;
/// How far a tool's sheet stands below the top of its handle, whose touch area reaches over the card's empty middle.
const LIFT: f32 = 20.;
/// Clear of the wide window's rebuild and prompt lines.
const OVER_READOUTS: f32 = 112.;
/// The bar under an upright view, and the title bar with its hairline.
const BAR: f32 = TARGET + 1.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::shell) enum Sheet {
    Items,
    /// History, or the sketch's options while one is open.
    Side,
    /// What the running tool, the picked light or image and the inspect tools show.
    Tool,
    Render,
}

#[derive(Debug, Default)]
pub(super) struct Sheets {
    pub open: Option<Sheet>,
    /// The cards that opened the Tool sheet by coming up, so one that was closed stays closed.
    came: Vec<Panel>,
    rendering: bool,
    position: Rc<ToolPosition>,
}

/// Keep the actual bounds separate from where the user left the handle. A keyboard or a taller tool may
/// temporarily move the sheet. Portrait and landscape have different free directions.
#[derive(Debug, Default)]
struct ToolPosition {
    bounds: Cell<Option<Bounds<Pixels>>>,
    portrait: Cell<Option<Point<Pixels>>>,
    landscape: Cell<Option<Point<Pixels>>>,
    /// Where it went by itself to leave the picked geometry in sight.
    auto: Cell<Option<Point<Pixels>>>,
    steady: Steady,
    /// Where it stood and how high it might get in this layout, held while the view moves.
    held: Cell<Option<(Layout, Spot)>>,
    loaded: Cell<bool>,
    grab: Cell<Option<Point<Pixels>>>,
    /// The held handle really moved, a plain tap on it leaves the saved place alone.
    moved: Cell<bool>,
}

/// The window's size, whether it is upright or tight and whether a keyboard is up.
type Layout = (f32, f32, bool, bool, bool);
/// The sheet's corner, None at the usual place, and the most height it gets.
type Spot = (Option<Point<Pixels>>, Option<f32>);

const UPRIGHT_PLACE: &str = "tool.sheetPlace.portrait";
const SIDEWAYS_PLACE: &str = "tool.sheetPlace.landscape";

impl ToolPosition {
    fn preferred(&self) -> &Cell<Option<Point<Pixels>>> {
        if compact::now().upright {
            &self.portrait
        } else {
            &self.landscape
        }
    }

    fn load(&self) {
        if !self.loaded.replace(true) {
            self.portrait.set(saved_place(UPRIGHT_PLACE));
            self.landscape.set(saved_place(SIDEWAYS_PLACE));
        }
    }

    fn save(&self) {
        save_place(if compact::now().upright { UPRIGHT_PLACE } else { SIDEWAYS_PLACE }, self.placed());
    }

    fn let_go(&self) {
        if self.grab.take().is_some() && self.moved.take() {
            self.save();
        }
    }

    /// An upright sheet as wide as the window has only the strips over and under `focus`, so it takes one and scrolls.
    /// The inner point is None at the usual place.
    fn strip(&self, focus: &[Bounds<Pixels>]) -> Option<(Option<Point<Pixels>>, f32)> {
        let now = compact::now();
        let (w, width) = (compact::card_w(0.), now.w - now.safe.left - now.safe.right);
        if !now.upright || w + 2. * GAP < width - GAP {
            return None;
        }
        let bottom = stage_h() - actions_h();
        let high = clamp_sheet(Point::default(), 0., w, width, bottom, true, now.tight);
        let y = |y: Pixels| y.as_f32() - now.safe.top - title_h();
        let first = focus.iter().map(|b| y(b.top())).reduce(f32::min)?;
        let last = focus.iter().map(|b| y(b.bottom())).reduce(f32::max)?;
        let (over, under) = (first - GAP - high.y.as_f32(), bottom - GAP - last - GAP);
        if under >= STRIP && (self.auto.get() != Some(high) || over < STRIP) {
            self.auto.set(None);
            return Some((None, under));
        }
        (over >= STRIP).then(|| {
            self.auto.set(Some(high));
            (Some(high), over)
        })
    }

    /// Where the sheet goes by itself, and whether it still waits for the view to come to rest.
    fn choose(&self, focus: &[Bounds<Pixels>], model: Option<Bounds<Pixels>>, clock: Instant) -> (Spot, bool) {
        let now = compact::now();
        let layout = (now.w, now.h, now.upright, now.tight, now.typing);
        let rest = self.steady.rest(focus.iter().copied().chain(model).collect(), clock);
        if let Some((_, spot)) = self.held.get().filter(|(l, _)| !rest && *l == layout) {
            return (spot, true);
        }
        let spot = match self.strip(focus) {
            Some((at, h)) => (at, Some(h)),
            None => (self.dodge(focus, model), None),
        };
        self.held.set(Some((layout, spot)));
        (spot, !rest)
    }

    /// A spot that leaves `focus` in sight, None while the usual one does. `focus` is in window space.
    fn dodge(&self, focus: &[Bounds<Pixels>], model: Option<Bounds<Pixels>>) -> Option<Point<Pixels>> {
        let now = compact::now();
        let panel = size(px(compact::card_w(0.)), self.bounds.get()?.size.height.min(px(stand_h().max(0.))));
        let (width, height) = (now.w - now.safe.left - now.safe.right, stage_h() - actions_h());
        let hold = |x: f32, y: f32| {
            let h = panel.height.as_f32();
            clamp_sheet(point(px(x), px(y)), h, panel.width.as_f32(), width, height, now.upright, now.tight)
        };
        let stage = point(px(now.safe.left), px(now.safe.top + title_h()));
        // An upright sheet takes most of the width, so only what was picked is worth moving it for.
        let model = model.filter(|_| !now.upright).map(|b| (b, MODEL_COST));
        let avoid = focus.iter().map(|b| (*b, 1.)).chain(model);
        let avoid: Vec<_> = avoid.map(|(b, cost)| (Bounds::new(b.origin - stage, b.size), cost)).collect();
        let home = hold(width, if now.upright { height } else { 0. });
        let to = hold(width, height) + point(panel.width, panel.height);
        let at = choose(&Ask { panel, from: hold(0., 0.), to, home, avoid: &avoid, now: self.auto.get() });
        self.auto.set(Some(at));
        (at != home).then_some(at)
    }

    fn placed(&self) -> Option<Point<Pixels>> {
        let now = compact::now();
        let size = self.bounds.get()?.size;
        let width = now.w - now.safe.left - now.safe.right;
        let cap = stand_h().max(0.);
        Some(clamp_sheet(
            self.preferred().get()?,
            size.height.as_f32().min(cap),
            compact::card_w(0.),
            width,
            stage_h() - actions_h(),
            now.upright,
            now.tight,
        ))
    }
}

fn clamp_sheet(
    at: Point<Pixels>,
    h: f32,
    w: f32,
    width: f32,
    height: f32,
    upright: bool,
    tight: bool,
) -> Point<Pixels> {
    let right = (width - w - GAP).max(GAP);
    let bottom = (height - h - GAP).max(GAP);
    let left = if upright || tight { GAP } else { 2. * GAP + RAIL_W };
    let top = if upright && !tight { view_cube::MARGIN + view_cube::size() + GAP } else { GAP };
    point(px(at.x.as_f32().clamp(left.min(right), right)), px(at.y.as_f32().clamp(top.min(bottom), bottom)))
}

/// Lets a phone's sheet squeeze a tool's card, whose rows then scroll inside it. The least is under a card of one row.
pub(super) fn squeezed<E: Styled>(card: E) -> E {
    match compact::on() {
        true => card.flex_initial().min_h(px(2. * TARGET)),
        false => card.flex_none(),
    }
}

/// A handle outside the scroll clip, so the list can still take an ordinary vertical swipe.
fn handle(t: &Theme, position: Rc<ToolPosition>) -> Div {
    let grip = position.clone();
    let listen = canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hit, window, _| {
            let touch = position.clone();
            window.on_mouse_event(move |e: &TouchDragEvent, phase, window, _| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                match e.phase {
                    // Android asks before sending a left drag. A swipe elsewhere belongs to the scroll view.
                    TouchPhase::Started if hit.is_hovered_at(e.start_position, window) => window.prevent_default(),
                    TouchPhase::Cancelled | TouchPhase::Ended => touch.let_go(),
                    _ => {}
                }
            });
            let moved = position.clone();
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                let Some(offset) = moved.grab.get() else { return };
                if e.pressed_button == Some(MouseButton::Left) {
                    let at = e.position - offset;
                    if moved.moved.get() || moved.bounds.get().is_none_or(|b| b.origin != at) {
                        moved.moved.set(true);
                        moved.preferred().set(Some(at));
                        window.refresh();
                    }
                    cx.stop_propagation();
                } else {
                    moved.let_go();
                }
            });
            let up = position.clone();
            window.on_mouse_event(move |e: &MouseUpEvent, phase, _, _| {
                if phase == DispatchPhase::Capture && e.button == MouseButton::Left {
                    up.let_go();
                }
            });
            let exit = position.clone();
            window.on_mouse_event(move |_: &MouseExitEvent, _, _, _| exit.let_go());
        },
    )
    .absolute()
    .size_full();
    let pill = crate::ui::chip(t).w(px(56.)).h(px(16.)).flex().justify_center().items_center();
    let thumb = div()
        .id("tool-sheet-handle")
        .debug_selector(|| "tool-sheet-handle".into())
        .relative()
        .w(px(TARGET * 2.))
        .h(px(TARGET))
        .flex()
        .justify_center()
        .child(pill.child(div().w(px(28.)).h(px(4.)).rounded_full().bg(t.text_mute)))
        .child(listen)
        .on_mouse_down(MouseButton::Left, move |e, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
            if e.click_count >= 2 {
                grip.preferred().set(None);
                grip.grab.set(None);
                grip.auto.set(None);
                grip.save();
                window.refresh();
            } else if let Some(bounds) = grip.bounds.get() {
                grip.grab.set(Some(e.position - bounds.origin));
                grip.moved.set(false);
            }
        });
    div().absolute().top_0().left_0().right_0().flex().justify_center().child(thumb)
}

thread_local! {
    static ACTIONS_W: Cell<f32> = const { Cell::new(0.) };
    static SHEET: Cell<bool> = const { Cell::new(false) };
    static MOVED: Cell<Option<Point<Pixels>>> = const { Cell::new(None) };
}

/// How high the title bar is.
pub(super) fn title_h() -> f32 {
    match compact::now() {
        n if !n.on => super::titlebar::HEIGHT,
        n if n.tight => 0.,
        _ => BAR,
    }
}

/// How high the bar under an upright view is.
fn foot_h() -> f32 {
    let now = compact::now();
    if now.upright && !now.typing {
        BAR
    } else {
        0.
    }
}

pub(super) fn stage_h() -> f32 {
    let now = compact::now();
    now.h - now.safe.top - now.safe.bottom - title_h() - foot_h()
}

/// An upright sheet's height, more of the little a keyboard leaves.
fn sheet_h() -> f32 {
    let share = if compact::now().typing { 0.62 } else { 0.5 };
    (stage_h() * share).round()
}

fn actions_h() -> f32 {
    if ACTIONS_W.get() > 0. {
        TARGET + 8. + GAP
    } else {
        0.
    }
}

/// The left and right insets of what stands at the bottom middle, between the rail and what is at the right.
pub(super) fn span() -> (f32, f32) {
    let (rail, now) = (2. * GAP + RAIL_W, compact::now());
    if now.upright {
        return (rail, GAP + TARGET + 8. + GAP);
    }
    if let Some(p) = MOVED.get() {
        let x = p.x.as_f32();
        let w = compact::card_w(0.);
        let width = now.w - now.safe.left - now.safe.right;
        let actions = ACTIONS_W.get() + 2. * GAP;
        return if x - rail >= width - x - w - actions { (rail, width - x + GAP) } else { (x + w + GAP, actions) };
    }
    let column = if SHEET.get() { compact::card_w(0.) + 2. * GAP } else { 2. * GAP + TARGET + 8. };
    (rail, column.max(ACTIONS_W.get() + 2. * GAP))
}

/// Notices sit at the top, beside the view cube or the open sheet.
pub(super) fn notice_span() -> (f32, f32) {
    let (left, right) = span();
    let now = compact::now();
    if now.tight || (SHEET.get() && !now.upright) {
        return (left, right);
    }
    (left, right.max(3. * GAP + TARGET + 8. + view_cube::size()))
}

/// How far up from the window's bottom that stretch starts: over the running tool's buttons and an upright sheet.
pub(super) fn floor() -> f32 {
    let now = compact::now();
    if let Some(at) = MOVED.get().filter(|_| now.upright) {
        return stage_h() - at.y.as_f32() + GAP;
    }
    let under = if now.upright && SHEET.get() { sheet_h() + GAP } else { 0. };
    GAP + if now.upright { actions_h() + under } else { 0. }
}

/// The most height a panel beside the cards gets in the compact shell.
pub(crate) fn stand_h() -> f32 {
    match compact::now().upright {
        true => sheet_h(),
        false => stage_h() - 2. * GAP - actions_h(),
    }
}

/// Where such a panel stands, over the sheet's place and as wide: from the top of the view sideways, on an upright one
/// the lower part, so what it asks to pick stays in sight.
pub(crate) fn stand(panel: Div) -> Div {
    let panel = panel.absolute().right(px(GAP)).bottom(px(GAP + actions_h()));
    let panel = panel.w(px(compact::card_w(0.))).h(px(stand_h())).flex().flex_col();
    panel.when(compact::now().upright, |d| d.justify_end())
}

/// The width at the right and the height at the bottom that [`stand`] takes off the view.
pub(crate) fn stand_clear() -> (f32, f32) {
    match compact::now().upright {
        true => (0., GAP + actions_h() + stand_h()),
        false => (GAP + compact::card_w(0.), 0.),
    }
}

/// The parts of a compact stage, each already built.
pub(super) struct Parts {
    pub rail: Div,
    pub sheet: Option<Vec<AnyElement>>,
    pub column: Div,
    pub cube: AnyElement,
    /// What the running tool works on, in window space.
    pub focus: Vec<Bounds<Pixels>>,
    pub model: Option<Bounds<Pixels>>,
    pub clock: Instant,
}

type Act = Rc<dyn Fn(&mut Window, &mut App)>;

struct Action {
    id: &'static str,
    label: String,
    glyph: &'static str,
    main: bool,
    enabled: bool,
    act: Act,
}

impl Shell {
    pub(super) fn sheet(&self) -> Option<Sheet> {
        self.view_ctl.sheets.open.filter(|_| compact::on())
    }

    /// Opens the Tool sheet as a card comes up and closes it with the last one, and likewise the Render sheet with its
    /// workspace. `up` holds the cards there are, with whether one opens the sheet by itself.
    pub(super) fn sheets_follow(&mut self, up: &[(Panel, bool)], rendering: bool) {
        let s = &mut self.view_ctl.sheets;
        MOVED.set(None);
        if !compact::on() {
            *s = Sheets { rendering, ..Sheets::default() };
            SHEET.set(false);
            return;
        }
        let came: Vec<Panel> = up.iter().filter(|(_, own)| *own).map(|(p, _)| *p).collect();
        if came.iter().any(|p| !s.came.contains(p)) {
            s.open = Some(Sheet::Tool);
        } else if up.is_empty() && s.open == Some(Sheet::Tool) {
            s.open = None;
        }
        let came_changed = s.came != came;
        s.came = came;
        if rendering != s.rendering {
            s.open = if rendering { Some(Sheet::Render) } else { s.open.filter(|o| *o != Sheet::Render) };
        }
        s.rendering = rendering;
        if s.open != Some(Sheet::Tool) || came_changed {
            s.position.let_go();
            s.position.auto.set(None);
        }
        s.position.load();
        SHEET.set(s.open.is_some());
    }

    /// Esc, or a phone's back gesture, closes the sheet before it ends anything else. The running tool's own stays,
    /// as there the key cancels the tool.
    pub(super) fn sheet_escape(&mut self, typing: bool, cx: &mut Context<Self>) -> bool {
        let closes = !typing && self.sheet().is_some_and(|s| s != Sheet::Tool);
        if closes {
            self.view_ctl.sheets.open = None;
            cx.notify();
        }
        closes
    }

    /// A press on the view puts the sheet away, unless its card is about what the press picks.
    pub(super) fn view_pressed(&mut self, cx: &mut Context<Self>) {
        let picks = self.viewport.read(cx).inspecting().card.is_some();
        match self.sheet() {
            None => {}
            Some(Sheet::Tool) if picks => {}
            Some(_) => {
                self.view_ctl.sheets.open = None;
                cx.notify();
            }
        }
    }

    pub(super) fn compact_stage(&self, parts: Parts, t: &Theme) -> Vec<AnyElement> {
        let now = compact::now();
        let open = parts.sheet.is_some();
        for key in ["panel", "history", "palette", "card"] {
            room::set_box(key, Side::Right, None);
        }
        room::set_card(None);
        room::set_panel_right(now.safe.left + GAP + RAIL_W);
        super::params::place::set_card_h(None);
        let base = GAP + actions_h();
        let tool = open && self.sheet() == Some(Sheet::Tool);
        let motion = self.view_ctl.sheets.position.clone();
        let movable = tool && stand_h() >= 2. * TARGET + GAP;
        let ((at, cap), waits) = match movable.then(|| motion.placed()) {
            None => ((None, None), false),
            Some(Some(p)) => ((Some(p), None), false),
            Some(None) => motion.choose(&parts.focus, parts.model, parts.clock),
        };
        let cap = cap.unwrap_or(f32::MAX).min(stand_h()).max(0.);
        if !movable {
            motion.let_go();
            motion.steady.reset();
        }
        MOVED.set(at);
        let above = match at {
            Some(p) if now.upright => stage_h() - p.y.as_f32() + GAP,
            _ => base + if now.upright && open { sheet_h() + GAP } else { 0. },
        };
        let rail = div().absolute().top(px(GAP)).left(px(GAP)).bottom(px(if now.upright { above } else { GAP }));
        let mut all = Vec::new();
        if !now.tight {
            all.push(rail.child(parts.rail).into_any_element());
        }
        let column = !(open && !now.upright || now.tight);
        if column {
            let col = div()
                .absolute()
                .top(px(GAP))
                .right(px(GAP))
                .bottom(px(above))
                .child(
                    float_group(t)
                        .debug_selector(|| "view-controls".into())
                        .max_h_full()
                        .child(div().id("view-column").min_h_0().overflow_y_scroll().child(parts.column)),
                )
                .child(
                    canvas(
                        |b, window, _| {
                            room::set_rail_left(b.origin.x.as_f32());
                            if room::set_box("controls", Side::Right, Some(b)) {
                                window.refresh();
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
                );
            let cube = div()
                .absolute()
                .top(px(view_cube::MARGIN))
                .right(px(2. * GAP + TARGET + 8.))
                .child(parts.cube)
                .child(room::measure(room::set_cube));
            all.push(col.into_any_element());
            all.push(cube.into_any_element());
        } else {
            room::clear_cube();
            room::set_box("controls", Side::Right, None);
            // The value box is placed in this same pass, before the sheet could measure itself.
            let (left, w) = (now.safe.left, compact::card_w(0.));
            let right = now.w - now.safe.right;
            let sheet = at.map_or(right - GAP - w, |p| left + p.x.as_f32());
            match open && !now.upright {
                true if at.is_some() && sheet + w * 0.5 < now.w * 0.5 => {
                    room::set_panel_right(sheet + w);
                    room::set_rail_left(right);
                }
                true => room::set_rail_left(sheet),
                false => room::set_rail_left(right),
            }
        }
        if let Some(cards) = parts.sheet {
            let sheet = div()
                .id("sheet")
                .debug_selector(|| "sheet".into())
                .absolute()
                .w(px(compact::card_w(0.)))
                .flex()
                .flex_col()
                .gap(px(GAP))
                .map(|d| {
                    if tool {
                        let body = div()
                            .id("tool-sheet-body")
                            .debug_selector(|| "tool-sheet-body".into())
                            .flex()
                            .flex_col()
                            .min_h_0()
                            .gap(px(GAP))
                            .overflow_y_scroll()
                            // Room for the cards' shadows inside the clip.
                            .px(px(SHADOW))
                            .mx(px(-SHADOW))
                            .pb(px(GAP))
                            .mb(px(-GAP))
                            .children(cards);
                        return d
                            .max_h(px(cap))
                            .map(|d| match at {
                                Some(p) => d.left(p.x).top(p.y),
                                None if now.upright => d.right(px(GAP)).bottom(px(base)),
                                None => d.right(px(GAP)).top(px(GAP)),
                            })
                            .gap_0()
                            .when(movable, |d| d.child(div().flex_none().h(px(LIFT))))
                            .child(body)
                            .when(movable, |d| d.child(handle(t, motion.clone())));
                    }
                    d.right(px(GAP))
                        .bottom(px(base))
                        .map(|d| if now.upright { d.h(px(sheet_h())) } else { d.top(px(GAP)) })
                        .children(cards)
                })
                .child(
                    canvas(
                        move |b, window, _| {
                            let now = compact::now();
                            let again = |window: &mut Window| window.on_next_frame(|window, _| window.refresh());
                            if waits {
                                again(window);
                            }
                            if tool {
                                let stage = point(px(now.safe.left), px(now.safe.top + title_h()));
                                let bounds = Bounds::new(b.origin - stage, b.size);
                                if motion.bounds.replace(Some(bounds)) != Some(bounds)
                                    && (motion.preferred().get().is_none() || at != motion.placed())
                                    && movable
                                {
                                    again(window);
                                }
                            }
                            let side = if now.upright {
                                Side::Below
                            } else if at.is_some() && b.center().x < px(now.w * 0.5) {
                                room::set_panel_right(b.right().as_f32());
                                Side::Left
                            } else {
                                room::set_rail_left(b.origin.x.as_f32());
                                Side::Right
                            };
                            if room::set_box("sheet", side, Some(b)) {
                                again(window);
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .size_full(),
                );
            all.push(sheet.into_any_element());
        } else {
            room::set_box("sheet", Side::Right, None);
        }
        all
    }

    fn compact_actions(&self, cx: &mut Context<Self>) -> Vec<Action> {
        let me = cx.entity().downgrade();
        let act = |f: fn(&mut Shell, &mut Window, &mut Context<Shell>)| -> Act {
            let me = me.clone();
            Rc::new(move |window, cx| {
                let _ = me.update(cx, |s, cx| f(s, window, cx));
            })
        };
        let button =
            |id, key: &str, glyph, main, enabled, act| Action { id, label: t_(key), glyph, main, enabled, act };
        let cancel = |act| button("act-cancel", "common.cancel", "close", false, true, act);
        let v = self.viewport.read(cx);
        let mut all = Vec::new();
        let end_pick = act(|s, _, cx| s.viewport.update(cx, |v, cx| v.end_pick(cx)));
        if !compact::on() {
            // Wide cards and boxes have their own ends, a tablet only has no Esc.
            all.extend((crate::ui::fingers() && v.pick_waits()).then(|| cancel(end_pick)));
            return all;
        }
        if let Some((ok, no)) = super::value_popup::take_ends() {
            // The cut has one end, it is kept.
            let word = if no.is_some() { "common.ok" } else { "common.done" };
            all.extend(no.map(cancel));
            all.push(button("act-ok", word, "check", true, true, ok));
        } else if v.mechanism_view().is_some() {
            all.push(cancel(act(|s, _, cx| {
                s.viewport.update(cx, |v, cx| {
                    v.mechanism_cancel(cx);
                })
            })));
        } else if v.freeform_step().is_some() {
            all.push(cancel(act(|s, _, cx| {
                s.viewport.update(cx, |v, cx| {
                    v.freeform_cancel(cx);
                })
            })));
            let done = act(|s, _, cx| {
                s.viewport.update(cx, |v, cx| {
                    v.freeform_finish(cx);
                })
            });
            all.push(button("act-ok", "common.done", "check", true, true, done));
        } else if let Some(m) = v.mirror_view() {
            all.push(cancel(act(|s, _, cx| s.viewport.update(cx, |v, cx| v.finish(false, cx)))));
            let ok = act(|s, _, cx| s.viewport.update(cx, |v, cx| v.finish(true, cx)));
            all.push(button("act-ok", "mirror.apply", "mirror", true, m.ready, ok));
        } else if let Some(s) = v.running() {
            let ready = v.doc().and_then(|d| s.missing(d)).is_none();
            all.push(cancel(act(|s, _, cx| s.viewport.update(cx, |v, cx| v.finish(false, cx)))));
            let ok = act(|s, _, cx| s.viewport.update(cx, |v, cx| v.finish(true, cx)));
            all.push(button("act-ok", "common.ok", "check", true, ready, ok));
        } else if let Some(m) = v.sketch_mirror() {
            all.push(cancel(act(|s, _, cx| {
                s.viewport.update(cx, |v, cx| {
                    v.sketch_mirror_do(cx, |e| {
                        e.mirror_cancel();
                        None
                    })
                })
            })));
            let ok = act(|s, _, cx| s.viewport.update(cx, |v, cx| v.sketch_mirror_do(cx, |e| e.mirror_key("enter"))));
            all.push(button("act-ok", "mirror.apply", "mirror", true, m.ready(), ok));
        } else if v.pick_waits() {
            all.push(cancel(end_pick));
        }
        if v.sketching() {
            let main = all.is_empty();
            let run = Rc::new(|window: &mut Window, cx: &mut App| crate::commands::run("finish-sketch", window, cx));
            all.push(button("act-finish", "command.finish", "check", main, true, run));
        }
        all
    }

    /// The running tool's buttons at the bottom right corner.
    pub(super) fn action_row(&self, t: &Theme, pad_open: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let actions = self.compact_actions(cx);
        if pad_open || actions.is_empty() {
            if ACTIONS_W.replace(0.) > 0. {
                cx.notify();
            }
            room::set_box("actions", Side::Below, None);
            return None;
        }
        let buttons = actions.into_iter().map(|a| {
            let b = Button::new(a.id, a.label).icon(a.glyph).size(crate::ui::button::Size::Pref).disabled(!a.enabled);
            let (b, act) = (if a.main { b.primary() } else { b }, a.act);
            // The field typed into keeps the focus until the button has read it.
            div()
                .debug_selector(|| a.id.into())
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .child(if a.enabled { b.on_click(move |_, window, cx| act(window, cx)) } else { b })
        });
        let measure = canvas(
            |b, window, _| {
                if ACTIONS_W.replace(b.size.width.as_f32()) != b.size.width.as_f32() {
                    window.on_next_frame(|window, _| window.refresh());
                }
                if room::set_box("actions", Side::Below, Some(b)) {
                    window.refresh();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        let row = float_group(t).flex_row().relative().gap(px(S_1)).children(buttons).child(measure);
        let bottom = if compact::on() { GAP } else { OVER_READOUTS };
        Some(div().absolute().right(px(GAP)).bottom(px(bottom)).child(row).into_any_element())
    }

    fn tool_label(&self, cx: &App) -> String {
        let v = self.viewport.read(cx);
        if let Some(s) = v.running() {
            return s.title.to_string();
        }
        if v.sketch_mirror().is_some() {
            return t_("mirror.apply");
        }
        match self.view_ctl.sheets.came.first() {
            Some(Panel::Light) => t_("tool.family.light"),
            Some(Panel::Prop) => t_("tool.family.prop"),
            Some(Panel::Reference) => t_("sheets.image"),
            _ => t_("tool.group.inspect"),
        }
    }

    /// The buttons that open and close the sheets, and in an upright window the workspaces beside them.
    fn switches(&self, t: &Theme, cards: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if crate::home::is_shown(cx) {
            return Vec::new();
        }
        let sketching = self.viewport.read(cx).sketching();
        let mut all = vec![(Sheet::Items, "items", t_("items.title"))];
        if self.workspace(cx) == Workspace::Render && !sketching {
            all.push((Sheet::Render, "material", t_("render.studio.title")));
        } else if sketching {
            all.push((Sheet::Side, "sketch", t_("sketchPalette.options")));
        } else {
            all.push((Sheet::Side, "history", t_("history.title")));
        }
        if cards {
            all.push((Sheet::Tool, "properties", self.tool_label(cx)));
        }
        let open = self.sheet();
        let buttons = all.into_iter().map(|(sheet, glyph, label)| {
            let on = open == Some(sheet);
            let id = SharedString::from(format!("sheet-{sheet:?}").to_lowercase());
            let name = id.to_string();
            let el = text(t, FS_SMALL)
                .id(id.clone())
                .debug_selector(move || name)
                .h(px(TARGET - 4.))
                .min_w(px(TARGET))
                .px(px(S_2))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(S_1))
                .rounded(px(R_MD))
                .squircle()
                .whitespace_nowrap()
                .cursor_pointer()
                .font_weight(if on { W_SEMIBOLD } else { W_MEDIUM })
                .on_click(cx.listener(move |this, _, _, cx| {
                    let s = &mut this.view_ctl.sheets;
                    s.open = (s.open != Some(sheet)).then_some(sheet);
                    cx.notify();
                }));
            let none = Rgb::TRANSPARENT;
            let (rest, lift, lit) = (
                Paint::new(none, t.text_dim, none),
                Paint::new(t.hover_wash, t.text, none),
                Paint::new(t.accent_wash, t.accent_hot, none),
            );
            motion::hover(id, el, move |d, m| {
                let p = rest.toward(lift, m.hover * (1. - m.on)).toward(lit, m.on);
                d.bg(p.bg).text_color(p.fg).child(icon(glyph, crate::ui::tokens::ROW_ICON, p.fg)).child(label.clone())
            })
            .on(on)
            .into_any_element()
        });
        buttons.collect()
    }

    /// The compact title bar: Home, the menus in one, undo, redo, the document's name, and what the lower bar of an
    /// upright window holds instead.
    pub(super) fn compact_titlebar(&self, t: &Theme, ring: Div, cards: bool, cx: &mut Context<Self>) -> Option<Div> {
        let now = compact::now();
        if now.tight {
            return None;
        }
        let home_ink = if crate::home::is_shown(cx) { t.accent_hot } else { t.text_dim };
        let glyph = |id: &'static str, ink: Rgb, on: bool| {
            icon_button(t, id, id, TARGET, 18., ink)
                .debug_selector(move || format!("bar-{id}"))
                .when(!on, |d| d.opacity(0.5))
                .on_click(move |_, window, cx| crate::commands::run(id, window, cx))
        };
        let (can_undo, can_redo) = (crate::commands::enabled(cx, "undo"), crate::commands::enabled(cx, "redo"));
        let menu = text(t, FS_SMALL)
            .id("compact-menu")
            .debug_selector(|| "compact-menu".into())
            .relative()
            .children(crate::guide::spots::here("compact-menu", None))
            .h(px(TARGET))
            .px(px(S_2))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(S_1))
            .rounded(px(R_MD))
            .squircle()
            .whitespace_nowrap()
            .font_weight(W_MEDIUM)
            .cursor_pointer()
            .key_context(super::regions::context(super::regions::Region::Menubar))
            .child(icon("menu", 16., t.text_dim))
            .child(t_("menu.bar"))
            .child(ring)
            .on_click(|_, window, cx| open_menus(window, cx));
        let doc = &self.doc;
        let name = text(t, FS_SMALL)
            .flex_1()
            .min_w_0()
            .flex()
            .font_weight(W_MEDIUM)
            .text_color(if doc.dirty { t.text } else { t.text_mute })
            .child(div().min_w_0().truncate().child(doc.name.clone()))
            .when(doc.dirty, |d| d.child(div().flex_none().text_color(t.accent).child("*")));
        // A running tool's switch takes the workspaces' place, they wait until it ends.
        let segments = (!now.upright && !cards).then(|| self.workspace_segments(t, cx)).flatten();
        let switches = if now.upright { Vec::new() } else { self.switches(t, cards, cx) };
        Some(
            div()
                .h(px(BAR))
                .flex_none()
                .flex()
                .items_center()
                .px(px(S_1))
                .bg(t.panel)
                .border_b_1()
                .border_color(t.line)
                .child(glyph("home", home_ink, true))
                .child(menu)
                .child(glyph("undo", t.text_dim, can_undo))
                .child(glyph("redo", t.text_dim, can_redo))
                .child(name.mx(px(S_2)))
                .children(crate::files::open_notice::chip(cx).map(|c| c.mr(px(S_1))))
                .children(segments.map(|s| s.flex_none().mr(px(S_1))))
                .children(switches),
        )
    }

    /// The bar under an upright view.
    pub(super) fn compact_foot(&self, t: &Theme, cards: bool, cx: &mut Context<Self>) -> Option<Div> {
        if foot_h() == 0. || crate::home::is_shown(cx) {
            return None;
        }
        let segments = (!cards).then(|| self.workspace_segments(t, cx)).flatten();
        let bar = div()
            .h(px(BAR))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(S_1))
            .px(px(S_1))
            .bg(t.panel)
            .border_t_1()
            .border_color(t.line)
            .children(segments.map(|s| s.flex_none()))
            .children(self.switches(t, cards, cx));
        Some(bar)
    }
}

/// The four menus in one, each opening in place of the others.
fn open_menus(window: &mut Window, cx: &mut App) {
    let rows = crate::overlay::menus_in_one(cx);
    let now = compact::now();
    let at = point(px(now.safe.left + TARGET + S_1), px(now.safe.top + BAR));
    crate::overlay::open_menu(window, cx, at, rows);
}
