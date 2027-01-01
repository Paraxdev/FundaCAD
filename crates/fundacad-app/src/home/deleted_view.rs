//! Deleting a document from Home, and the list it goes to.

use std::path::{Path, PathBuf};

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::deleted::{self, Deleted};
use super::list::{display_name, folder_label, Entry};
use super::{ago, card, card_line, card_w, doc_picture, empty_line, now, thumbs, State};
use crate::files::recent;
use crate::i18n::{t, tr};
use crate::overlay::{self, Choice, MenuItem, MenuRow, Toast};
use crate::shell::modal::button;
use crate::theme::{Theme, FS_BODY, FS_MICRO, S_2, S_3};
use crate::ui::{icon_button, reach, tooltip};

/// Reads the list again, without what is too old for it.
pub(super) fn refresh(cx: &mut App) {
    let Some(dir) = deleted::dir() else { return };
    cx.spawn(async move |cx| {
        let read = cx.background_spawn(async move {
            deleted::sweep(&dir, now());
            deleted::list(&dir)
        });
        let list = read.await;
        cx.update(|cx| {
            cx.global_mut::<State>().deleted = list;
            cx.refresh_windows();
        });
    })
    .detach();
}

/// Lists the folder shown again.
fn reread(cx: &mut App) {
    if let Some(dir) = cx.global::<State>().folder.clone() {
        super::show_folder(cx, Some(dir));
    }
    refresh(cx);
}

fn failed(cx: &mut App, key: &str, name: &str, e: std::io::Error) {
    log::warn!("{key} {name}: {e}");
    overlay::toast(cx, Toast::error(tr!(key, name = name, why = e.to_string())));
}

/// A picture is found by the path of its document, so it is stored again where that went.
fn carry_picture(to: &Path, pic: Option<Vec<u8>>) {
    if let (Some(dir), Some(pic), Some(taken)) = (thumbs::dir(), pic, thumbs::stamp(to)) {
        if let Err(e) = thumbs::put(&dir, to, &pic, taken) {
            log::warn!("no picture of {}: {e}", to.display());
        }
    }
}

fn picture_of(path: &Path) -> Option<Vec<u8>> {
    thumbs::picture_of(thumbs::dir().as_deref(), path)
}

/// Moves the document at `path` to the list.
pub(super) fn delete(path: PathBuf, name: String, cx: &mut App) {
    if crate::files::current(cx).is_some_and(|f| f.read(cx).is_at(&path)) {
        return overlay::toast(cx, Toast::warning(tr!("home.deleted.isOpen", name = name)));
    }
    let Some(dir) = deleted::dir() else { return };
    let opened_at = recent::list(cx).into_iter().find(|r| r.path == path).map(|r| r.opened_at);
    cx.spawn(async move |cx| {
        let from = path.clone();
        let done = cx.background_spawn(async move {
            let pic = picture_of(&from);
            let done = deleted::take(&dir, &from, opened_at, now())?;
            carry_picture(&done.file, pic);
            Ok::<_, std::io::Error>(done)
        });
        let done = done.await;
        cx.update(|cx| match done {
            Ok(d) => {
                recent::forget(cx, &path);
                reread(cx);
                let undo = move |_: &mut Window, cx: &mut App| restore(d.clone(), cx);
                let toast = Toast::info(tr!("home.deleted.done", name = name.clone())).with_action(
                    "undo",
                    t("command.undo"),
                    undo,
                );
                overlay::toast(cx, toast);
            }
            Err(e) => failed(cx, "home.deleted.failed", &name, e),
        });
    })
    .detach();
}

fn drop_row(d: &Deleted, cx: &mut App) {
    cx.global_mut::<State>().deleted.retain(|o| o != d);
    cx.refresh_windows();
}

pub(super) fn restore(d: Deleted, cx: &mut App) {
    drop_row(&d, cx);
    cx.spawn(async move |cx| {
        let from = d.clone();
        let done = cx.background_spawn(async move {
            let pic = picture_of(&from.file);
            let other = dirs::document_dir().or_else(dirs::home_dir);
            let to = deleted::restore(&from, other.as_deref())?;
            carry_picture(&to, pic);
            Ok::<_, std::io::Error>(to)
        });
        let done = done.await;
        cx.update(|cx| {
            match done {
                Ok(to) => {
                    if let Some(at) = d.from.opened_at {
                        recent::put_back(cx, &to, at);
                    }
                    let folder = to.parent().map(|p| p.display().to_string()).unwrap_or_default();
                    let line = tr!("home.deleted.restored", name = display_name(&to), folder = folder);
                    overlay::toast(cx, Toast::info(line));
                }
                Err(e) => failed(cx, "home.deleted.restoreFailed", &display_name(&d.file), e),
            }
            reread(cx);
        });
    })
    .detach();
}

