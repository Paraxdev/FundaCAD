//! Escape for what the panels hold: the picked History and Items rows, their menus and a value being typed.
//! It is a binding, which runs before any key listener, so a panel's own listener never hears it.

use std::cell::Cell;

use gpui::*;

use super::Shell;
use crate::commands::MODAL;

thread_local! {
    static ESC_KEPT: Cell<bool> = const { Cell::new(false) };
}

/// Whether the Escape being dispatched closed a menu. GPUI runs every interceptor even after one stopped the key, so
/// the panels that close on Escape ask this first.
pub(super) fn escape_kept() -> bool {
    ESC_KEPT.get()
}

pub(super) fn keep_escape(cx: &mut App) {
    ESC_KEPT.set(true);
    cx.defer(|_| ESC_KEPT.set(false));
}

fn plain_escape(k: &Keystroke) -> bool {
    k.key == "escape" && !k.modifiers.modified()
}

impl Shell {
    /// Closes the topmost open menu or list of the panels, true when there was one.
    pub(super) fn escape_menu(&mut self, stack: &[KeyContext], typing: bool, cx: &mut Context<Self>) -> bool {
        if stack.iter().any(|c| c.contains(MODAL)) {
            return false;
        }
        let closed = self.timeline.menu.take().is_some()
            || (!self.view_ctl.items_hidden && self.items.close_menu())
            // A press elsewhere leaves a choice list open, so a field focused since then answers first.
            || (!typing && self.close_choice(cx));
        if closed {
            cx.notify();
        }
        closed
    }

    /// Drops every row picked in the panels and the selected light, as FundaCAD 1's Escape did.
    pub(super) fn clear_picked(&mut self, cx: &mut Context<Self>) {
        self.timeline.rows = Default::default();
        self.items.selection = Default::default();
        self.viewport.update(cx, |v, cx| {
            if v.selected_light().is_some() {
                v.select_light(None, cx);
            }
        });
        cx.notify();
    }

    /// Escape in a value field: the field is dropped, so the blur that follows enters nothing, and the next draw makes
    /// it again with the stored value.
    pub(super) fn field_escape(&mut self, k: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !plain_escape(k) {
            return false;
        }
        let held = self.fields.iter().find(|(_, f)| f.input.focus_handle(cx).is_focused(window));
        let Some(key) = held.map(|(k, _)| k.clone()) else { return false };
        self.fields.remove(&key);
        self.forget_problem(&key);
        if super::ref_image::calibrates(&key) {
            self.viewport.update(cx, |v, cx| v.cancel_calibrate(cx));
        }
        window.focus(&self.focus, cx);
        cx.notify();
        true
    }
}

#[cfg(test)]
#[path = "panel_keys_tests.rs"]
mod tests;
