//! The macOS menu bar's app menu. File, Edit, View and Help stay in the window's own title bar, as on the other systems.

use gpui::{actions, App, KeyBinding, Menu, MenuItem};

use crate::commands::Run;
use crate::files;
use crate::i18n::{t, tr};

actions!(funda, [Quit]);

pub fn install(cx: &mut App) {
    // Closing the only window quits, as there is no way to open it again.
    cx.set_quit_mode(gpui::QuitMode::LastWindowClosed);
    cx.on_action(|_: &Quit, cx| quit(cx));
    cx.on_quit_request(may_quit);
    cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
    relabel(cx);
}

/// Writes the menu again in the language in use.
pub fn relabel(cx: &mut App) {
    cx.set_menus(menus());
}

pub(super) fn menus() -> Vec<Menu> {
    let name = "FundaCAD 2";
    vec![Menu::new(name).items([
        MenuItem::action(tr!("menu.help.about", name = name), Run::new("about")),
        MenuItem::action(t("menu.help.checkUpdates"), Run::new("check-updates")),
        MenuItem::separator(),
        MenuItem::action(t("menu.edit.preferences"), Run::new("preferences")),
        MenuItem::separator(),
        MenuItem::action(tr!("menu.app.quit", name = name), Quit),
    ])]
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
