//! The macOS menu bar: the app and Window menus, with the title bar's File, Edit, View and Help and the rail's tools
//! between them. The title bar keeps its own, as on the other systems.

use std::fmt::Write as _;
use std::rc::Rc;
use std::time::Duration;

use gpui::{actions, Action, App, BorrowAppContext as _, Global, KeyBinding, Menu, MenuItem, SharedString, Window};

use crate::commands::{self, Run};
use crate::files;
use crate::i18n::{t, tr};
use crate::overlay::{self, MenuRow, RowRun};

actions!(funda, [Quit, Hide, HideOthers, ShowAll, Minimize, Zoom]);
// macOS greys a row only when nothing listens to its action, whatever the row itself says, so nothing listens to this.
actions!(funda, [Unavailable]);

/// `Run` without the command's key: macOS would show a bound one beside the row, and press it where the window let the
/// key pass, as it does a letter typed in a field.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = funda, no_json)]
pub struct Pick(pub SharedString);

/// Runs a row that is no command, as a recent file, by its place in `Bar::calls`.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = funda, no_json)]
pub struct PickRow(pub usize);

type Call = Rc<dyn Fn(&mut Window, &mut App)>;

/// Present only where the system draws the menu bar.
#[derive(Default)]
struct Bar {
    calls: Vec<Call>,
    /// The rows as last handed to the system, to leave its menus alone while nothing in them changed.
    shown: String,
    waiting: bool,
}

impl Global for Bar {}

/// The app menu holds these on macOS.
const APP_ROWS: [&str; 3] = ["preferences", "check-updates", "about"];
const SETTLE: Duration = Duration::from_millis(250);

pub fn install(cx: &mut App) {
    // Closing the only window quits, as there is no way to open it again.
    cx.set_quit_mode(gpui::QuitMode::LastWindowClosed);
    cx.on_action(|_: &Quit, cx| quit(cx));
    cx.on_quit_request(may_quit);
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-m", Minimize, None),
    ]);
    cx.set_global(Bar::default());
    refresh(cx);
}

/// Reads the menus again soon, once for all that changes meanwhile.
pub fn soon(cx: &mut App) {
    if cx.try_global::<Bar>().is_none_or(|b| b.waiting) {
        return;
    }
    cx.global_mut::<Bar>().waiting = true;
    cx.spawn(async move |cx| {
        cx.background_executor().timer(SETTLE).await;
        cx.update(|cx| {
            cx.global_mut::<Bar>().waiting = false;
            refresh(cx);
        });
    })
    .detach();
}

fn refresh(cx: &mut App) {
    let mut native = Native { cx, calls: Vec::new(), shown: String::new() };
    let menus = menus(&mut native);
    let Native { calls, shown, .. } = native;
    let changed = cx.update_global(|bar: &mut Bar, _| {
        bar.calls = calls;
        let changed = bar.shown != shown;
        bar.shown = shown;
        changed
    });
    if changed {
        cx.set_menus(menus);
    }
}

pub fn on_pick(pick: &Pick, window: &mut Window, cx: &mut App) {
    if !commands::held_back(&Run(pick.0.clone()), window, cx) {
        super::numpad::drop_draft();
        commands::run(&pick.0, window, cx);
    }
}

pub fn on_pick_row(pick: &PickRow, window: &mut Window, cx: &mut App) {
    let call = cx.try_global::<Bar>().and_then(|b| b.calls.get(pick.0).cloned());
    if let Some(call) = call.filter(|_| !commands::held_back(&Run::new(""), window, cx)) {
        call(window, cx);
    }
}

struct Native<'a> {
    cx: &'a App,
    calls: Vec<Call>,
    shown: String,
}

