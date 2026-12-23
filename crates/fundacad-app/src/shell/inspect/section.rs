//! Section View in the shell: FundaCAD 1's question for the plane to cut along, the keys of the cut's arrow and offset
//! box, and the buttons of the chip that stays while a cut is on.

#[cfg(test)]
#[path = "section_tests.rs"]
mod tests;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::super::tool_card::{settle_ambient, typed_elsewhere};
use super::{button, toast};
use crate::i18n;
use crate::overlay::{self, Choice};
use crate::shell::Shell;
use crate::theme::{Theme, S_1};
use crate::viewport::Viewport;

/// The rail's Section View: ends the cut when one is on or being aimed, else asks what to cut along.
pub(super) fn run(viewport: &Entity<Viewport>, window: &mut Window, cx: &mut App) {
    let v = viewport.read(cx);
    if v.inspecting().section.is_some() || v.section_aiming() {
        return viewport.update(cx, |v, cx| v.stop_section(cx));
    }
    if v.body_count() == 0 {
        return toast(cx, &i18n::t("tool.section.needBody"));
    }
    if v.section_blocked() {
        return toast(cx, &i18n::t("tool.section.toolBusy"));
    }
    let choices = vec![
        Choice::primary(i18n::t("tool.section.faceOrPlane")).hint(i18n::t("tool.section.faceOrPlaneHint")),
        Choice::plain("Z").hint(i18n::t("tool.section.horizontalHint")),
        Choice::plain("X"),
        Choice::plain("Y"),
    ];
    let answer = overlay::confirm(window, cx, i18n::t("tool.section.ask"), choices);
    let viewport = viewport.clone();
    cx.spawn(async move |cx| {
        let Some(choice) = answer.recv().await.ok().flatten() else { return };
        cx.update(|cx| start(&viewport, choice, cx));
    })
    .detach();
}

fn start(viewport: &Entity<Viewport>, choice: usize, cx: &mut App) {
    settle_ambient(viewport, None, cx);
    viewport.update(cx, |v, cx| match choice {
        0 => v.aim_section(cx),
        1 => v.section_across(2, cx),
        n => v.section_across(n - 2, cx),
    });
}

pub(super) fn install_keys(viewport: &Entity<Viewport>, cx: &mut App) {
    let v = viewport.clone();
    cx.intercept_keystrokes(move |e, window, cx| {
        let k = &e.keystroke;
        let m = k.modifiers;
        if m.control || m.alt || m.platform || m.function || !v.read(cx).section_editing() {
            return;
        }
        if typed_elsewhere(&window.context_stack()) {
            return;
        }
        let text = k.key_char.as_deref().or((k.key.chars().count() == 1).then_some(k.key.as_str()));
        if v.update(cx, |v, cx| v.section_key(&k.key, text, cx)) {
            cx.stop_propagation();
        }
    })
    .detach();
}

impl Shell {
    /// Edit, Flip and Off of a cut that is on.
    pub(super) fn section_buttons(&self, t: &Theme, cx: &mut Context<Self>) -> Div {
        let v = self.viewport.read(cx);
        let editing = v.section_editing();
        let blocked = !editing && v.section_blocked();
        let tip = |key: &str| {
            let words = i18n::t(key);
            move |window: &mut Window, cx: &mut App| {
                gpui_kit::component::tooltip::Tooltip::new(words.clone()).build(window, cx)
            }
        };
        let edit_tip = match (editing, blocked) {
            (true, _) => "shell.section.keepTip",
            (_, true) => "shell.section.blockedTip",
            _ => "shell.section.editTip",
        };
        div()
            .flex()
            .gap(px(S_1))
            .child(
                button(t, "section:edit", i18n::t("shell.section.edit"), editing)
                    .tooltip(tip(edit_tip))
                    .when(blocked, |d| d.opacity(0.45).cursor_default())
                    .when(!blocked, |d| {
                        d.on_click(cx.listener(|this, _, _, cx| {
                            this.viewport.update(cx, |v, cx| match v.section_editing() {
                                true => v.keep_section(cx),
                                false => v.edit_section(cx),
                            });
                        }))
                    }),
            )
            .child(
                button(t, "section:flip", i18n::t("shell.section.flip"), false)
                    .tooltip(tip("shell.section.flipTip"))
                    .on_click(cx.listener(|this, _, _, cx| this.viewport.update(cx, |v, cx| v.flip_section(cx)))),
            )
            .child(
                button(t, "section:off", i18n::t("shell.section.off"), false)
                    .tooltip(tip("shell.section.offTip"))
                    .on_click(cx.listener(|this, _, _, cx| this.viewport.update(cx, |v, cx| v.stop_section(cx)))),
            )
    }
}
