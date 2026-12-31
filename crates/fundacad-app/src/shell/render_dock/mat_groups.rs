//! The groups of the library in the Material tab: their headers, the menu on one and the field that names one.

#[cfg(test)]
#[path = "mat_groups_tests.rs"]
mod tests;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::{Escape, Input, InputEvent, InputState};
use serde_json::Value;

use super::mat_tiles::{ABOVE_TILES, HEAD_H, TILE_GAP, TILE_H, TILE_PICTURE};
use super::{mat_library, mat_state};
use crate::i18n::t as t_;
use crate::motion;
use crate::overlay::{self, MenuItem, MenuRow};
use crate::shell::render_dock::CONTROL_R;
use crate::theme::{Rgb, Theme, FS_MICRO, FS_SMALL, S_1, W_SEMIBOLD};
use crate::timeline::rows::Rows;
use crate::ui::look::Control as _;
use crate::ui::{compact, icon, icon_button::IconButton, text};
use crate::viewport::material;
use crate::viewport::material_drop::MaterialCarried;
use crate::viewport::material_groups as groups;
use crate::viewport::Viewport;

/// The shipped group open until one is folded or opened by hand.
const OPEN_FIRST: &str = "metal";
const MORE_ICON: f32 = 14.;
/// Naming a group right after it was made is one undo step with that.
const NAMING: &str = "material-group";

pub(in crate::shell::render_dock) fn label(group: Option<&str>) -> String {
    match group {
        None => t_("render.mat.group.own"),
        Some(g) if groups::SHIPPED.contains(&g) => t_(&format!("render.mat.group.{g}")),
        Some(g) => g.to_string(),
    }
}

/// The group a typed name stands for: one shown under that name, else a new one. Outer None for a blank name, inner
/// None for the materials in no group.
pub(super) fn named(typed: &str, library: &[Value]) -> Option<Option<String>> {
    let typed = typed.split_whitespace().collect::<Vec<_>>().join(" ");
    if typed.is_empty() {
        return None;
    }
    let same = |g: Option<&str>| label(g).to_lowercase() == typed.to_lowercase();
    if same(None) {
        return Some(None);
    }
    let shown = groups::names(library).into_iter().chain(groups::SHIPPED.map(str::to_string));
    Some(Some(shown.into_iter().find(|g| same(Some(g))).unwrap_or(typed)))
}

fn key(group: Option<&str>) -> String {
    format!("mat-group:{}", group.unwrap_or_default())
}

pub(super) fn is_open(group: Option<&str>, cx: &App) -> bool {
    let first = group.is_none_or(|g| g == OPEN_FIRST || !groups::SHIPPED.contains(&g));
    mat_state::is_open(&key(group), first, cx)
}

fn set_open(group: Option<&str>, open: bool, cx: &mut App) {
    mat_state::set_open(&key(group), open, cx);
}

/// How far down the library the row of the `at`th tile of section `of` starts, or its header without one. `sections`
/// are the tiles each shows, 0 for a folded one.
pub(super) fn offset(sections: &[usize], of: usize, at: Option<usize>) -> f32 {
    let head = compact::press(HEAD_H);
    let tall = |tiles: usize| head + tiles.div_ceil(2) as f32 * (TILE_H + TILE_GAP);
    let top: f32 = sections.iter().take(of).map(|n| tall(*n)).sum();
    top + at.map_or(0., |i| head + (i / 2) as f32 * (TILE_H + TILE_GAP))
}

/// How far down the library the group is, or the tile of `id` in it.
fn place(library: &[Value], group: Option<&str>, id: Option<&str>, cx: &App) -> Option<f32> {
    let rows: Vec<&Value> = library.iter().collect();
    let shown = groups::grouped(&rows);
    let of = shown.iter().position(|(g, _)| *g == group)?;
    let at = id.and_then(|id| shown[of].1.iter().position(|m| material::id_of(m) == Some(id)));
    let sections: Vec<usize> = shown.iter().map(|(g, of)| if is_open(*g, cx) { of.len() } else { 0 }).collect();
    Some(offset(&sections, of, at))
}

/// How far the library scrolls so that a tile `y` down it is in sight in `room`, from `now`.
pub(super) fn into_sight(now: f32, y: f32, room: f32) -> f32 {
    if y >= now && y + TILE_PICTURE <= now + room {
        now
    } else if y < now {
        y
    } else {
        (y + TILE_H - room).min(y)
    }
}

