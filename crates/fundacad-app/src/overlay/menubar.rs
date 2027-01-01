//! The title bar's File, Edit, View and Help menus, FundaCAD 1's app/menubarDef.ts and shell/MenuBar.vue.

use std::cell::RefCell;

use gpui::*;

use super::menu::{At, OpenMenu};
use super::{handle, MenuItem, MenuRow, Overlay};
use crate::files;
use crate::i18n::{t, tr};
use crate::motion::{self, mix};
use crate::theme::{Rgb, Theme, FS_BODY, R_MD, S_4};
use crate::ui::text;

const TITLES: [&str; 4] = ["menu.file", "menu.edit", "menu.view", "menu.help"];
const RECENT_SHOWN: usize = 15;

thread_local! {
    /// Where each title was drawn last frame, the bar menu opens under it.
    static PLACED: RefCell<[Bounds<Pixels>; 4]> = RefCell::new([Bounds::default(); 4]);
}

pub fn count() -> usize {
    TITLES.len()
}

/// Where the menu of title `i` opens, in window coordinates.
pub fn anchor(i: usize) -> Point<Pixels> {
    PLACED.with(|p| p.borrow().get(i).map_or_else(Point::default, |b| b.bottom_left() + point(px(0.), px(6.))))
}

fn item(cx: &App, id: &str) -> MenuRow {
    MenuRow::Item(MenuItem::command(cx, id))
}

fn recent_rows(cx: &App) -> Vec<MenuRow> {
    let list = files::recent::list(cx);
    if list.is_empty() {
        return vec![MenuRow::Item(MenuItem::call(t("menu.file.noRecent"), |_, _| {}).disabled(true))];
    }
    let mut rows: Vec<MenuRow> = list
        .into_iter()
        .take(RECENT_SHOWN)
        .map(|r| {
            let name = r.path.file_name().map_or_else(|| r.path.display().to_string(), |n| n.to_string_lossy().into());
            let path = r.path;
            MenuRow::Item(MenuItem::call(name, move |window, cx| files::open_recent_path(path.clone(), window, cx)))
        })
        .collect();
    rows.push(MenuRow::Separator);
    rows.push(MenuRow::Item(MenuItem::call(t("menu.file.clearRecent"), |_, cx| files::recent::clear(cx))));
    rows
}

/// A plugin's row, left out while its plugin is off, as FundaCAD 1's contributed rows go with their capability.
fn plugin_rows(cx: &App, ids: &[&str]) -> Vec<MenuRow> {
    let rows: Vec<MenuRow> = ids
        .iter()
        .filter(|id| crate::commands::registered(cx, id) && crate::commands::enabled(cx, id))
        .map(|id| item(cx, id).label_more())
        .collect();
    if rows.is_empty() {
        return rows;
    }
    std::iter::once(MenuRow::Separator).chain(rows).collect()
}

/// The rows of each menu, read again every time one opens. FundaCAD 1's order, with FundaCAD 2's own rows beside
/// the ones they sit with.
pub fn menus(cx: &App) -> [Vec<MenuRow>; 4] {
    let views = ["front", "back", "left", "right", "top", "bottom", "iso"];
    let mut file = vec![
        item(cx, "home").relabel(t("menu.file.home")),
        MenuRow::Separator,
        item(cx, "new"),
        item(cx, "open").label_more(),
        MenuRow::Submenu { label: t("menu.file.openRecent").into(), rows: recent_rows(cx) },
        MenuRow::Separator,
        item(cx, "import").relabel(t("menu.file.importMesh")),
        item(cx, "insert-document").label_more(),
        item(cx, "insert-reference-image").label_more(),
        MenuRow::Separator,
        item(cx, "save"),
        item(cx, "save-as").label_more(),
        MenuRow::Separator,
        item(cx, "export").label_more(),
        item(cx, "check-links"),
    ];
    file.extend(plugin_rows(cx, &["import-onshape"]));
    file.extend(plugin_rows(cx, &["open-in-slicer", "update-in-slicer", "send-to-printer", "printer-camera"]));
    let mut edit = vec![
        item(cx, "undo"),
        item(cx, "redo"),
        MenuRow::Separator,
        item(cx, "delete"),
        item(cx, "suppress"),
        MenuRow::Separator,
        item(cx, "materials"),
        item(cx, "palette"),
        item(cx, "preferences").label_more(),
    ];
    edit.extend(plugin_rows(cx, &["parameter-setup"]));
    [
        file,
        edit,
        std::iter::once(item(cx, "fit"))
            .chain([item(cx, "reset-camera"), MenuRow::Separator])
            .chain(views.iter().map(|id| item(cx, id)))
            .chain(crate::plugins::spacemouse::view_rows(cx))
            .chain(crate::shell::layout::menu_rows(cx))
            .collect(),
        vec![
            item(cx, "shortcut-help"),
            item(cx, "manual"),
            item(cx, "accessibility-manual"),
            item(cx, "first-bracket"),
            MenuRow::Separator,
            item(cx, "report-problem").label_more(),
            item(cx, "suggest-idea"),
            item(cx, "issues"),
            item(cx, "console"),
            MenuRow::Separator,
            item(cx, "check-updates"),
            item(cx, "about"),
        ],
    ]
}

