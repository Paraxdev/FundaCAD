//! Layouts the person named, and the way back to the default, in the View menu and the command search.

use std::cell::RefCell;

use gpui::*;
use gpui_kit::component::input::{InputEvent, InputState};
use serde_json::{json, Value};

use super::super::{modal, Shell};
use super::host::view_rows;
use super::{now, save, Layout};
use crate::commands::{self, Group};
use crate::i18n::{self, tr, Label};
use crate::overlay::{toast, MenuItem, MenuRow, Toast};
use crate::settings;
use crate::theme::{Theme, FS_BODY, S_1, S_2};
use crate::ui::{compact, field, icon_button::IconButton, text, Control as _};

pub(crate) const KEY: &str = "shell.layouts";
const MAX_NAME: usize = 40;

#[derive(Clone, Debug, PartialEq)]
struct Named {
    name: String,
    look: Look,
}

/// The layout, and whether Items and History are shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::shell) struct Look {
    layout: Layout,
    items: bool,
    history: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self { layout: Layout::default(), items: true, history: true }
    }
}

fn clean(name: &str) -> Option<String> {
    let name: String = name.trim().chars().take(MAX_NAME).collect();
    Some(name.trim_end().to_string()).filter(|n| !n.is_empty())
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn list() -> Vec<Named> {
    let mut out: Vec<Named> = Vec::new();
    for saved in settings::read::<Vec<Value>>(KEY).unwrap_or_default() {
        let Some(name) = saved.get("name").and_then(Value::as_str).and_then(clean) else { continue };
        if out.iter().any(|n| same(&n.name, &name)) {
            continue;
        }
        let shown = |key| saved.get(key).and_then(Value::as_bool).unwrap_or(true);
        let layout = saved.get("layout").map(Layout::read).unwrap_or_default();
        out.push(Named { name, look: Look { layout, items: shown("items"), history: shown("history") } });
    }
    out
}

fn store(list: &[Named], cx: &mut App) {
    let entry = |n: &Named| json!({"name": n.name, "layout": n.look.layout.write(), "items": n.look.items, "history": n.look.history});
    match list {
        [] => settings::remove(&[KEY]),
        _ => settings::write(KEY, &list.iter().map(entry).collect::<Vec<_>>()),
    }
    register_named(cx);
}

thread_local! {
    /// The command of each place in the list. A place keeps its id, only its label changes.
    static IDS: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
    static SHELL: RefCell<Option<WeakEntity<Shell>>> = const { RefCell::new(None) };
}

fn id(i: usize) -> &'static str {
    IDS.with_borrow_mut(|ids| {
        while ids.len() <= i {
            ids.push(format!("layout-{}", ids.len() + 1).leak());
        }
        ids[i]
    })
}

/// One command per saved layout, so the search finds each by its name.
fn register_named(cx: &mut App) {
    for (i, n) in list().into_iter().enumerate() {
        let label = Label::Text(tr!("layout.saved", name = n.name).into());
        commands::register(cx, id(i), label, Group::View, move |window, cx| {
            if let Some(n) = list().get(i) {
                wear(n.look, window, cx);
            }
        });
        commands::set_enabled(cx, id(i), move |_| !compact::on() && list().len() > i);
    }
}

fn shell(cx: &mut App, run: impl FnOnce(&mut Shell, &mut Context<Shell>)) {
    if let Some(s) = SHELL.with_borrow(Clone::clone) {
        let _ = s.update(cx, run);
    }
}

fn wear(look: Look, window: &mut Window, cx: &mut App) {
    save(look.layout);
    shell(cx, |s, cx| {
        s.view_ctl.show_cards(look.items, look.history);
        cx.notify();
    });
    window.refresh();
}

pub(in crate::shell) fn install(me: WeakEntity<Shell>, cx: &mut App) {
    SHELL.set(Some(me));
    commands::register(cx, "layout-save", Label::Key("layout.save"), Group::View, |window, cx| {
        shell(cx, |s, cx| s.ask_layout_name(window, cx));
    });
    commands::register(cx, "layout-reset", Label::Key("layout.reset"), Group::View, |window, cx| {
        let mut before = None;
        shell(cx, |s, _| before = Some(s.look_now()));
        let Some(before) = before.filter(|b| *b != Look::default()) else { return };
        wear(Look::default(), window, cx);
        let undo = move |window: &mut Window, cx: &mut App| wear(before, window, cx);
        toast(cx, Toast::info(i18n::t("layout.reset.done")).with_action("undo", i18n::t("command.undo"), undo));
    });
    for id in ["layout-save", "layout-reset"] {
        commands::set_enabled(cx, id, |_| !compact::on());
    }
    register_named(cx);
}

/// The View menu's part about the layout, nothing on a phone, which has its own.
pub(crate) fn menu_rows(cx: &App) -> Vec<MenuRow> {
    if compact::on() {
        return vec![];
    }
    let look = SHELL.with_borrow(Clone::clone).and_then(|s| s.read_with(cx, |s, _| s.look_now()).ok());
    let mut rows: Vec<MenuRow> = list()
        .into_iter()
        .map(|n| {
            let mut item = MenuItem::call(n.name, move |window, cx| wear(n.look, window, cx));
            item.checked = Some(look == Some(n.look));
            MenuRow::Item(item)
        })
        .collect();
    if !rows.is_empty() {
        rows.push(MenuRow::Separator);
    }
    let save = MenuItem::command(cx, "layout-save");
    let label = format!("{}…", save.label);
    rows.push(MenuRow::Item(save.label(label)));
    let reset = MenuItem::command(cx, "layout-reset").disabled(look == Some(Look::default()));
    let layouts = [MenuRow::Submenu { label: i18n::t("layout.saved.title").into(), rows }, MenuRow::Item(reset)];
    view_rows().into_iter().chain(layouts).collect()
}

