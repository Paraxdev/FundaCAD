//! One menu piece for the menu bar and every right click menu, FundaCAD 1's ui/Menu.vue and _menu.scss.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::Overlay;
use crate::commands;
use crate::guide::spots::{here, MENU};
use crate::motion::{self, mix};
use crate::theme::{Rgb, Theme, FLOAT_TILE_RADIUS, FS_BODY, FS_MICRO, R_PILL, S_1, S_2, S_3, S_4};
use crate::ui::tokens::{FLOAT_LIST_PAD, MENU_ITEM_RADIUS, Z_MENU};
use crate::ui::{compact, icon, text};

#[derive(Clone)]
pub enum Run {
    Command(SharedString),
    Call(Rc<dyn Fn(&mut Window, &mut App)>),
}

#[derive(Clone)]
pub struct MenuItem {
    pub label: SharedString,
    pub hint: Option<SharedString>,
    pub disabled: bool,
    pub checked: Option<bool>,
    pub icon: Option<&'static str>,
    /// A color dot before the label, 0xRRGGBB.
    pub swatch: Option<u32>,
    pub danger: bool,
    pub run: Run,
}

impl MenuItem {
    /// A row for a command, its label, key and greying read from the command now.
    pub fn command(cx: &App, id: &str) -> Self {
        Self {
            label: commands::label(cx, id),
            hint: commands::hint(cx, id),
            disabled: !commands::enabled(cx, id),
            checked: None,
            icon: None,
            swatch: None,
            danger: false,
            run: Run::Command(SharedString::from(id.to_string())),
        }
    }

    pub fn call(label: impl Into<SharedString>, run: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        Self::plain(label.into(), None, Run::Call(Rc::new(run)))
    }

    /// A row for a tool under the name and key the rail shows it with.
    pub fn tool(id: SharedString, label: SharedString, hint: Option<SharedString>) -> Self {
        Self::plain(label, hint, Run::Command(id))
    }

    fn plain(label: SharedString, hint: Option<SharedString>, run: Run) -> Self {
        Self { label, hint, disabled: false, checked: None, icon: None, swatch: None, danger: false, run }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = label.into();
        self
    }

    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }

    fn look(&self) -> RowLook {
        RowLook {
            hint: self.hint.clone(),
            checked: self.checked,
            disabled: self.disabled,
            icon: self.icon,
            swatch: self.swatch,
            danger: self.danger,
            command: match &self.run {
                Run::Command(id) => Some(id.clone()),
                Run::Call(_) => None,
            },
        }
    }

    /// A row that takes something away, in the error color.
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

#[derive(Clone)]
pub enum MenuRow {
    Item(MenuItem),
    Separator,
    Submenu {
        label: SharedString,
        rows: Vec<MenuRow>,
    },
    /// Heads a submenu opened in place of its menu, back to the rows it came from.
    Back,
}

impl MenuRow {
    fn usable(&self) -> bool {
        match self {
            MenuRow::Item(i) => !i.disabled,
            MenuRow::Separator => false,
            MenuRow::Back => true,
            MenuRow::Submenu { rows, .. } => rows.iter().any(MenuRow::usable),
        }
    }

