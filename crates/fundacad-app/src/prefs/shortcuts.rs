//! FundaCAD 1's ShortcutsDialog, opened by `?` and Help > Keyboard Shortcuts: laid out like Preferences, a card per
//! group, a search over every row. A key is changed by clicking it and pressing the new one.

#[cfg(test)]
#[path = "shortcuts_tests.rs"]
mod tests;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::{InputEvent, InputState};

use super::view::{foot, frame, nav_column};
use crate::commands::keymap::{self, Clash, Problem};
use crate::commands::keys::{self, Combo, Ctx, Shortcut};
use crate::commands::{self, MODAL};
use crate::i18n::{t, tr};
use crate::overlay::{self, Choice, Toast};
use crate::plugins::navigation::table::{Bind, Button as Mouse, Does};
use crate::theme::{ActiveTheme as _, Theme};
use crate::ui::button::{Button, Size, Variant};
use crate::ui::key_chip::{sc_kbd, ScKey};
use crate::ui::prefs_card::{self, NavButton};
use crate::ui::tokens::*;
use crate::ui::{compact, reach, text, Control as _, Field, PrefsCard};

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub key: String,
    pub label: String,
    pub changed: bool,
    /// None for a row that cannot be changed here.
    pub id: Option<String>,
    /// Why a plugin's row does not have the key it asked for.
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// A catalog key, empty for a plugin's group.
    pub name: &'static str,
    /// The plugin whose commands these are, by its name as shown.
    pub plugin: Option<String>,
    pub rows: Vec<Row>,
}

impl Group {
    fn named(name: &'static str, rows: Vec<Row>) -> Self {
        Group { name, plugin: None, rows }
    }

    fn title(&self) -> String {
        self.plugin.clone().unwrap_or_else(|| t(self.name))
    }

    pub fn wide(&self) -> bool {
        matches!(
            self.name,
            "shortcuts.group.conflicts" | "shortcuts.group.mouse" | "shortcuts.group.focus" | "shortcuts.group.always"
        )
    }
}

fn fixed(key: impl Into<String>, label: String) -> Row {
    Row { key: keys::shown(&key.into()), label, changed: false, id: None, note: None }
}

fn gesture(button: &str, kind: &str) -> String {
    tr!("shortcuts.mouse.gesture", button = button, kind = kind)
}

/// A row for each drag of the mouse table, orbit first, then pan, zoom and the radial menu.
fn drag_rows(binds: &[Bind]) -> Vec<Row> {
    let mut rows = Vec::new();
    for (does, label) in [
        (Does::Orbit, "shortcuts.mouse.orbit"),
        (Does::Pan, "shortcuts.mouse.pan"),
        (Does::Zoom, "shortcuts.mouse.zoom"),
        (Does::Gesture, "shortcuts.mouse.radial"),
    ] {
        for b in binds.iter().filter(|b| b.drag == Some(does)) {
            let button = match b.button {
                Mouse::Left => "left",
                Mouse::Middle => "middle",
                Mouse::Right => "right",
            };
            let mods: Vec<&str> = [(b.shift, "Shift"), (b.ctrl, "Ctrl"), (b.alt, "Alt")]
                .into_iter()
                .filter_map(|(held, name)| (held == Some(true)).then_some(name))
                .collect();
            let key = if mods.is_empty() {
                gesture(button, "drag")
            } else {
                tr!("shortcuts.mouse.gestureHeld", mods = mods.join("+"), button = button, kind = "drag")
            };
            rows.push(fixed(key, t(label)));
        }
    }
    rows
}