/// Scrolls to the tile of `id` where the library, made lower for its fields, no longer shows it.
pub(super) fn keep_in_sight(library: &[Value], id: &str, cx: &App) {
    let Some(m) = library.iter().find(|m| material::id_of(m) == Some(id)) else { return };
    let group = groups::group_of(m);
    let Some(y) = place(library, group, Some(id), cx).filter(|_| is_open(group, cx) && !compact::on()) else { return };
    if let Some(p) = cx.try_global::<mat_library::Pane>() {
        let now = -f32::from(p.scroll.offset().y);
        let room = mat_state::library_height(cx) - ABOVE_TILES + HEAD_H;
        p.scroll.set_offset(point(px(0.), px(-into_sight(now, y, room))));
    }
}

/// Opens the group and scrolls the library to it, or to the tile of `id` in it.
pub(super) fn reveal(vp: &Entity<Viewport>, group: Option<&str>, id: Option<&str>, cx: &mut App) {
    if !is_open(group, cx) {
        set_open(group, true, cx);
    }
    let library = material::library(vp.read(cx).doc());
    let Some(y) = place(&library, group, id, cx) else { return };
    if let Some(p) = cx.try_global::<mat_library::Pane>().filter(|_| !compact::on()) {
        p.scroll.set_offset(point(px(0.), px(-y)));
    }
    cx.refresh_windows();
}

struct Renaming {
    group: String,
    before: String,
    input: Entity<InputState>,
    _events: Subscription,
}

#[derive(Default)]
struct Rename(Option<Renaming>);

impl Global for Rename {}

fn renaming<'a>(group: Option<&str>, cx: &'a App) -> Option<&'a Renaming> {
    cx.try_global::<Rename>()?.0.as_ref().filter(|r| Some(r.group.as_str()) == group)
}

#[cfg(test)]
pub(super) fn input(cx: &App) -> Option<Entity<InputState>> {
    cx.try_global::<Rename>()?.0.as_ref().map(|r| r.input.clone())
}

/// Puts a field in the place of the group's name.
pub(super) fn rename(vp: &Entity<Viewport>, group: &str, window: &mut Window, cx: &mut App) {
    let before = label(Some(group));
    let input = cx.new(|cx| InputState::new(window, cx).default_value(before.clone()));
    let viewport = vp.clone();
    let events = window.subscribe(&input, cx, move |_, e: &InputEvent, _, cx| {
        if matches!(e, InputEvent::PressEnter { .. } | InputEvent::Blur) {
            commit(&viewport, cx);
        }
    });
    input.update(cx, |i, cx| {
        i.focus(window, cx);
        i.select_all(window, cx);
    });
    cx.set_global(Rename(Some(Renaming { group: group.to_string(), before, input, _events: events })));
    cx.refresh_windows();
}

pub(super) fn forget(cx: &mut App) {
    if cx.try_global::<Rename>().is_some_and(|r| r.0.is_some()) {
        cx.global_mut::<Rename>().0 = None;
        cx.refresh_windows();
    }
}

/// Closes the field once its group is gone.
pub(super) fn prune(library: &[Value], cx: &mut App) {
    let gone = |r: &Renaming| !library.iter().any(|m| groups::group_of(m) == Some(r.group.as_str()));
    if cx.try_global::<Rename>().and_then(|r| r.0.as_ref()).is_some_and(gone) {
        forget(cx);
    }
}

fn commit(vp: &Entity<Viewport>, cx: &mut App) {
    let Some(r) = cx.default_global::<Rename>().0.take() else { return };
    cx.refresh_windows();
    let typed = r.input.read(cx).value().to_string();
    let to = named(&typed, &material::library(vp.read(cx).doc()));
    if let Some(to) = to.filter(|to| typed != r.before && to.as_deref() != Some(r.group.as_str())) {
        let (from, into) = (r.group.clone(), to.clone());
        let open = is_open(Some(&r.group), cx);
        let put = move |d: &mut material::Doc| {
            groups::rename_group(d, &from, into.as_deref());
            Ok(())
        };
        if mat_library::edit(vp, Some(NAMING), "render.mat.group.rename", put, cx) && open {
            reveal(vp, to.as_deref(), None, cx);
        }
    }
    vp.update(cx, |v, _| v.close_step());
}