    fn starts_with(&self, letter: char) -> bool {
        let label = match self {
            MenuRow::Item(i) => &i.label,
            MenuRow::Submenu { label, .. } => label,
            MenuRow::Separator | MenuRow::Back => return false,
        };
        label.chars().next().is_some_and(|c| c.to_lowercase().eq(letter.to_lowercase()))
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum At {
    /// Under the menu bar title at this index.
    Bar(usize),
    Point(Point<Pixels>),
}

pub type OnActive = Rc<dyn Fn(Option<usize>, &mut App)>;

pub struct OpenMenu {
    pub rows: Vec<MenuRow>,
    pub at: At,
    pub active: Option<usize>,
    /// The open submenu's row and its own active row.
    pub sub: Option<(usize, Option<usize>)>,
    /// Told the top level row the pointer or the keys are on, and None once the menu closes.
    pub on_active: Option<OnActive>,
    /// Bumped by each hover, so a close scheduled by an earlier one lets go. Drawn from one counter for every
    /// menu, so a timer left by a closed menu never matches a new one.
    pub close_gen: u64,
    pub pointer_in: bool,
    /// Where the open submenu's card was drawn. It stands beside the menu's own card, so a press on it counts as one
    /// outside that.
    sub_at: Rc<Cell<Option<Bounds<Pixels>>>>,
    sub_scroll: ScrollHandle,
    scroll: ScrollHandle,
    /// The rows a submenu took the place of, the compact shell has no room for one beside its menu.
    trail: Vec<Vec<MenuRow>>,
}

fn next_gen() -> u64 {
    static GEN: AtomicU64 = AtomicU64::new(0);
    GEN.fetch_add(1, Ordering::Relaxed) + 1
}

impl OpenMenu {
    pub fn new(rows: Vec<MenuRow>, at: At) -> Self {
        Self {
            rows,
            at,
            active: None,
            sub: None,
            on_active: None,
            close_gen: next_gen(),
            pointer_in: false,
            sub_at: Rc::default(),
            sub_scroll: ScrollHandle::new(),
            scroll: ScrollHandle::new(),
            trail: Vec::new(),
        }
    }

    fn enter(&mut self, row: usize) {
        let Some(MenuRow::Submenu { rows, .. }) = self.rows.get(row) else { return };
        let rows = std::iter::once(MenuRow::Back).chain(rows.iter().cloned()).collect();
        self.trail.push(std::mem::replace(&mut self.rows, rows));
        (self.active, self.sub) = (None, None);
    }

    /// False in the menu's first rows.
    fn back(&mut self) -> bool {
        let Some(rows) = self.trail.pop() else { return false };
        (self.rows, self.active, self.sub) = (rows, None, None);
        true
    }

    /// A plain row hovered while a flyout is open: hover intent, the row lights now and the flyout waits for
    /// `T_SUB_CLOSE`, since a diagonal move toward it crosses the rows between. Returns what the close is held to.
    pub(super) fn sibling_hover(&mut self, row: usize) -> Option<(u64, Option<(usize, Option<usize>)>)> {
        self.sub?;
        if self.active == Some(row) {
            return None;
        }
        self.active = Some(row);
        self.hold_off();
        Some((self.close_gen, self.sub))
    }

    pub(super) fn hold_off(&mut self) {
        self.close_gen = next_gen();
    }

    /// The flyout closes if nothing hovered or opened since `sibling_hover` handed out `held`, and the lit row goes
    /// dark with it when the pointer has left the menu meanwhile.
    pub(super) fn close_held(&mut self, held: (u64, Option<(usize, Option<usize>)>)) -> bool {
        let stale = self.close_gen != held.0 || self.sub != held.1;
        if !stale {
            self.sub = None;
            if !self.pointer_in {
                self.active = None;
            }
        }
        !stale
    }
}

/// The next usable row from `from` in direction `step`, wrapping, None when there is none.
pub fn step(rows: &[MenuRow], from: Option<usize>, step: isize) -> Option<usize> {
    step_to(rows, from, step, MenuRow::usable)
}

fn step_to(rows: &[MenuRow], from: Option<usize>, step: isize, fits: impl Fn(&MenuRow) -> bool) -> Option<usize> {
    let n = rows.len() as isize;
    if n == 0 {
        return None;
    }
    let mut at = match from {
        Some(i) => i as isize,
        None if step > 0 => -1,
        None => n,
    };
    for _ in 0..n {
        at = (at + step).rem_euclid(n);
        if fits(&rows[at as usize]) {
            return Some(at as usize);
        }
    }
    None
}

impl Overlay {
    pub(super) fn open_menu(&mut self, menu: OpenMenu, window: &mut Window, cx: &mut Context<Self>) {
        self.radial = None;
        self.take_keyboard(window, cx);
        if let Some(f) = self.menu.replace(menu).and_then(|m| m.on_active) {
            f(None, cx);
        }
        cx.notify();
    }

    pub(super) fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(m) = self.menu.take() {
            self.release_keyboard(window, cx);
            if let Some(f) = m.on_active {
                f(None, cx);
            }
        }
    }

    fn tell_active(&self, before: Option<usize>, cx: &mut App) {
        let Some(m) = &self.menu else { return };
        if let Some(f) = m.on_active.clone().filter(|_| m.active != before) {
            f(m.active, cx);
        }
    }

    /// Closes the menu, then runs the row once the overlay is no longer being updated.
    fn pick(&mut self, item: MenuItem, window: &mut Window, cx: &mut Context<Self>) {
        if item.disabled {
            return;
        }
        self.close_menu(window, cx);
        window.defer(cx, move |window, cx| match &item.run {
            Run::Command(id) => commands::run(id, window, cx),
            Run::Call(f) => f(window, cx),
        });
    }

    pub(super) fn menu_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.menu.as_ref().and_then(|m| m.active);
        self.step_menu(key, window, cx);
        self.tell_active(before, cx);
    }