/// Asks first, as nothing brings it back.
fn forget(d: Deleted, window: &mut Window, cx: &mut App) {
    let choices = vec![
        Choice::danger(t("home.deleted.forever")).icon("trash").hint(t("home.deleted.foreverHint")),
        Choice::plain(t("common.cancel")),
    ];
    let ask = tr!("home.deleted.foreverAsk", name = display_name(&d.file));
    let answer = overlay::confirm(window, cx, ask, choices);
    cx.spawn(async move |cx| {
        if answer.recv().await.ok().flatten() != Some(0) {
            return;
        }
        cx.update(|cx| {
            drop_row(&d, cx);
            if let Err(e) = deleted::forget(&d) {
                failed(cx, "home.deleted.failed", &display_name(&d.file), e);
            }
            refresh(cx);
        });
    })
    .detach();
}

/// The list as Home's cards, to be searched like the other documents.
pub(super) fn entries(cx: &App) -> Vec<Entry> {
    let entry = |d: &Deleted| Entry {
        path: d.file.clone(),
        name: display_name(&d.file),
        folder: d.from.path.as_deref().map(folder_label).unwrap_or_default(),
        opened_at: None,
        edited_at: thumbs::stamp(&d.file).and_then(|s| s.mtime_ms),
        missing: false,
    };
    cx.global::<State>().deleted.iter().map(entry).collect()
}

pub(super) fn row(path: PathBuf, name: String) -> Option<MenuRow> {
    deleted::dir()?;
    let item = MenuItem::call(t("home.menu.delete"), move |_, cx| delete(path.clone(), name.clone(), cx));
    Some(MenuRow::Item(item.icon("trash").danger()))
}

pub(super) fn tile(th: &Theme, i: usize, e: &Entry, d: Deleted, pic: Option<std::sync::Arc<Image>>, now: u64) -> Div {
    let (back, gone, in_menu) = (d.clone(), d.clone(), d.clone());
    let forever = t("home.deleted.forever");
    let buttons = div()
        .flex()
        .items_center()
        .gap(px(S_2))
        .px(px(S_3))
        .pt(px(S_2))
        .child(reach::reached(
            ("home-restore", i),
            button(th, ("home-restore", i), t("home.versions.restore"), false, true)
                .debug_selector(move || format!("home-restore-{i}"))
                .on_click(move |_, _, cx| restore(back.clone(), cx)),
        ))
        .child(div().flex_1())
        .child(reach::reached(
            ("home-forever", i),
            icon_button(th, ("home-forever", i), "trash", 28., 14., th.error)
                .debug_selector(move || format!("home-forever-{i}"))
                .tooltip(tooltip::text(forever))
                .on_click(move |_, window, cx| forget(gone.clone(), window, cx)),
        ));
    let (kind, when) = ago(now, d.deleted_at);
    let el = card(th, ("home-deleted", i))
        .w(px(card_w()))
        .cursor_default()
        .when_some(d.from.path.as_ref(), |c, p| c.tooltip(tooltip::text(p.display().to_string())))
        .child(doc_picture(th, pic))
        .child(card_line(th, FS_BODY).child(e.name.clone()))
        .child(card_line(th, FS_MICRO).child(e.folder.clone()))
        .child(card_line(th, FS_MICRO).child(tr!("home.deleted.when", kind = kind, when = when)))
        .child(buttons)
        .on_mouse_down(MouseButton::Right, move |ev, window, cx| {
            let (back, gone) = (in_menu.clone(), in_menu.clone());
            let forever = MenuItem::call(t("home.deleted.forever"), move |window, cx| forget(gone.clone(), window, cx));
            let rows = vec![
                MenuRow::Item(MenuItem::call(t("home.versions.restore"), move |_, cx| restore(back.clone(), cx))),
                MenuRow::Item(forever.icon("trash").danger()),
            ];
            overlay::open_menu(window, cx, ev.position, rows);
            cx.stop_propagation();
        });
    div().child(el)
}

/// What the list says above its cards.
pub(super) fn note(th: &Theme) -> Div {
    empty_line(th, tr!("home.deleted.note", days = deleted::KEEP_DAYS))
}