impl Native<'_> {
    fn rows(&mut self, rows: Vec<MenuRow>) -> Vec<MenuItem> {
        let mut out: Vec<MenuItem> = Vec::new();
        for row in rows {
            match row {
                MenuRow::Item(i) if matches!(&i.run, RowRun::Command(id) if APP_ROWS.contains(&id.as_ref())) => {}
                MenuRow::Item(i) => out.push(self.item(i)),
                MenuRow::Submenu { label, rows } => out.push(MenuItem::submenu(self.menu(label, rows))),
                MenuRow::Separator if matches!(out.last(), None | Some(MenuItem::Separator)) => {}
                MenuRow::Separator => out.push(MenuItem::separator()),
                MenuRow::Back => {}
            }
        }
        if matches!(out.last(), Some(MenuItem::Separator)) {
            out.pop();
        }
        out
    }

    fn menu(&mut self, label: SharedString, rows: Vec<MenuRow>) -> Menu {
        let _ = writeln!(self.shown, "{label} {{");
        let menu = Menu::new(label).items(self.rows(rows));
        self.shown.push_str("}\n");
        menu
    }

    fn item(&mut self, i: overlay::MenuItem) -> MenuItem {
        let (off, checked) = (i.disabled, i.checked == Some(true));
        let _ = writeln!(self.shown, "{} {off} {checked} {:?}", i.label, i.hint);
        let item = match i.run {
            _ if off => MenuItem::action(i.label, Unavailable),
            RowRun::Command(id) if commands::keyed_everywhere(self.cx, &id) => MenuItem::action(i.label, Run(id)),
            RowRun::Command(id) => MenuItem::action(i.label, Pick(id)),
            RowRun::Call(call) => {
                self.calls.push(call);
                MenuItem::action(i.label, PickRow(self.calls.len() - 1))
            }
        };
        item.checked(checked).disabled(off)
    }
}

/// The title bar's menus and the tools as rows, Help last.
fn shared(cx: &App) -> Vec<MenuRow> {
    let mut menus = overlay::menus_in_one(cx);
    let tools = MenuRow::Submenu { label: commands::Group::Tools.label(), rows: super::rail_menu::tool_rows(cx) };
    menus.insert(menus.len() - 1, tools);
    menus
}

fn menus(native: &mut Native) -> Vec<Menu> {
    let name = "FundaCAD 2";
    let app = Menu::new(name).items([
        MenuItem::action(tr!("menu.help.about", name = name), Run::new("about")),
        MenuItem::action(t("menu.help.checkUpdates"), Run::new("check-updates")),
        MenuItem::separator(),
        MenuItem::action(t("menu.edit.preferences"), Run::new("preferences")),
        MenuItem::separator(),
        MenuItem::action(tr!("menu.app.hide", name = name), Hide),
        MenuItem::action(t("menu.app.hideOthers"), HideOthers),
        MenuItem::action(t("menu.app.showAll"), ShowAll),
        MenuItem::separator(),
        MenuItem::action(tr!("menu.app.quit", name = name), Quit),
    ]);
    // GPUI's macOS crate knows this menu by its name, a new language goes there too.
    let window = Menu::new(t("menu.window"))
        .items([MenuItem::action(t("menu.window.minimize"), Minimize), MenuItem::action(t("menu.window.zoom"), Zoom)]);
    let _ = writeln!(native.shown, "{} {}", app.items.len(), t("menu.app.hideOthers"));
    let shared = shared(native.cx).into_iter().filter_map(|row| match row {
        MenuRow::Submenu { label, rows } => Some(native.menu(label, rows)),
        _ => None,
    });
    let mut menus: Vec<Menu> = std::iter::once(app).chain(shared).collect();
    menus.insert(menus.len() - 1, window);
    menus
}

fn quit(cx: &mut App) {
    // A window's own action is still running here, so its handle cannot be updated yet.
    cx.defer(|cx| {
        if may_quit(cx) {
            cx.quit();
        }
    });
}

/// Asks about unsaved changes first, the window then closes itself and takes the app with it. A hidden or minimized
/// window comes up for the question.
fn may_quit(cx: &mut App) -> bool {
    let Some(files) = files::current(cx) else { return true };
    let Some(window) = cx.active_window().or_else(|| cx.windows().first().copied()) else { return true };
    let asked = window.update(cx, |_, window, cx| {
        let may = files::should_close(&files, window, cx);
        if !may {
            cx.activate(true);
            window.activate_window();
        }
        may
    });
    asked.unwrap_or(true)
}

#[cfg(test)]
#[path = "mac_menu_tests.rs"]
mod tests;
