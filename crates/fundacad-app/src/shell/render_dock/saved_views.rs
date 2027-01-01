//! The Camera tab's Saved views: the views kept in the document, each a row that goes there.

#[cfg(test)]
#[path = "saved_views_tests.rs"]
mod tests;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::{Escape, Input, InputEvent, InputState};

use super::{action_chip, chips, section as rows_under, CONTROL_R};
use crate::i18n::t as t_;
use crate::motion;
use crate::overlay::{self, MenuItem, MenuRow, Toast};
use crate::theme::{Theme, FS_SMALL, S_1, S_2};
use crate::ui::look::Control as _;
use crate::ui::tokens::focus_inset;
use crate::ui::{compact, icon_button::IconButton, text};
use crate::viewport::cameras::{as_name, Saved};
use crate::viewport::Viewport;

const ROW_H: f32 = 24.;
const MORE_ICON: f32 = 14.;

struct Renaming {
    id: String,
    before: String,
    input: Entity<InputState>,
    _events: Subscription,
}

#[derive(Default)]
struct Views {
    rows: Vec<(String, FocusHandle)>,
    renaming: Option<Renaming>,
}

impl Global for Views {}

/// Gives every row a focus of its own, and closes the name's field once its view is gone.
pub(super) fn prepare(vp: &Entity<Viewport>, cx: &mut App) {
    let shown = vp.read(cx).saved_cameras();
    let mut old = std::mem::take(&mut cx.default_global::<Views>().rows);
    let mut rows = Vec::new();
    for s in &shown {
        let kept = old.iter().position(|(id, _)| *id == s.id).map(|i| old.swap_remove(i).1);
        rows.push((s.id.clone(), kept.unwrap_or_else(|| cx.focus_handle().tab_stop(true))));
    }
    let views = cx.global_mut::<Views>();
    if views.renaming.as_ref().is_some_and(|r| shown.iter().all(|s| s.id != r.id)) {
        views.renaming = None;
    }
    views.rows = rows;
}

pub(super) fn forget(cx: &mut App) {
    if cx.has_global::<Views>() {
        *cx.global_mut::<Views>() = Views::default();
    }
}

fn told(done: Result<(), String>, cx: &mut App) {
    if let Err(why) = done {
        overlay::toast(cx, Toast::error(why));
    }
}

/// Delete on the row that has the keys, false when none has them.
pub(super) fn delete_focused(vp: &Entity<Viewport>, window: &mut Window, cx: &mut App) -> bool {
    let rows = cx.try_global::<Views>().map_or(&[][..], |v| &v.rows);
    let Some(at) = rows.iter().position(|(_, f)| f.is_focused(window)) else { return false };
    let id = rows[at].0.clone();
    let next = rows.get(at + 1).or_else(|| rows.get(at.checked_sub(1)?)).map(|(_, f)| f.clone());
    let done = vp.update(cx, |v, cx| v.delete_camera(&id, cx));
    if let Some(f) = next.filter(|_| done.is_ok()) {
        window.focus(&f, cx);
    }
    told(done, cx);
    true
}

/// Puts a field in the place of the view's name.
fn rename(vp: &Entity<Viewport>, id: &str, before: &str, window: &mut Window, cx: &mut App) {
    let input = cx.new(|cx| InputState::new(window, cx).default_value(before.to_string()));
    let viewport = vp.clone();
    let events = window.subscribe(&input, cx, move |_, e: &InputEvent, window, cx| match e {
        InputEvent::PressEnter { .. } => finish(&viewport, true, window, cx),
        InputEvent::Blur => finish(&viewport, false, window, cx),
        _ => {}
    });
    input.update(cx, |i, cx| {
        i.focus(window, cx);
        i.select_all(window, cx);
    });
    let renaming = Renaming { id: id.to_string(), before: before.to_string(), input, _events: events };
    cx.default_global::<Views>().renaming = Some(renaming);
    cx.refresh_windows();
}

/// Takes the field away, `back` gives its row the keys.
fn close(back: bool, window: &mut Window, cx: &mut App) -> Option<Renaming> {
    let views = cx.default_global::<Views>();
    let r = views.renaming.take()?;
    let row = views.rows.iter().find(|(id, _)| *id == r.id).map(|(_, f)| f.clone());
    if let Some(f) = row.filter(|_| back) {
        window.focus(&f, cx);
    }
    cx.refresh_windows();
    Some(r)
}

fn finish(vp: &Entity<Viewport>, back: bool, window: &mut Window, cx: &mut App) {
    let Some(r) = close(back, window, cx) else { return };
    match as_name(&r.input.read(cx).value()) {
        None => overlay::toast(cx, Toast::error(t_("render.cameras.needsName"))),
        Some(name) if name == r.before => {}
        Some(name) => told(vp.update(cx, |v, cx| v.rename_camera(&r.id, name, cx)), cx),
    }
}

