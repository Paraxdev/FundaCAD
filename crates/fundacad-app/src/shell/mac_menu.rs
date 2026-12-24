//! The macOS menu bar's app and Window menus. File, Edit, View and Help stay in the window's own title bar, as on the other systems.

use gpui::{actions, App, KeyBinding, Menu, MenuItem};

use crate::commands::Run;
use crate::files;
use crate::i18n::{t, tr};

actions!(funda, [Quit, Hide, HideOthers, ShowAll, Minimize, Zoom]);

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
    relabel(cx);
}

/// Writes the menu again in the language in use.
pub fn relabel(cx: &mut App) {
    cx.set_menus(menus());
}

pub(super) fn menus() -> Vec<Menu> {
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
    vec![app, window]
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