/// The dialog's General page, generated from the table so it cannot drift from the dispatcher.
pub fn groups(rows: &[Shortcut], problems: &[Problem], user: &[keymap::UserKey], binds: &[Bind]) -> Vec<Group> {
    let mut out = Vec::new();
    let clashes: Vec<Row> = problems
        .iter()
        .filter_map(|p| match p {
            Problem::Conflict { first, second, key, .. } => Some(fixed(
                key.clone(),
                tr!("shortcuts.conflict", first = keys::label_text(first), second = keys::label_text(second)),
            )),
            _ => None,
        })
        .collect();
    if !clashes.is_empty() {
        out.push(Group::named("shortcuts.group.conflicts", clashes));
    }
    for (name, ctx) in
        [("shortcuts.group.model", Ctx::Model), ("tool.sketch", Ctx::Sketch), ("shortcuts.group.global", Ctx::Global)]
    {
        let rows: Vec<Row> = rows
            .iter()
            .filter(|r| r.context == ctx && r.plugin.is_none())
            .map(|r| Row {
                key: r.combo.as_ref().map(|c| keys::shown(&c.to_string())).unwrap_or_default(),
                label: keys::label_text(r.label),
                changed: user.iter().any(|u| u.id == r.id),
                id: (!r.fixed).then(|| r.id.clone()),
                note: None,
            })
            .collect();
        if !rows.is_empty() {
            out.push(Group::named(name, rows));
        }
    }
    out.extend(plugin_groups(rows, user));
    let mut mouse = drag_rows(binds);
    mouse.extend([
        fixed(t("shortcuts.mouse.wheel"), t("shortcuts.mouse.zoom")),
        fixed(gesture("left", "drag"), t("shortcuts.mouse.boxSelect")),
        fixed(gesture("left", "click"), t("shortcuts.mouse.pick")),
    ]);
    out.push(Group::named("shortcuts.group.mouse", mouse));
    out.push(Group::named(
        "shortcuts.group.focus",
        vec![
            fixed("] / [", t("shortcuts.focus.step")),
            fixed("Shift+] / Shift+[", t("shortcuts.focus.stepKind")),
            fixed("Enter", t("shortcuts.focus.select")),
            fixed("Space", t("shortcuts.focus.toggle")),
            fixed("Esc", t("shortcuts.focus.drop")),
        ],
    ));
    out.push(Group::named(
        "shortcuts.group.always",
        vec![
            fixed("Ctrl+K", t("shortcuts.always.palette")),
            fixed("Ctrl+Z / Ctrl+Y", t("shortcuts.always.undoRedo")),
            fixed("Ctrl+S / Ctrl+Shift+S", t("shortcuts.always.save")),
            fixed("Ctrl+N / Ctrl+O / Ctrl+E", t("shortcuts.always.newOpenExport")),
            fixed("Ctrl+= / Ctrl+- / Ctrl+0", t("shortcuts.always.size")),
            fixed("Del", t("shortcuts.always.delete")),
            fixed("Esc", t("shortcuts.always.cancel")),
            fixed(t("shortcuts.mouse.drag"), t("shortcuts.always.drag")),
            fixed(format!("Shift+{}", t("shortcuts.mouse.drag")), t("shortcuts.always.dragAdd")),
            fixed("Tab", t("shortcuts.always.tab")),
        ],
    ));
    out
}

/// A group for each plugin with commands, in the order of the plugins' names.
fn plugin_groups(rows: &[Shortcut], user: &[keymap::UserKey]) -> Vec<Group> {
    let mut by: std::collections::BTreeMap<(&str, &str), Vec<Row>> = Default::default();
    for r in rows {
        let Some(p) = &r.plugin else { continue };
        let changed = user.iter().any(|u| u.id == r.id);
        let refused = p.wants.as_ref().filter(|_| r.combo.is_none() && !changed);
        let note = refused.and_then(|c| {
            let (Clash::Taken { by } | Clash::Used { by, .. }) = keymap::clash(rows, &r.id, c)?;
            let keys = keys::shown(&c.to_string());
            Some(tr!("shortcuts.problem.used", keys = keys, action = keys::label_text(by)))
        });
        by.entry((&p.name, &p.id)).or_default().push(Row {
            key: r.combo.as_ref().map(|c| keys::shown(&c.to_string())).unwrap_or_default(),
            label: r.label.to_owned(),
            changed,
            id: Some(r.id.clone()),
            note,
        });
    }
    let mut names = std::collections::BTreeMap::new();
    for &(name, _) in by.keys() {
        *names.entry(name).or_insert(0) += 1;
    }
    let group = |((name, id), mut rows): ((&str, &str), Vec<Row>)| {
        let title = if names[name] > 1 { format!("{name} ({id})") } else { name.to_owned() };
        rows.sort_by(|a, b| a.label.cmp(&b.label));
        Group { name: "", plugin: Some(title), rows }
    };
    by.into_iter().map(group).collect()
}