/// A title as shown and in English.
pub type Title = (SharedString, SharedString);

/// Each menu's place in the bar, its title and its rows with the command each runs, those of its submenus among them.
pub fn rows_of(cx: &App) -> Vec<(usize, Title, Vec<(SharedString, Option<SharedString>)>)> {
    fn flat(rows: Vec<MenuRow>, out: &mut Vec<(SharedString, Option<SharedString>)>) {
        for row in rows {
            match row {
                MenuRow::Item(i) => out.push(match i.run {
                    super::menu::Run::Command(id) => (i.label, Some(id)),
                    super::menu::Run::Call(_) => (i.label, None),
                }),
                MenuRow::Submenu { label, rows } => {
                    out.push((label, None));
                    flat(rows, out);
                }
                MenuRow::Separator | MenuRow::Back => {}
            }
        }
    }
    let read = |(i, (key, rows)): (usize, (&str, Vec<MenuRow>))| {
        let mut out = Vec::new();
        flat(rows, &mut out);
        (i, (t(key).into(), crate::i18n::english(key, &[]).into()), out)
    };
    TITLES.into_iter().zip(menus(cx)).enumerate().map(read).collect()
}

/// The four menus as one, each a submenu.
pub fn menus_in_one(cx: &App) -> Vec<MenuRow> {
    TITLES.into_iter().zip(menus(cx)).map(|(title, rows)| MenuRow::Submenu { label: t(title).into(), rows }).collect()
}

trait More {
    fn label_more(self) -> Self;
    fn relabel(self, label: String) -> Self;
}

impl More for MenuRow {
    /// FundaCAD 1 ends a row that opens a dialog with an ellipsis.
    fn label_more(self) -> Self {
        match self {
            MenuRow::Item(i) => {
                let label = format!("{}…", i.label);
                MenuRow::Item(i.label(label))
            }
            other => other,
        }
    }

    fn relabel(self, label: String) -> Self {
        match self {
            MenuRow::Item(i) => MenuRow::Item(i.label(label)),
            other => other,
        }
    }
}

impl Overlay {
    pub(super) fn open_bar(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(rows) = menus(cx).into_iter().nth(i) else { return };
        self.open_menu(OpenMenu::new(rows, At::Bar(i)), window, cx);
    }

    fn open_bar_index(&self) -> Option<usize> {
        match self.menu.as_ref()?.at {
            At::Bar(i) => Some(i),
            At::Point(_) => None,
        }
    }
}

/// The four titles for the title bar.
pub fn menubar(t: &Theme, cx: &App) -> Div {
    let open = handle(cx).and_then(|o| o.read(cx).open_bar_index());
    let mut bar = div().flex().items_center();
    for (i, label) in TITLES.into_iter().enumerate() {
        let hover = t.raised;
        let wash = t.accent_wash;
        let el = text(t, FS_BODY)
            .id(label)
            .relative()
            .h(px(20.))
            .px(px(S_4))
            .mx(px(1.))
            .flex()
            .items_center()
            .rounded(px(R_MD))
            .squircle()
            .child(tr!(label))
            .child(
                canvas(move |bounds, _, _| PLACED.with(|p| p.borrow_mut()[i] = bounds), |_, _, _, _| {})
                    .absolute()
                    .size_full(),
            )
            .on_mouse_down(MouseButton::Left, move |e, window, cx| {
                let Some(overlay) = handle(cx) else { return };
                overlay.update(cx, |o, cx| {
                    if o.closed_by.take() == Some((i, e.position)) {
                        return;
                    }
                    if o.open_bar_index() == Some(i) {
                        o.close_menu(window, cx);
                    } else {
                        o.open_bar(i, window, cx);
                    }
                });
            })
            .on_mouse_move(move |_, window, cx| {
                let Some(overlay) = handle(cx) else { return };
                overlay.update(cx, |o, cx| {
                    if o.open_bar_index().is_some_and(|at| at != i) {
                        o.open_bar(i, window, cx);
                    }
                });
            });
        let el = motion::hover(("bar-lit", i), el, move |d, m| {
            d.bg(mix(mix(Rgb::TRANSPARENT, hover, m.hover * (1. - m.on)), wash, m.on))
        });
        bar = bar.child(el.on(open == Some(i)));
    }
    bar
}