    /// Lights the next row that starts with `letter`, in the open submenu when there is one.
    pub(super) fn menu_letter(&mut self, letter: char, cx: &mut Context<Self>) {
        let Some(m) = &mut self.menu else { return };
        let before = m.active;
        let fits = |r: &MenuRow| r.usable() && r.starts_with(letter);
        match m.sub.and_then(|(row, active)| Some((row, active, m.rows.get(row)?))) {
            Some((row, active, MenuRow::Submenu { rows, .. })) => {
                let Some(i) = step_to(rows, active, 1, fits) else { return };
                m.sub = Some((row, Some(i)));
                m.sub_scroll.scroll_to_item(i);
            }
            _ => {
                let Some(i) = step_to(&m.rows, m.active, 1, fits) else { return };
                m.active = Some(i);
                m.scroll.scroll_to_item(i);
            }
        }
        cx.notify();
        self.tell_active(before, cx);
    }

    fn step_menu(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = &mut self.menu else { return };
        let in_sub = m.sub.and_then(|(row, active)| match &m.rows[row] {
            MenuRow::Submenu { rows, .. } => Some((row, active, rows.clone())),
            _ => None,
        });
        let compact = compact::on();
        if compact {
            let at = m.active.map(|a| &m.rows[a]);
            let stepped = match (key, at) {
                ("escape" | "left", _) | ("enter" | "space", Some(MenuRow::Back)) => m.back(),
                ("right" | "enter" | "space", Some(MenuRow::Submenu { .. })) => {
                    m.enter(m.active.unwrap_or(0));
                    true
                }
                _ => false,
            };
            if stepped {
                return cx.notify();
            }
        }
        match (key, in_sub) {
            ("escape", Some((row, ..))) | ("left", Some((row, ..))) => {
                m.sub = None;
                m.active = Some(row);
            }
            ("escape", None) => return self.close_menu(window, cx),
            ("f10", _) if matches!(m.at, At::Bar(_)) => {
                self.close_menu(window, cx);
                return window.defer(cx, crate::shell::regions::leave_menubar);
            }
            ("down" | "up", Some((row, active, rows))) => {
                let next = step(&rows, active, if key == "down" { 1 } else { -1 });
                m.sub = Some((row, next));
                if let Some(i) = next {
                    m.sub_scroll.scroll_to_item(i);
                }
            }
            ("down" | "up", None) => {
                m.active = step(&m.rows, m.active, if key == "down" { 1 } else { -1 });
                if let Some(i) = m.active {
                    m.scroll.scroll_to_item(i);
                }
            }
            ("left" | "right", None) => {
                let open = m.active.filter(|&a| matches!(m.rows[a], MenuRow::Submenu { .. }));
                match (open, key, m.at) {
                    (Some(a), "right", _) => m.sub = Some((a, None)),
                    (_, _, At::Bar(i)) => {
                        let count = super::menubar::count();
                        let next = if key == "right" { (i + 1) % count } else { (i + count - 1) % count };
                        return self.open_bar(next, window, cx);
                    }
                    _ => return,
                }
            }
            ("enter" | "space", Some((_, Some(active), rows))) => {
                if let MenuRow::Item(item) = &rows[active] {
                    return self.pick(item.clone(), window, cx);
                }
            }
            ("enter" | "space", None) => match m.active.map(|a| (a, m.rows[a].clone())) {
                Some((_, MenuRow::Item(item))) => return self.pick(item, window, cx),
                Some((a, MenuRow::Submenu { .. })) => m.sub = Some((a, None)),
                _ => {}
            },
            _ => return,
        }
        cx.notify();
    }