/// The groups with only the rows whose name or key holds `query`, empty groups dropped.
pub fn filter(groups: Vec<Group>, query: &str) -> Vec<Group> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return groups;
    }
    groups
        .into_iter()
        .map(|mut g| {
            g.rows.retain(|r| format!("{} {}", r.label, r.key).to_lowercase().contains(&q));
            g
        })
        .filter(|g| !g.rows.is_empty())
        .collect()
}

/// A key that could not be set as asked, shown under its row.
struct Pending {
    id: String,
    words: String,
    /// The key and the row that has it, for Replace.
    replace: Option<(Combo, String)>,
}

pub struct ShortcutsWindow {
    focus: FocusHandle,
    restore: Option<FocusHandle>,
    search: Entity<InputState>,
    /// The row whose new key the next press sets.
    capturing: Option<String>,
    pending: Option<Pending>,
    /// The key button a capture took the focus from.
    back: Option<FocusHandle>,
    scroll: ScrollHandle,
    _events: [Subscription; 2],
}

#[derive(Default)]
struct Open(Option<Entity<ShortcutsWindow>>);

impl Global for Open {}

pub fn view(cx: &App) -> Option<Entity<ShortcutsWindow>> {
    cx.try_global::<Open>()?.0.clone()
}

pub fn toggle(window: &mut Window, cx: &mut App) {
    if view(cx).is_some() {
        return close(window, cx);
    }
    let restore = window.focused(cx);
    let entity = cx.new(|cx| {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(t("shortcuts.search")));
        let events = cx.subscribe(&search, |this: &mut ShortcutsWindow, _, e: &InputEvent, cx| match e {
            InputEvent::Change => cx.notify(),
            InputEvent::Focus => {
                this.capturing = None;
                cx.notify();
            }
            _ => {}
        });
        // A focused control can go away under the keys, which the shell behind would then take.
        let lost = cx.on_focus_lost(window, |this: &mut ShortcutsWindow, window, cx| window.focus(&this.focus, cx));
        ShortcutsWindow {
            focus: cx.focus_handle(),
            restore,
            search,
            capturing: None,
            pending: None,
            back: None,
            scroll: ScrollHandle::new(),
            _events: [events, lost],
        }
    });
    let search = entity.read(cx).search.clone();
    cx.set_global(Open(Some(entity)));
    search.update(cx, |s, cx| s.focus(window, cx));
    cx.refresh_windows();
}

fn close(window: &mut Window, cx: &mut App) {
    let Some(open) = cx.default_global::<Open>().0.take() else { return };
    match open.read(cx).restore.clone() {
        Some(f) => window.focus(&f, cx),
        None => window.blur(cx),
    }
    cx.refresh_windows();
}

impl ShortcutsWindow {
    fn query(&self, cx: &App) -> String {
        self.search.read(cx).value().to_string()
    }

    fn go_back(&self, window: &mut Window, cx: &mut App) {
        if let Some(back) = &self.back {
            window.focus(back, cx);
        }
    }

