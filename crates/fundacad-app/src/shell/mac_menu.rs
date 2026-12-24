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

/// Asks about unsaved changes first, the window then closes itself and takes the app with it.
fn quit(cx: &mut App) {
    let Some(files) = files::current(cx) else { return cx.quit() };
    // A window's own action is still running here, so its handle cannot be updated yet.
    cx.defer(move |cx| {
        let window = cx.active_window().or_else(|| cx.windows().first().copied());
        let may = window
            .and_then(|w| w.update(cx, |_, window, cx| files::should_close(&files, window, cx)).ok())
            .unwrap_or(true);
        if may {
            cx.quit();
        }
    });
}

#[cfg(test)]
#[path = "mac_menu_tests.rs"]
mod tests;