    pub(super) fn render_point_menu(
        &mut self,
        t: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let room = window.viewport_size().height - px(S_1) * 2.;
        let m = self.menu.as_ref()?;
        let position = match m.at {
            At::Point(p) => p,
            At::Bar(i) => super::menubar::anchor(i),
        };
        let key: SharedString = match m.at {
            At::Point(p) => format!("menu-pop:{}:{}", f32::from(p.x) as i32, f32::from(p.y) as i32).into(),
            At::Bar(i) => format!("menu-pop:bar{i}").into(),
        };
        let popup = motion::pop_in(key, div().relative().child(self.popup(t, room, cx)).children(here(MENU, None)));
        Some(
            deferred(anchored().position(position).snap_to_window_with_margin(compact::margin(S_1)).child(popup))
                .with_priority(Z_MENU)
                .into_any_element(),
        )
    }

    /// The open menu's card, its submenu beside it no taller than `room`.
    pub(super) fn popup(&self, t: &Theme, room: Pixels, cx: &mut Context<Self>) -> AnyElement {
        let Some(m) = &self.menu else { return div().into_any_element() };
        let sub = m.sub;
        let bar = matches!(m.at, At::Bar(_));
        let mut card = bar_card(card(t), bar)
            .id("menu-card")
            .debug_selector(|| "menu-card".into())
            .max_h(room)
            .overflow_y_scroll()
            .track_scroll(&m.scroll)
            .map(compact::fit)
            .on_hover(cx.listener(|this, over: &bool, window, cx| {
                if let Some(m) = &mut this.menu {
                    m.pointer_in = *over;
                }
                // Note: GPUI ends every hover on a key press, which must not take the row the key just lit.
                if !*over && !window.last_input_was_keyboard() {
                    this.pointer_left(cx);
                }
            }))
            .on_mouse_down_out(cx.listener(|this, e: &MouseDownEvent, window, cx| {
                if crate::guide::holds(e.position) {
                    return;
                }
                let on_sub = |m: &OpenMenu| m.sub.is_some() && m.sub_at.get().is_some_and(|b| b.contains(&e.position));
                if this.menu.as_ref().is_some_and(on_sub) {
                    return;
                }
                if let Some(At::Bar(i)) = this.menu.as_ref().map(|m| m.at) {
                    this.closed_by = Some((i, e.position));
                }
                this.close_menu(window, cx);
            }));
        for (i, row) in m.rows.iter().enumerate() {
            let active = m.active == Some(i);
            card = card.child(match row {
                MenuRow::Separator => separator(t).into_any_element(),
                MenuRow::Back => {
                    let look = RowLook { icon: Some("caretLeft"), ..RowLook::default() };
                    let el = row_element(t, ("row", i), &crate::i18n::t("menu.back").into(), look)
                        .debug_selector(|| "menu-back".into())
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.menu.as_mut().is_some_and(OpenMenu::back) {
                                cx.notify();
                            }
                        }));
                    lit(t, ("row-lit", i), active, false, el).into_any_element()
                }
                MenuRow::Submenu { label, rows } if compact::on() => {
                    let look = RowLook { disabled: !row.usable(), ..RowLook::default() };
                    let el = row_element(t, ("row", i), label, look)
                        .debug_selector(|| format!("menu-{label}"))
                        .child(icon("caretRight", 12., t.text_dim))
                        .when(!rows.is_empty(), |d| {
                            d.on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(m) = &mut this.menu {
                                    m.enter(i);
                                    cx.notify();
                                }
                            }))
                        });
                    lit(t, ("row-lit", i), active, false, el).into_any_element()
                }
                MenuRow::Item(item) => {
                    let item2 = item.clone();
                    let el = row_element(t, ("row", i), &item.label, item.look());
                    let el = bar_row(el, bar)
                        .debug_selector(|| format!("menu-{}", item.label))
                        .when(!item.disabled, |el| {
                            el.on_mouse_move(
                                cx.listener(move |this, _: &MouseMoveEvent, _, cx| this.hover_row(i, None, cx)),
                            )
                        })
                        .on_click(cx.listener(move |this, _, window, cx| this.pick(item2.clone(), window, cx)));
                    lit(t, ("row-lit", i), active && !item.disabled, item.danger, el).into_any_element()
                }
                MenuRow::Submenu { label, rows } => {
                    let open = sub.is_some_and(|(r, _)| r == i);
                    let mut el = bar_row(
                        row_element(t, ("row", i), label, RowLook { disabled: !row.usable(), ..RowLook::default() }),
                        bar,
                    )
                    .relative()
                    .child(icon("caretRight", 12., t.text_dim))
                    .on_mouse_move(
                        cx.listener(move |this, _: &MouseMoveEvent, _, cx| this.hover_row(i, Some(None), cx)),
                    );
                    if open {
                        let active_sub = sub.and_then(|(_, a)| a);
                        // Deferred, as the card that scrolls would clip it.
                        el = el.child(
                            div().absolute().top(px(-5.)).left_full().child(
                                deferred(anchored().snap_to_window_with_margin(px(S_1)).child(motion::pop_in(
                                    ("sub-pop", i),
                                    self.sub_card(t, i, rows, active_sub, room, cx),
                                )))
                                .with_priority(Z_MENU),
                            ),
                        );
                    }
                    lit(t, ("row-lit", i), (active || open) && row.usable(), false, el).into_any_element()
                }
            });
        }
        card.into_any_element()
    }

    fn sub_card(
        &self,
        t: &Theme,
        parent: usize,
        rows: &[MenuRow],
        active: Option<usize>,
        room: Pixels,
        cx: &mut Context<Self>,
    ) -> Div {
        let bar = self.menu.as_ref().is_some_and(|m| matches!(m.at, At::Bar(_)));
        let at = self.menu.as_ref().map(|m| m.sub_at.clone()).unwrap_or_default();
        let scroll = self.menu.as_ref().map(|m| m.sub_scroll.clone()).unwrap_or_default();
        let mut card = bar_card(card(t), bar)
            .id("menu-sub")
            .debug_selector(|| "menu-sub".into())
            .max_h(room)
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .on_mouse_move(cx.listener(|this, _: &MouseMoveEvent, _, _| {
                if let Some(m) = &mut this.menu {
                    m.hold_off();
                }
            }));
        for (j, row) in rows.iter().enumerate() {
            card = card.child(match row {
                MenuRow::Item(item) => {
                    let item2 = item.clone();
                    let el = row_element(t, ("sub", j), &item.label, item.look());
                    let el =
                        bar_row(el, bar)
                            .debug_selector(|| format!("menu-{}", item.label))
                            .on_mouse_move(cx.listener(move |this, _: &MouseMoveEvent, _, cx| {
                                this.hover_row(parent, Some(Some(j)), cx)
                            }))
                            .on_click(cx.listener(move |this, _, window, cx| this.pick(item2.clone(), window, cx)));
                    lit(t, ("sub-lit", j), active == Some(j) && !item.disabled, item.danger, el).into_any_element()
                }
                _ => separator(t).into_any_element(),
            });
        }
        div()
            .relative()
            .ml(px(S_1))
            .child(card)
            .child(canvas(move |b, _, _| at.set(Some(b)), |_, _, _, _| {}).absolute().inset_0())
            .children(here(MENU, None))
    }

    /// The pointer left the menu card: the row it lit stops being lit, unless a submenu it opened is where it went.
    pub(super) fn pointer_left(&mut self, cx: &mut Context<Self>) {
        let Some(m) = &mut self.menu else { return };
        if m.sub.is_some() || m.active.is_none() {
            return;
        }
        let before = m.active.take();
        cx.notify();
        self.tell_active(before, cx);
    }

    /// `sub` is None for a plain row, Some for a submenu row or a row inside it.
    fn hover_row(&mut self, row: usize, sub: Option<Option<usize>>, cx: &mut Context<Self>) {
        let Some(m) = &mut self.menu else { return };
        if sub.is_none() && m.sub.is_some() {
            let before = m.active;
            if let Some(held) = m.sibling_hover(row) {
                cx.notify();
                self.tell_active(before, cx);
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(crate::theme::T_SUB_CLOSE).await;
                    let _ = this.update(cx, |o, cx| {
                        let Some(m) = &mut o.menu else { return };
                        let before = m.active;
                        if m.close_held(held) {
                            cx.notify();
                            o.tell_active(before, cx);
                        }
                    });
                })
                .detach();
            }
            return;
        }
        m.hold_off();
        let (active, open) = match sub {
            None => (Some(row), None),
            Some(inner) => (Some(row), Some((row, inner))),
        };
        if m.active != active || m.sub != open {
            let before = m.active;
            m.active = active;
            m.sub = open;
            cx.notify();
            self.tell_active(before, cx);
        }
    }
}