fn menu(vp: &Entity<Viewport>, view: &Saved) -> Vec<MenuRow> {
    let (v, id) = (vp.clone(), view.id.clone());
    let update = MenuItem::call(t_("render.cameras.update"), move |_, cx| {
        told(v.update(cx, |v, cx| v.update_camera(&id, cx)), cx)
    });
    let (v, id, name) = (vp.clone(), view.id.clone(), view.name.clone());
    let named = MenuItem::call(t_("render.rename.action"), move |window, cx| rename(&v, &id, &name, window, cx));
    let (v, id) = (vp.clone(), view.id.clone());
    let delete = MenuItem::call(t_("render.delete.action"), move |_, cx| {
        told(v.update(cx, |v, cx| v.delete_camera(&id, cx)), cx)
    });
    vec![
        MenuRow::Item(update.icon("camera")),
        MenuRow::Item(named.icon("text")),
        MenuRow::Separator,
        MenuRow::Item(delete.icon("trash").danger()),
    ]
}

fn name_field(t: &Theme, input: &Entity<InputState>) -> Div {
    div()
        .debug_selector(|| "rd-view-name".into())
        .flex_1()
        .min_w_0()
        .rounded(px(CONTROL_R))
        .squircle()
        .bg(t.field_bg)
        .capture_action(|_: &Escape, window, cx| {
            cx.stop_propagation();
            close(true, window, cx);
        })
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(Input::new(input).appearance(false).bordered(false).focus_bordered(false).text_size(px(FS_SMALL)))
}

fn row(t: &Theme, vp: &Entity<Viewport>, view: &Saved, shown: bool, cx: &App) -> AnyElement {
    let views = cx.try_global::<Views>();
    let focus = views.and_then(|v| v.rows.iter().find(|(id, _)| *id == view.id)).map(|(_, f)| f.clone());
    let editing = views.and_then(|v| v.renaming.as_ref()).filter(|r| r.id == view.id).map(|r| r.input.clone());
    let id = SharedString::from(format!("rd-view-{}", view.id));
    let (selector, more_id) = (id.to_string(), format!("{id}-more"));
    let (menu_vp, more_vp, view_menu, view_more) = (vp.clone(), vp.clone(), view.clone(), view.clone());
    let more = IconButton::new(SharedString::from(more_id), "more")
        .card()
        .size(MORE_ICON)
        .title(t_("items.more.tip"))
        .on_click(move |e, window, cx| {
            cx.stop_propagation();
            overlay::open_menu(window, cx, e.position(), menu(&more_vp, &view_more))
        });
    let typing = editing.is_some();
    let name = match editing {
        Some(input) => name_field(t, &input).into_any_element(),
        None => text(t, FS_SMALL)
            .flex_1()
            .min_w_0()
            .truncate()
            .when(shown, |d| d.text_color(t.accent_hot))
            .child(view.name.clone())
            .into_any_element(),
    };
    let ring = vec![focus_inset(t)];
    let el = div()
        .id(id.clone())
        .debug_selector(move || selector)
        .h(px(compact::press(ROW_H)))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(S_1))
        .pl(px(S_2))
        .rounded(px(CONTROL_R))
        .squircle()
        .on_mouse_down(MouseButton::Right, move |e, window, cx| {
            cx.stop_propagation();
            overlay::open_menu(window, cx, e.position, menu(&menu_vp, &view_menu))
        })
        .child(name)
        .child(more)
        .when(!typing, |d| {
            let (go, go_id) = (vp.clone(), view.id.clone());
            let (keys, key_view) = (vp.clone(), view.clone());
            d.when_some(focus, |d, f| d.track_focus(&f))
                .cursor_pointer()
                .focus_visible(move |s| s.shadow(ring))
                .on_click(move |_, _, cx| {
                    go.update(cx, |v, cx| v.visit_camera(&go_id, cx));
                    cx.refresh_windows();
                })
                .on_key_down(move |ev, window, cx| {
                    if ev.keystroke.key == "f2" && !ev.keystroke.modifiers.modified() {
                        cx.stop_propagation();
                        rename(&keys, &key_view.id, &key_view.name, window, cx);
                    }
                })
        });
    motion::row_bg(id, el, shown, t.hover_wash, t.accent_tint_2).into_any_element()
}

pub(super) fn section(t: &Theme, vp: &Entity<Viewport>, cx: &App) -> AnyElement {
    let v = vp.read(cx);
    let (views, shown) = (v.saved_cameras(), v.cameras_shown());
    let save_vp = vp.clone();
    let save = action_chip(t, "rd-view-save", ("camera", t.text_dim), t_("render.cameras.save"), true)
        .on_click(move |_, _, cx| told(save_vp.update(cx, |v, cx| v.save_camera(cx)), cx));
    let mut rows = Vec::new();
    if !views.is_empty() {
        let list = views.iter().map(|s| row(t, vp, s, shown.contains(&s.id), cx));
        rows.push(div().flex().flex_col().children(list).into_any_element());
    }
    rows.push(chips([save]).into_any_element());
    rows_under(t, "render.cameras.title", rows)
}