    fn on_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        let m = k.modifiers;
        let bare = !(m.control || m.platform || m.shift || m.alt);
        if !self.focus.is_focused(window) {
            self.capturing = None;
        }
        if let Some(id) = self.capturing.clone() {
            cx.stop_propagation();
            if k.key == "escape" && bare {
                self.capturing = None;
            } else {
                match keymap::combo_of(&k.key, k.key_char.as_deref(), m.control || m.platform, m.shift, m.alt) {
                    Ok(None) => return,
                    Ok(Some(combo)) => self.offer(id, combo, cx),
                    Err(_) => {
                        self.capturing = None;
                        self.pending = Some(Pending { id, words: t("shortcuts.problem.alt"), replace: None });
                    }
                }
            }
            self.go_back(window, cx);
            cx.notify();
        } else if let Some(back) = reach::tab(e) {
            cx.stop_propagation();
            reach::step(Some(&self.focus), back, window, cx);
        } else if k.key == "escape" && bare {
            cx.stop_propagation();
            if self.pending.take().is_some() {
                self.go_back(window, cx);
            } else if !self.query(cx).is_empty() {
                self.search.update(cx, |s, cx| s.set_value("", window, cx));
            } else {
                // close() reads this entity, which is being updated here.
                window.defer(cx, close);
            }
            cx.notify();
        }
    }

    fn offer(&mut self, id: String, combo: Combo, cx: &mut Context<Self>) {
        self.capturing = None;
        let (rows, _) = commands::rows(cx);
        self.pending = match keymap::clash(&rows, &id, &combo) {
            None => return self.commit(&id, Some(&combo), None, cx),
            Some(Clash::Taken { by }) => Some(Pending {
                id,
                words: tr!(
                    "shortcuts.problem.taken",
                    keys = keys::shown(&combo.to_string()),
                    action = keys::label_text(by)
                ),
                replace: None,
            }),
            Some(Clash::Used { by, id: other }) => Some(Pending {
                id,
                words: tr!(
                    "shortcuts.problem.used",
                    keys = keys::shown(&combo.to_string()),
                    action = keys::label_text(by)
                ),
                replace: Some((combo, other)),
            }),
        };
    }

    fn commit(&mut self, id: &str, combo: Option<&Combo>, replaced: Option<&str>, cx: &mut Context<Self>) {
        let user = keymap::rebind(&commands::user_keys(cx), id, combo, replaced);
        commands::set_user_keys(cx, &user);
        (self.capturing, self.pending) = (None, None);
        cx.notify();
    }

    fn reset(&mut self, ids: &[String], cx: &mut Context<Self>) {
        let user = ids.iter().fold(commands::user_keys(cx), |u, id| keymap::reset(&u, id));
        commands::set_user_keys(cx, &user);
        self.pending = None;
        cx.notify();
    }

    fn row(&self, t_: &Theme, g: usize, i: usize, r: &Row, mine: bool, cx: &mut Context<Self>) -> AnyElement {
        let capturing = r.id.is_some() && self.capturing == r.id;
        let tag = |key: &str| text(t_, FS_11).text_color(t_.accent).child(t(key));
        let mut row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(S_3))
            .gap_y(px(S_2))
            .min_h(px(PREF_CONTROL))
            .child(text(t_, FS_13).flex_1().min_w_0().text_color(t_.text_dim).child(r.label.clone()))
            .when(r.changed, |d| d.child(tag("shortcuts.changed")));
        match &r.id {
            None => {
                row = row
                    .child(sc_kbd(t_, r.key.clone()))
                    .child(text(t_, FS_11).text_color(t_.text_mute).child(t("shortcuts.fixed")));
            }
            Some(id) => {
                let (shown, unset) = match (capturing, r.key.is_empty()) {
                    (true, _) => (t("shortcuts.pressKeys"), false),
                    (false, true) => (t("shortcuts.notSet"), true),
                    (false, false) => (r.key.clone(), false),
                };
                let key_id = SharedString::from(format!("sc-key:{id}"));
                let pick = id.clone();
                let tip = t(if capturing { "shortcuts.captureTip" } else { "shortcuts.changeTip" });
                let key = ScKey::new(key_id, shown, tip).unset(unset).selected(capturing);
                row = row.child(key.on_click(cx.listener(move |this, _, window, cx| {
                    this.back = window.focused(cx).filter(|f| *f != this.focus);
                    (this.capturing, this.pending) = (Some(pick.clone()), None);
                    window.focus(&this.focus, cx);
                    // The frame ends a capture on any click that reaches it.
                    cx.stop_propagation();
                    cx.notify();
                })));
                if capturing {
                    let clear = id.clone();
                    row = row.child(
                        link(("sc-clear", g * 1000 + i), t("shortcuts.clear"))
                            .on_click(cx.listener(move |this, _, _, cx| this.commit(&clear, None, None, cx))),
                    );
                }
                if mine {
                    let reset = id.clone();
                    row = row.child(
                        link(("sc-reset", g * 1000 + i), t("shortcuts.reset"))
                            .on_click(cx.listener(move |this, _, _, cx| this.reset(std::slice::from_ref(&reset), cx))),
                    );
                }
            }
        }
        if let Some(note) = &r.note {
            row = row.child(text(t_, FS_11).w_full().text_color(t_.text_mute).child(note.clone()));
        }
        if let Some(p) = self.pending.as_ref().filter(|p| Some(&p.id) == r.id.as_ref()) {
            let replace = p.replace.is_some();
            row = row.child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(S_2))
                    .px(px(S_3))
                    .py(px(S_1))
                    .border_l(px(BAR))
                    .border_color(t_.accent)
                    .child(text(t_, FS_13).flex_1().text_color(t_.text).child(p.words.clone()))
                    .when(replace, |d| {
                        d.child(button("sc-replace", t("shortcuts.replace")).icon("sync").primary().on_click(
                            cx.listener(|this, _, window, cx| {
                                this.go_back(window, cx);
                                if let Some(Pending { id, replace: Some((combo, other)), .. }) = this.pending.take() {
                                    this.commit(&id, Some(&combo), Some(&other), cx);
                                }
                            }),
                        ))
                    })
                    .child(button("sc-cancel", t("shortcuts.cancel")).on_click(cx.listener(|this, _, window, cx| {
                        this.go_back(window, cx);
                        this.pending = None;
                        cx.notify();
                    }))),
            );
        }
        row.into_any_element()
    }
}

