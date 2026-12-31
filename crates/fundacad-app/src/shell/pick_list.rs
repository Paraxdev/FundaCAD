//! FundaCAD 1's PickList in the target editor: the armed field's entries one row each, lit with the geometry it names
//! on hover, pinned lit by a click, each with a remove button, and Clear all.

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::Shell;
use crate::i18n;
use crate::motion::{hover_wash, Transition, Wash};
use crate::theme::{Theme, FLOAT_CHIP_RADIUS, FS_MICRO, FS_SMALL, S_0, S_1, S_2};
use crate::ui::{clear_button, compact, remove_button, text};

/// A small bordered word or chip, a finger high in the compact shell.
pub(super) fn finger<E: Styled>(chip: E) -> E {
    match compact::on() {
        true => chip.flex().items_center().justify_center().min_w(px(compact::TARGET)).h(px(compact::TARGET)),
        false => chip.py(px(S_0)),
    }
}

impl Shell {
    pub(super) fn clear_all(&self, t: &Theme, has: bool, cx: &mut Context<Self>) -> Transition<Stateful<Div>> {
        let el = text(t, FS_MICRO)
            .id("tool-clear-all")
            .flex_none()
            .px(px(S_2))
            .map(finger)
            .rounded(px(FLOAT_CHIP_RADIUS))
            .squircle()
            .border_1()
            .child(i18n::t("ui.pickList.clearAll"))
            .map(|d| match has {
                true => d
                    .cursor_pointer()
                    .tooltip(crate::ui::tooltip::text(i18n::t("ui.pickList.clearAllTip")))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.viewport.update(cx, |v, cx| v.clear_target(cx));
                    })),
                false => d.opacity(0.4),
            });
        clear_button("tool-clear-all", t, has, el)
    }

    pub(super) fn target_list(&self, t: &Theme, rows: Vec<(String, bool)>, cx: &mut Context<Self>) -> AnyElement {
        let held = self.viewport.read(cx).held_target();
        let items = rows.into_iter().enumerate().map(|(i, (label, resolved))| {
            let remove_id = ElementId::from(("tool-pick-remove", i));
            let remove = div()
                .id(remove_id.clone())
                .size(px(compact::press(20.)))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .tooltip(crate::ui::tooltip::text(i18n::t("ui.pickList.removeOne")))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.viewport.update(cx, |v, cx| v.remove_target(i, cx));
                    cx.stop_propagation();
                }));
            let remove = remove_button(remove_id, t, remove);
            let row = text(t, FS_SMALL).id(("tool-pick", i));
            hover_wash(("tool-pick-wash", i), row, Wash::bg(t.accent_tint).edge(t.accent))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(S_2))
                .px(px(S_2))
                .py(px(S_1))
                .rounded(px(FLOAT_CHIP_RADIUS))
                .squircle()
                .border_1()
                .border_color(transparent_black())
                .cursor_pointer()
                .when(held == Some(i), |d| d.bg(t.accent_tint).border_color(t.accent))
                .child(div().min_w_0().truncate().when(!resolved, |d| d.italic().text_color(t.text_mute)).child(label))
                .child(remove)
                .on_hover(cx.listener(move |this, on: &bool, _, cx| {
                    this.viewport.update(cx, |v, cx| match on {
                        true => v.light_target(Some(i), cx),
                        false => v.leave_target(cx),
                    });
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.viewport.update(cx, |v, cx| v.hold_target(i, cx));
                }))
                .into_any_element()
        });
        let items: Vec<AnyElement> = items.collect();
        let none = items.is_empty().then(|| {
            text(t, FS_SMALL).p(px(S_2)).italic().text_color(t.text_mute).child(i18n::t("ui.pickList.clickToAdd"))
        });
        div().id("tool-pick-list").flex().flex_col().gap(px(2.)).children(items).children(none).into_any_element()
    }
}