/// The open question for a name.
pub(in crate::shell) struct Dialog {
    name: Entity<InputState>,
    focus: FocusHandle,
    restore: Option<FocusHandle>,
    _typed: Subscription,
}

impl Shell {
    pub(in crate::shell) fn look_now(&self) -> Look {
        let (items, history) = self.view_ctl.cards_shown();
        Look { layout: now(), items, history }
    }

    fn ask_layout_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.naming_layout.is_some() {
            return;
        }
        let list = list();
        let worn = list.iter().find(|n| n.look == self.look_now()).map(|n| n.name.clone());
        let free = || {
            (1..)
                .map(|n| tr!("layout.save.suggested", n = n))
                .find(|name| list.iter().all(|n| !same(&n.name, name)))
                .unwrap_or_default()
        };
        let suggested = worn.unwrap_or_else(free);
        let name = cx.new(|cx| InputState::new(window, cx).default_value(suggested));
        let typed = cx.subscribe_in(&name, window, |this, _, e: &InputEvent, window, cx| match e {
            InputEvent::PressEnter { .. } => this.save_layout(window, cx),
            _ => cx.notify(),
        });
        let restore = window.focused(cx);
        name.update(cx, |i, cx| {
            i.focus(window, cx);
            i.select_all(window, cx);
        });
        self.naming_layout = Some(Dialog { name, focus: cx.focus_handle(), restore, _typed: typed });
        cx.notify();
    }

    fn close_layout_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = self.naming_layout.take() else { return };
        window.focus(d.restore.as_ref().unwrap_or(&self.focus), cx);
        cx.notify();
    }

    fn save_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self.naming_layout.as_ref().and_then(|d| clean(&d.name.read(cx).value())) else { return };
        let new = Named { name, look: self.look_now() };
        let mut all = list();
        match all.iter_mut().find(|n| same(&n.name, &new.name)) {
            Some(old) => *old = new.clone(),
            None => all.push(new.clone()),
        }
        store(&all, cx);
        self.close_layout_name(window, cx);
        toast(cx, Toast::info(tr!("layout.save.done", name = new.name)));
    }

    pub(in crate::shell) fn layout_dialog(&self, t: &Theme, cx: &mut Context<Self>) -> Option<Div> {
        let d = self.naming_layout.as_ref()?;
        let list = list();
        let typed = clean(&d.name.read(cx).value());
        let taken = typed.as_ref().is_some_and(|name| list.iter().any(|n| same(&n.name, name)));
        let name = modal::row(t, i18n::t("params.column.name"), field::boxed(t, &d.name));
        let saved = list.iter().enumerate().map(|(i, n)| {
            let gone = n.name.clone();
            let bin = IconButton::new(("layout-delete", i), "trash")
                .title(tr!("layout.delete", name = n.name.clone()))
                .card()
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    // The button goes with its row, the keys stay with the dialog.
                    if let Some(d) = &this.naming_layout {
                        window.focus(&d.focus, cx);
                    }
                    let mut all = self::list();
                    let Some(at) = all.iter().position(|n| n.name == gone) else { return };
                    let old = all.remove(at);
                    store(&all, cx);
                    let undo = move |_: &mut Window, cx: &mut App| {
                        let mut all = self::list();
                        if all.iter().all(|n| !same(&n.name, &old.name)) {
                            all.insert(at.min(all.len()), old.clone());
                            store(&all, cx);
                        }
                    };
                    let said = Toast::info(tr!("layout.delete.done", name = gone.clone()));
                    toast(cx, said.with_action("undo", i18n::t("command.undo"), undo));
                    cx.notify();
                }));
            div()
                .flex()
                .items_center()
                .gap(px(S_1))
                .child(text(t, FS_BODY).flex_1().min_w_0().truncate().child(n.name.clone()))
                .child(div().debug_selector(move || format!("layout-delete-{i}")).child(bin))
        });
        let body = div()
            .flex()
            .flex_col()
            .gap(px(S_2))
            .child(name)
            .children((!list.is_empty()).then(|| modal::note(t, i18n::t("layout.saved.title"))))
            .children(saved);
        let cancel = modal::button(t, "layout-cancel", i18n::t("common.cancel"), false, true)
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.close_layout_name(window, cx)));
        let label = i18n::t(if taken { "shortcuts.replace" } else { "command.save" });
        let ready = typed.is_some();
        let keep = modal::button(t, "layout-keep", label, true, ready).on_click(cx.listener(
            move |this, _: &ClickEvent, window, cx| {
                if ready {
                    this.save_layout(window, cx);
                }
            },
        ));
        let me = cx.weak_entity();
        let buttons = vec![cancel.into_any_element(), keep.into_any_element()];
        Some(modal::modal(t, &d.focus, i18n::t("layout.save"), body, buttons, move |window, cx| {
            let _ = me.update(cx, |s, cx| s.close_layout_name(window, cx));
        }))
    }
}

#[cfg(test)]
#[path = "saved_tests.rs"]
mod tests;