/// Moves `ids` to `group`, or out of theirs, and shows them there.
pub(super) fn put(vp: &Entity<Viewport>, ids: Vec<String>, group: Option<String>, cx: &mut App) {
    let library = material::library(vp.read(cx).doc());
    let stays = |m: &&Value| groups::group_of(m) == group.as_deref();
    let there = library.iter().filter(stays).filter_map(material::id_of).collect::<Vec<_>>();
    if ids.iter().all(|id| there.contains(&id.as_str())) {
        return;
    }
    let to = group.clone();
    let moved = move |d: &mut material::Doc| {
        groups::set_group(d, &ids, to.as_deref());
        Ok(())
    };
    mat_library::edit(vp, None, "render.mat.group.move", moved, cx);
}

/// Puts `ids` into a group of their own and asks for its name.
pub(super) fn make(vp: &Entity<Viewport>, ids: Vec<String>, window: &mut Window, cx: &mut App) {
    let name = groups::fresh_name(&material::library(vp.read(cx).doc()), &t_("render.mat.group.new"));
    let to = name.clone();
    let made = move |d: &mut material::Doc| {
        groups::set_group(d, &ids, Some(&to));
        Ok(())
    };
    vp.update(cx, |v, _| v.close_step());
    if mat_library::edit(vp, Some(NAMING), "render.mat.group.make", made, cx) {
        reveal(vp, Some(&name), None, cx);
        rename(vp, &name, window, cx);
    }
}

/// The groups `ids` can go to, with a new one last.
pub(super) fn move_rows(vp: &Entity<Viewport>, ids: &[String], cx: &App) -> Vec<MenuRow> {
    let library = material::library(vp.read(cx).doc());
    let picked = library.iter().filter(|m| material::id_of(m).is_some_and(|id| ids.iter().any(|x| x == id)));
    let from: Vec<Option<&str>> = picked.map(groups::group_of).collect();
    let row = |group: Option<String>| {
        let all_in = from.iter().all(|g| *g == group.as_deref());
        let (vp, ids) = (vp.clone(), ids.to_vec());
        let mut item = MenuItem::call(label(group.as_deref()), move |_, cx| put(&vp, ids.clone(), group.clone(), cx));
        item.checked = Some(all_in);
        MenuRow::Item(item)
    };
    let mut rows = vec![row(None)];
    rows.extend(groups::names(&library).into_iter().map(|g| row(Some(g))));
    let (vp, ids) = (vp.clone(), ids.to_vec());
    let new = MenuItem::call(t_("render.mat.group.newAsk"), move |window, cx| make(&vp, ids.clone(), window, cx));
    rows.extend([MenuRow::Separator, MenuRow::Item(new.icon("plus"))]);
    rows
}

/// `ids` are the materials it shows, the ones a search leaves out are not touched.
fn menu(vp: &Entity<Viewport>, group: Option<&str>, ids: &[String]) -> Vec<MenuRow> {
    let all = ids.to_vec();
    let pick = MenuItem::call(t_("render.mat.group.pick"), move |_, cx| {
        mat_library::set_picks(Rows { anchor: all.first().cloned(), keys: all.clone() }, cx)
    });
    let mut rows = vec![MenuRow::Item(pick.icon("select-all"))];
    if let Some(g) = group {
        let (v, name) = (vp.clone(), g.to_string());
        let item = MenuItem::call(t_("render.mat.group.rename"), move |window, cx| rename(&v, &name, window, cx));
        rows.push(MenuRow::Item(item.icon("text")));
        let (v, all) = (vp.clone(), ids.to_vec());
        let item = MenuItem::call(t_("render.mat.group.dissolve"), move |_, cx| put(&v, all.clone(), None, cx));
        rows.push(MenuRow::Item(item.icon("ungroup")));
    } else {
        let (v, all) = (vp.clone(), ids.to_vec());
        let item = MenuItem::call(t_("render.mat.group.newAsk"), move |window, cx| make(&v, all.clone(), window, cx));
        rows.push(MenuRow::Item(item.icon("group")));
    }
    let (v, all, name) = (vp.clone(), ids.to_vec(), label(group));
    let export = MenuItem::call(t_("render.mat.export"), move |window, cx| {
        mat_library::export(&v, Some((all.clone(), name.clone())), window, cx)
    });
    let (v, all) = (vp.clone(), ids.to_vec());
    let delete =
        MenuItem::call(t_("render.mat.delete"), move |window, cx| mat_library::delete(&v, all.clone(), window, cx));
    rows.extend([
        MenuRow::Item(export.icon("export")),
        MenuRow::Separator,
        MenuRow::Item(delete.icon("trash").danger()),
    ]);
    rows
}