/// `.ui-menu`
pub fn card(t: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .min_w(px(168.))
        .p(px(FLOAT_LIST_PAD))
        .rounded(px(FLOAT_TILE_RADIUS))
        .squircle()
        .bg(t.panel)
        .border_1()
        .border_color(transparent_black())
        .shadow(t.float_shadow.clone())
        .text_color(t.text)
        .occlude()
}

/// The title bar's menus are FundaCAD 1's `.menu-popup`, wider.
fn bar_card(card: Div, bar: bool) -> Div {
    card.when(bar, |c| c.min_w(px(220.)))
}

/// `.menu-item`: 12 by 16 px of padding, and a 36 px gap so a label and its keys read as two columns.
fn bar_row(row: Stateful<Div>, bar: bool) -> Stateful<Div> {
    row.when(bar, |r| r.py(px(S_3)).px(px(S_4)).gap(px(36.)))
}

fn separator(t: &Theme) -> Div {
    div().flex_none().h(px(1.)).mx(px(S_2)).my(px(S_1)).bg(t.line)
}

/// What a row shows beside its label.
#[derive(Default)]
struct RowLook {
    hint: Option<SharedString>,
    checked: Option<bool>,
    disabled: bool,
    icon: Option<&'static str>,
    swatch: Option<u32>,
    danger: bool,
    command: Option<SharedString>,
}

