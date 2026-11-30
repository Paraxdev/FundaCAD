//! FundaCAD 1's PickList in the target editor: the armed field's entries one row each, lit with the geometry it names
//! on hover, pinned lit by a click, each with a remove button, and Clear all.

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::tooltip::Tooltip;

use super::Shell;
use crate::i18n;
use crate::theme::{Theme, FS_MICRO, FS_SMALL, R_SM, S_0, S_1, S_2};
use crate::ui::{icon, text};

impl Shell {
    pub(super) fn clear_all(&self, t: &Theme, has: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        text(t, FS_MICRO)
            .id("tool-clear-all")
            .flex_none()
            .px(px(S_2))
            .py(px(S_0))
            .rounded(px(R_SM))
            .border_1()
            .border_color(t.line_strong)
            .text_color(t.text_dim)
            .child(i18n::t("ui.pickList.clearAll"))
            .map(|d| match has {
                true => d
                    .cursor_pointer()
                    .hover(|s| s.text_color(t.accent_hot).border_color(t.accent))
                    .tooltip(|window, cx| Tooltip::new(i18n::t("ui.pickList.clearAllTip")).build(window, cx))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.viewport.update(cx, |v, cx| v.clear_target(cx));
                    })),
                false => d.opacity(0.4),
            })
    }

    pub(super) fn target_list(&self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let v = self.viewport.read(cx);
        let rows = v.target_rows();
        let held = v.held_target();
        let items = rows.into_iter().enumerate().map(|(i, (label, resolved))| {
            let remove = div()
                .id(("tool-pick-remove", i))
                .size(px(20.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .text_color(t.text_mute)
                .hover(|s| s.text_color(t.error))
                .child(icon("minus", 14., t.text_mute))
                .tooltip(|window, cx| Tooltip::new(i18n::t("ui.pickList.removeOne")).build(window, cx))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.viewport.update(cx, |v, cx| v.remove_target(i, cx));
                    cx.stop_propagation();
                }));
            text(t, FS_SMALL)
                .id(("tool-pick", i))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(S_2))
                .px(px(S_2))
                .py(px(S_1))
                .rounded(px(R_SM))
                .border_1()
                .border_color(transparent_black())
                .cursor_pointer()
                .when(held == Some(i), |d| d.bg(t.accent_tint).border_color(t.accent))
                .hover(|s| s.bg(t.accent_tint).border_color(t.accent))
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