/// The line over a group's tiles. A search shows what it finds in every group, so `fold` is off then.
pub(super) fn header(
    t: &Theme,
    vp: &Entity<Viewport>,
    group: Option<&str>,
    ids: Vec<String>,
    fold: bool,
    cx: &App,
) -> AnyElement {
    let open = !fold || is_open(group, cx);
    let name = group.map_or("rd-ungrouped".to_string(), |g| format!("rd-group-{g}"));
    let id = SharedString::from(name.clone());
    let (selector, more_name) = (name.clone(), format!("more-{name}"));
    let owned = group.map(str::to_string);
    let (lit, ring) = (t.accent_tint_2, t.accent);
    let title = match renaming(group, cx) {
        Some(r) => {
            let before = r.before.clone();
            let input = r.input.clone();
            div()
                .debug_selector(|| "rd-group-name".into())
                .flex_1()
                .min_w_0()
                .rounded(px(CONTROL_R))
                .squircle()
                .bg(t.field_bg)
                // Note: Blur commits, so the old name goes back in first.
                .capture_action(move |_: &Escape, window, cx| {
                    input.update(cx, |i, cx| i.set_value(before.clone(), window, cx));
                    window.blur(cx);
                    cx.stop_propagation();
                })
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    Input::new(&r.input)
                        .appearance(false)
                        .bordered(false)
                        .focus_bordered(false)
                        .text_size(px(FS_SMALL)),
                )
        }
        None => div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(S_1))
            .child(text(t, FS_SMALL).truncate().font_weight(W_SEMIBOLD).child(label(group)))
            .child(text(t, FS_MICRO).flex_none().text_color(t.text_mute).child(ids.len().to_string())),
    };
    let editing = renaming(group, cx).is_some();
    let (more_vp, more_group, more_ids) = (vp.clone(), owned.clone(), ids.clone());
    let more = IconButton::new(SharedString::from(more_name), "more")
        .card()
        .size(MORE_ICON)
        .title(t_("items.more.tip"))
        .on_click(move |e, window, cx| {
            cx.stop_propagation();
            overlay::open_menu(window, cx, e.position(), menu(&more_vp, more_group.as_deref(), &more_ids))
        });
    let (menu_vp, menu_group, menu_ids) = (vp.clone(), owned.clone(), ids);
    let (drop_vp, drop_group) = (vp.clone(), owned.clone());
    let el = div()
        .id(id.clone())
        .debug_selector(move || selector)
        .h(px(compact::press(HEAD_H)))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(S_1))
        .border_1()
        .border_color(Rgb::TRANSPARENT)
        .rounded(px(CONTROL_R))
        .squircle()
        .drag_over::<MaterialCarried>(move |s, _, _, _| s.bg(lit).border_color(ring))
        .on_drop(move |c: &MaterialCarried, _, cx| {
            let picks = mat_library::picks(cx);
            let ids = if picks.has(&c.id) { picks.keys } else { vec![c.id.clone()] };
            put(&drop_vp, ids, drop_group.clone(), cx)
        })
        .on_mouse_down(MouseButton::Right, move |e, window, cx| {
            cx.stop_propagation();
            overlay::open_menu(window, cx, e.position, menu(&menu_vp, menu_group.as_deref(), &menu_ids))
        })
        .when(fold, |d| d.child(icon(if open { "caretDown" } else { "caretRight" }, 12., t.text_mute)))
        .child(title)
        .child(more)
        .when(fold && !editing, |d| {
            d.tab_index(0)
                .cursor_pointer()
                .focus_visible(move |s| s.border_color(ring))
                .on_click(move |_, _, cx| set_open(owned.as_deref(), !open, cx))
        });
    motion::hover_wash(id, el, motion::Wash::bg(t.hover_wash)).into_any_element()
}