/// `.ui-menu-item`: the check column, the icon, the label and the key.
fn row_element(t: &Theme, id: impl Into<ElementId>, label: &SharedString, look: RowLook) -> Stateful<Div> {
    let RowLook { hint, checked, disabled, icon: glyph, swatch, danger, command } = look;
    text(t, FS_BODY)
        .id(id)
        .relative()
        .children(here(format!("menu:/{label}"), command))
        .flex()
        .items_center()
        .gap(px(S_3))
        .px(px(S_4))
        .map(|d| match compact::on() {
            true => d.h(px(compact::TARGET)).flex_none(),
            false => d.py(px(S_2 - 2.)),
        })
        .rounded(px(MENU_ITEM_RADIUS))
        .squircle()
        .whitespace_nowrap()
        .when(disabled, |d| d.opacity(0.45))
        .when_some(checked, |d, on| {
            d.child(div().w(px(12.)).flex_none().when(on, |d| d.child(icon("check", 12., t.text))))
        })
        .when(danger, |d| d.text_color(t.error))
        .when_some(glyph, |d, i| {
            d.child(icon(i, crate::ui::tokens::ROW_ICON, if danger { t.error } else { t.text_dim }))
        })
        .when_some(swatch, |d, rgb| d.child(dot(t, rgb)))
        .child(div().flex_1().when(compact::on(), |d| d.min_w_0().truncate()).child(label.clone()))
        .when_some(hint, |d, h| d.child(text(t, FS_MICRO).flex_none().pl(px(S_4)).text_color(t.text_dim).child(h)))
}

fn dot(t: &Theme, rgb: u32) -> Div {
    div().flex_none().size(px(S_3)).rounded(px(R_PILL)).border_1().border_color(t.line_strong).bg(Rgb::hex(rgb))
}

/// The hovered or keyboard active row, its wash and accent eased in over --t-fast.
fn lit(t: &Theme, id: impl Into<ElementId>, on: bool, danger: bool, row: Stateful<Div>) -> impl IntoElement {
    let (wash, hot, ink) =
        if danger { (t.error_tint, t.error, t.error) } else { (t.accent_wash, t.accent_hot, t.text) };
    motion::toggle(id, on, row, move |d, m| d.bg(mix(Rgb::TRANSPARENT, wash, m.on)).text_color(mix(ink, hot, m.on)))
}
