//! The keys on a saved environment's tile: F2 opens a field for its name, Delete asks to remove it.

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::{Escape, InputEvent, InputState};

use super::{custom_env, row};
use crate::i18n::t as t_;
use crate::motion::Transition;
use crate::overlay::{self, Toast};
use crate::theme::Theme;
use crate::ui::tokens::focus_inset;
use crate::ui::{field, tooltip};
use crate::viewport::{env_library, Viewport};

struct Renaming {
    name: String,
    input: Entity<InputState>,
    back: Option<FocusHandle>,
    _events: Subscription,
}

#[derive(Default)]
struct Names {
    tiles: Vec<(String, FocusHandle)>,
    renaming: Option<Renaming>,
}

impl Global for Names {}

fn tiles(cx: &App) -> &[(String, FocusHandle)] {
    cx.try_global::<Names>().map_or(&[], |n| &n.tiles)
}

/// Gives every saved look's tile a focus of its own, and closes the field once its look is gone.
pub(super) fn prepare(cx: &mut App) {
    let mut old = std::mem::take(&mut cx.default_global::<Names>().tiles);
    let mut now = Vec::new();
    for s in env_library::shown() {
        let kept = old.iter().position(|(n, _)| *n == s.name).map(|i| old.swap_remove(i).1);
        now.push((s.name, kept.unwrap_or_else(|| cx.focus_handle().tab_stop(true))));
    }
    let names = cx.global_mut::<Names>();
    if names.renaming.as_ref().is_some_and(|r| now.iter().all(|(n, _)| *n != r.name)) {
        names.renaming = None;
    }
    names.tiles = now;
}

/// `tile` answering to the keys once it is clicked or reached with Tab.
pub(super) fn keyed(tile: Transition<Stateful<Div>>, t: &Theme, name: &str, cx: &App) -> Transition<Stateful<Div>> {
    let focus = tiles(cx).iter().find(|(n, _)| n == name).map(|(_, f)| f.clone());
    let (ring, name) = (vec![focus_inset(t)], name.to_string());
    tile.when_some(focus, |d, f| d.track_focus(&f))
        .focus_visible(move |s| s.shadow(ring))
        .tooltip(tooltip::text(t_("render.saved.howto")))
        .on_key_down(move |ev: &KeyDownEvent, window, cx| {
            if ev.keystroke.key == "f2" && !ev.keystroke.modifiers.modified() {
                cx.stop_propagation();
                start(&name, window, cx);
            }
        })
}

/// Delete on the tile that has the keys, false when none has them.
pub(super) fn delete_focused(vp: &Entity<Viewport>, window: &mut Window, cx: &mut App) -> bool {
    let name = tiles(cx).iter().find(|(_, f)| f.is_focused(window)).map(|(n, _)| n.clone());
    let asks = name.is_some();
    if let Some(name) = name {
        custom_env::ask_delete(vp, name, window, cx);
    }
    asks
}

/// The tile that takes the keys when the one of `name`, which has them, goes away.
pub(super) fn beside(name: &str, window: &Window, cx: &App) -> Option<FocusHandle> {
    let all = tiles(cx);
    let at = all.iter().position(|(n, f)| n == name && f.is_focused(window))?;
    all.get(at + 1).or_else(|| all.get(at.checked_sub(1)?)).map(|(_, f)| f.clone())
}

/// Opens the field for the look `name`.
pub(super) fn start(name: &str, window: &mut Window, cx: &mut App) {
    let back = window.focused(cx);
    let input = cx.new(|cx| InputState::new(window, cx).default_value(name.to_string()));
    let events = window.subscribe(&input, cx, move |_, e: &InputEvent, window, cx| match e {
        InputEvent::PressEnter { .. } => finish(true, window, cx),
        InputEvent::Blur => finish(false, window, cx),
        _ => {}
    });
    input.update(cx, |i, cx| {
        i.focus(window, cx);
        i.select_all(window, cx);
    });
    let renaming = Renaming { name: name.to_string(), input, back, _events: events };
    cx.default_global::<Names>().renaming = Some(renaming);
    cx.refresh_windows();
}

/// Takes the field away and with `back` returns the keys, which after a blur have gone elsewhere on purpose.
fn close(back: bool, window: &mut Window, cx: &mut App) -> Option<Renaming> {
    let r = cx.default_global::<Names>().renaming.take()?;
    if let Some(f) = r.back.as_ref().filter(|_| back) {
        window.focus(f, cx);
    }
    cx.refresh_windows();
    Some(r)
}

fn finish(back: bool, window: &mut Window, cx: &mut App) {
    let Some(r) = close(back, window, cx) else { return };
    let typed: String = r.input.read(cx).value().trim().chars().take(env_library::MAX_NAME).collect();
    if typed.is_empty() {
        overlay::toast(cx, Toast::error(t_("render.saved.needsName")));
        return;
    }
    let Some(dir) = env_library::dir().filter(|_| typed != r.name) else { return };
    match env_library::rename(&dir, &r.name, &typed) {
        Ok(to) => {
            for (name, _) in cx.global_mut::<Names>().tiles.iter_mut().filter(|(n, _)| *n == r.name) {
                name.clone_from(&to);
            }
        }
        Err(why) => {
            log::warn!("the environment was not renamed: {why}");
            overlay::toast(cx, Toast::error(t_("render.saved.failed")));
        }
    }
    env_library::forget_shown();
}

pub(super) fn field(t: &Theme, cx: &App) -> Option<AnyElement> {
    let r = cx.try_global::<Names>()?.renaming.as_ref()?;
    let field = div()
        .debug_selector(|| "rd-env-name".into())
        .w_full()
        .capture_action(|_: &Escape, window, cx| {
            cx.stop_propagation();
            close(true, window, cx);
        })
        .child(field::boxed(t, &r.input));
    Some(row(t, t_("render.name.rename"), field, None))
}