/// Every rebinding of the sheet, or of the plugin `of`, goes at once and nothing brings them back, so it asks first.
fn ask_reset_all(ids: Vec<String>, of: Option<String>, window: &mut Window, cx: &mut Context<ShortcutsWindow>) {
    let (title, body, done) = match of {
        None => (t("shortcuts.resetPage.title"), t("shortcuts.resetPage.body"), t("shortcuts.resetPage.done")),
        Some(name) => (
            tr!("shortcuts.resetPage.titleNamed", name = name.as_str()),
            tr!("shortcuts.resetPage.bodyNamed", name = name.as_str()),
            tr!("shortcuts.resetPage.doneNamed", name = name.as_str()),
        ),
    };
    let choices =
        vec![Choice::danger(t("shortcuts.reset")).icon("undo").hint(body), Choice::plain(t("shortcuts.cancel"))];
    let answer = overlay::confirm(window, cx, title, choices);
    cx.spawn_in(window, async move |this, cx| {
        if answer.recv().await.ok().flatten() == Some(0) {
            let _ = this.update(cx, |this, cx| {
                this.reset(&ids, cx);
                overlay::toast(cx, Toast::info(done));
            });
        }
    })
    .detach();
}

/// `.sc-reset`.
fn link(id: impl Into<ElementId>, label: String) -> Button {
    Button::new(id, label).variant(Variant::Link)
}

/// `.sc-head .btn` and `.sc-problem .btn`.
fn button(id: impl Into<ElementId>, label: String) -> Button {
    Button::new(id, label).variant(Variant::Secondary).size(Size::Pref)
}

