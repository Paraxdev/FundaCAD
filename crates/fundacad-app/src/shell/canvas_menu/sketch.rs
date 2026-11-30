//! The sketch's right click menu on the shared overlay menu, the rows sketch::menu decides.

use gpui::*;

use super::tidy;
use crate::commands;
use crate::overlay::{self, MenuItem, MenuRow};
use crate::sketch::menu::Entry;
use crate::viewport::{SketchMenu, Viewport};

pub(super) fn open(v: &Entity<Viewport>, e: &SketchMenu, window: &mut Window, cx: &mut App) {
    let rows = e.rows.iter().map(|r| row(v, r, cx)).collect();
    overlay::open_menu(window, cx, e.at, tidy(rows));
}

fn row(v: &Entity<Viewport>, entry: &Entry, cx: &App) -> MenuRow {
    if *entry == Entry::Separator {
        return MenuRow::Separator;
    }
    let (v, run) = (v.clone(), entry.clone());
    let mut item = MenuItem::call(entry.label(), move |_, cx| v.update(cx, |v, cx| v.sketch_menu_run(&run, cx)));
    item.hint = entry.command().and_then(|id| commands::hint(cx, id));
    item.checked = entry.checked();
    MenuRow::Item(item.disabled(!entry.enabled()))
}
