//! Delete and Escape for what the panels hold: the picked History and Items rows, their menus and a value being typed.
//! Both keys are bindings, which run before any key listener, so a panel's own listener never hears them.

use std::cell::Cell;

use gpui::*;

use super::items;
use super::timeline::Act;
use super::Shell;
use crate::commands::{register, Group, MODAL};
use crate::i18n::Label;
use crate::selection::Pick;
use crate::viewport::Viewport;

thread_local! {
    static KEY_KEPT: Cell<bool> = const { Cell::new(false) };
}

/// Whether the key being dispatched closed a menu or went into the number pad. GPUI runs every interceptor even after
/// one stopped the key, so the others ask this first.
pub(super) fn key_kept() -> bool {
    KEY_KEPT.get()
}

pub(super) fn keep_key(cx: &mut App) {
    KEY_KEPT.set(true);
    cx.defer(|_| KEY_KEPT.set(false));
}

fn plain_escape(k: &Keystroke) -> bool {
    k.key == "escape" && !k.modifiers.modified()
}

/// Replaces the viewport's delete, which knows nothing of the panels.
pub(super) fn install(viewport: &Entity<Viewport>, shell: WeakEntity<Shell>, cx: &mut App) {
    let v = viewport.clone();
    register(cx, "delete", Label::Key("menu.edit.delete"), Group::Edit, move |window, cx| {
        if shell.update(cx, |s, cx| s.history_menu_act(Act::Delete, window, cx)).unwrap_or(false) {
            return;
        }
        if super::render_dock::delete_picked(&v, window, cx) || v.update(cx, |v, cx| v.delete_in_editor(cx)) {
            return;
        }
        if shell.update(cx, |s, cx| s.delete_items_picked(window, cx)).unwrap_or(false) {
            return;
        }
        if v.update(cx, |v, cx| v.delete_selected_light(cx) || v.delete_selected_prop(cx)) {
            let _ = shell.update(cx, |s, cx| s.drop_history_picks(cx));
            return;
        }
        let _ = shell.update(cx, |s, cx| s.delete_faces_picked(cx) || s.delete_history_picked(window, cx));
    });
}

impl Shell {
    /// A running tool keeps the panels' rows from Delete, as FundaCAD 1's toolBusy, and the home page covers them.
    fn delete_waits(&self, cx: &App) -> bool {
        crate::home::is_shown(cx) || self.viewport.read(cx).running().is_some_and(|r| !r.ambient)
    }

    /// After Delete took something else: a held key repeats, and must not go on to the step picked earlier.
    fn drop_history_picks(&mut self, cx: &mut Context<Self>) {
        self.timeline.rows = Default::default();
        cx.notify();
    }

    fn drop_history_after_items(&mut self, cx: &mut Context<Self>) {
        if self.items.selection.keys.is_empty() {
            self.drop_history_picks(cx);
        }
    }

    /// True when the Items tree has the keys and a picked row, whether or not that row can be deleted.
    pub(super) fn delete_items_picked(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let keys = self.items.selection.keys.clone();
        if keys.is_empty() || !self.items.has_keys(window) || self.delete_waits(cx) {
            return false;
        }
        let lights = crate::items::light_targets(&keys, None);
        let props = crate::items::prop_targets(&keys, None);
        let (steps, bodies, elements) = crate::items::delete_targets(&keys);
        if steps.is_empty() && bodies.is_empty() && elements.is_empty() {
            if !lights.is_empty() || !props.is_empty() {
                self.act(items::Act::DeleteStaged(None), window, cx);
            }
            self.drop_history_after_items(cx);
        } else {
            let delete = move |s: &mut Self, cx: &mut Context<Self>| {
                s.delete_rows_of_items(keys, lights, props, cx);
                s.drop_history_after_items(cx);
            };
            self.ask_delete(&steps, delete, window, cx);
        }
        cx.notify();
        true
    }

    /// The faces picked in the view go before any History step, as in FundaCAD 1. True when a face is picked.
    fn delete_faces_picked(&mut self, cx: &mut Context<Self>) -> bool {
        let v = self.viewport.read(cx);
        let picks = v.whole_faces(&v.selection().picks);
        if !picks.iter().any(|p| matches!(p, Pick::Face { .. })) || self.delete_waits(cx) {
            return false;
        }
        if self.timeline_edit(None, move |d| crate::tools::delete_faces(d, &picks), cx) {
            self.drop_history_picks(cx);
            self.viewport.update(cx, |v, cx| {
                v.clear_selection(cx);
                v.say(crate::i18n::t("edit.deletingFace"), cx);
            });
        }
        cx.notify();
        true
    }

    fn delete_history_picked(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let picked = self.picked_steps(cx);
        if picked.is_empty() || !self.view_ctl.history_shown() || self.source.is_none() || self.delete_waits(cx) {
            return false;
        }
        self.ask_delete_rows(picked, window, cx);
        cx.notify();
        true
    }

    /// A key the open History menu names acts on the steps the menu is for, not on the picked ones. False when no menu
    /// is open.
    fn history_menu_act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(menu) = self.timeline.menu.take() else { return false };
        self.run(act, menu.targets, window, cx);
        true
    }

    /// F2 with the History menu open, which offers Rename for one step only.
    pub(super) fn history_menu_key(&mut self, k: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let one = self.timeline.menu.as_ref().is_some_and(|m| m.targets.len() == 1);
        k.key == "f2" && !k.modifiers.modified() && one && self.history_menu_act(Act::Rename, window, cx)
    }

    /// Closes the topmost open menu or list of the panels, true when there was one.
    pub(super) fn escape_menu(&mut self, stack: &[KeyContext], typing: bool, cx: &mut Context<Self>) -> bool {
        if stack.iter().any(|c| c.contains(MODAL)) {
            return false;
        }
        let closed = self.timeline.menu.take().is_some()
            || (self.view_ctl.items_shown() && self.items.close_menu())
            // A press elsewhere leaves a choice list open, so a field focused since then answers first.
            || (!typing && self.close_choice(cx))
            || crate::ui::colour_picker::close_open(cx);
        if closed {
            cx.notify();
        }
        closed
    }

    /// Drops every row picked in the panels and the selected light or prop, as FundaCAD 1's Escape did.
    pub(super) fn clear_picked(&mut self, cx: &mut Context<Self>) {
        self.timeline.rows = Default::default();
        self.items.selection = Default::default();
        self.viewport.update(cx, |v, cx| {
            if v.selected_light().is_some() {
                v.select_light(None, cx);
            }
            v.select_prop(None, cx);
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