impl Render for ShortcutsWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t_ = cx.theme().clone();
        let t_ = &t_;
        let mut context = KeyContext::default();
        context.add(MODAL);
        context.add(reach::OWNS_TAB);
        let (rows, problems) = commands::rows(cx);
        let user = commands::user_keys(cx);
        let query = self.query(cx);
        let all = groups(&rows, &problems, &user, &crate::plugins::navigation::binds());
        let resettable: Vec<String> =
            all.iter().flat_map(|g| &g.rows).filter(|r| r.changed).filter_map(|r| r.id.clone()).collect();
        let shown = filter(all, &query);
        let searching = !query.trim().is_empty();
        let mine = |r: &Row| r.id.as_ref().is_some_and(|id| user.iter().any(|u| &u.id == id));

        let nav = NavButton::new("sc-page-general", t("shortcuts.page.general")).selected(!searching).on_click(
            cx.listener(|this, _, window, cx| {
                this.search.update(cx, |s, cx| s.set_value("", window, cx));
                cx.notify();
            }),
        );

        let cards = shown
            .iter()
            .enumerate()
            .map(|(gi, g)| {
                let changed: Vec<String> = g.rows.iter().filter(|r| r.changed).filter_map(|r| r.id.clone()).collect();
                let reset = g.plugin.clone().filter(|_| !searching && !changed.is_empty()).map(|name| {
                    link(("sc-reset-group", gi), t("shortcuts.resetAll")).icon("undo").on_click(cx.listener(
                        move |_, _, window, cx| ask_reset_all(changed.clone(), Some(name.clone()), window, cx),
                    ))
                });
                let rows: Vec<AnyElement> =
                    g.rows.iter().enumerate().map(|(i, r)| self.row(t_, gi, i, r, mine(r), cx)).collect();
                div()
                    .when(g.wide(), |d| d.w_full())
                    .when(!g.wide(), |d| d.flex_1().min_w(px(prefs_card::CARD_MIN_W)))
                    .child({
                        let card = PrefsCard::new(("sc-group", gi), g.title()).children(rows);
                        match reset {
                            Some(reset) => card.control(reset),
                            None => card,
                        }
                    })
            })
            .collect::<Vec<_>>();
        let head =
            div()
                .flex()
                .items_baseline()
                .justify_between()
                .gap(px(S_3))
                .mb(px(S_3))
                .child(prefs_card::pane_title(t_, t("shortcuts.page.general")))
                .when(!searching && !resettable.is_empty(), |d| {
                    d.child(button("sc-reset-all", t("shortcuts.resetAll")).icon("undo").on_click(
                        cx.listener(move |_, _, window, cx| ask_reset_all(resettable.clone(), None, window, cx)),
                    ))
                });
        let pane = div()
            .id("sc-pane")
            .debug_selector(|| "sc-pane".into())
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .p(px(S_5))
            .child(
                div()
                    .my(px(S_2))
                    .debug_selector(|| "sc-search".into())
                    .child(Field::new("sc-search").input(self.search.clone())),
            )
            .when(shown.is_empty(), |d| d.child(text(t_, FS_12_5).text_color(t_.text_mute).child(t("shortcuts.empty"))))
            .when(!shown.is_empty(), |d| d.child(head).child(div().flex().flex_wrap().gap(px(S_3)).children(cards)));

        let compact = compact::on();
        compact::scrim(div(), 0.)
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(t_.scrim_flat)
            .occlude()
            .id("sc-scrim")
            .on_click(|_, w, cx| close(w, cx))
            .child(reach::dialog(
                &self.focus,
                frame(t_, "shortcuts", t("shortcuts.title"), |w, cx| close(w, cx))
                    .track_focus(&self.focus)
                    .key_context(context)
                    .on_key_down(cx.listener(Self::on_key))
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        if this.capturing.take().is_some() {
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_h_0()
                            .when(!compact, |d| d.child(nav_column("sc-nav", t_).child(nav)))
                            .child(reach::pane(&self.scroll, pane)),
                    )
                    .when(!compact, |d| {
                        d.child(
                            foot(t_).child(
                                Button::new("sc-done", t("shortcuts.done"))
                                    .primary()
                                    .size(Size::Pref)
                                    .on_click(|_, w, cx| close(w, cx)),
                            ),
                        )
                    }),
            ))
    }
}
