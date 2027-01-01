//! FundaCAD 1's FilletMembers.vue, docked in place of the tool card while Fillet / Chamfer runs: the treatment and its
//! edge count, an "Edge 1" row per edge or tangent run with its remove button, Add edge, and the options the value popup leaves
//! out. Hidden with no edges, as FC1's.

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::Shell;
use crate::i18n::{self, tr};
use crate::inspector::Row;
use crate::motion::{hover_bg, hover_wash, Wash};
use crate::theme::{Theme, FLOAT_CHIP_RADIUS, FS_BODY, FS_MICRO, R_LG, R_SM, S_1, S_2, S_3, W_SEMIBOLD};
use crate::ui::{chip, compact, icon, text};
use crate::viewport::blend_tool::Members;

/// FilletMembers.vue's rows: "Edge n" numbered over the resolved edges, "Unresolved edge" for the rest.
pub fn row_labels(resolved: &[bool]) -> Vec<String> {
    let mut n = 0;
    resolved
        .iter()
        .map(|&ok| match ok {
            true => {
                n += 1;
                format!("{} {n}", i18n::t("viewport.edgeFallback"))
            }
            false => i18n::t("fillet.unresolvedEdge"),
        })
        .collect()
}

/// Tab lights the profiles of an extrude that picks them, flips a running fillet or chamfer and walks any other
/// popup's fields.
/// It is caught before dispatch, as the root binds Tab to walk focus and a field's own binding passes it on there, so
/// the shell's key hook never sees it.
pub(super) fn install(cx: &mut Context<Shell>) {
    let shell = cx.entity().downgrade();
    cx.intercept_keystrokes(move |e, window, cx| {
        let m = e.keystroke.modifiers;
        // Shift+Tab flips too, as FC1's capture takes any Tab.
        if super::panel_keys::key_kept() || e.keystroke.key != "tab" || m.control || m.alt || m.platform || m.function {
            return;
        }
        let stack = window.context_stack();
        let taken = shell.update(cx, |s, cx| {
            if s.viewport.read(cx).area_open() {
                return false;
            }
            if s.walk_key(&e.keystroke, window, cx) {
                return true;
            }
            let Some(popup) = s.tool_popup(cx) else { return false };
            let reach = super::value_popup::keys_reach(popup.focused(window, cx).is_some(), &stack);
            let flip = reach && super::value_popup::popup_blend(s, cx);
            if flip {
                s.popup_flip(window, cx);
            }
            flip || (reach && popup.key(&e.keystroke, window, cx).is_some())
        });
        if taken.unwrap_or(false) {
            cx.stop_propagation();
        }
    })
    .detach();
}

impl Shell {
    pub(super) fn blend_panel(
        &self,
        t: &Theme,
        m: Members,
        options: &[Row],
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let folded = super::tool_float::folded();
        let id = self.tool_feature(cx).unwrap_or_default();
        let options: Vec<AnyElement> = options.iter().map(|r| self.row(t, &id, r, window, cx)).collect();
        let unresolved: usize = m.rows.iter().map(|r| r.lost).sum();
        let resolved = m.rows.iter().map(|r| r.edges).sum::<usize>() - unresolved;
        let found: Vec<bool> = m.rows.iter().map(|r| r.lost == 0).collect();
        let title = i18n::t(if m.kind == "chamfer" { "tool.chamfer" } else { "tool.fillet" });
        let head = div()
            .flex()
            .items_baseline()
            .gap(px(S_2))
            .child(text(t, FS_BODY).font_weight(W_SEMIBOLD).child(title))
            .child(text(t, FS_MICRO).text_color(t.text_dim).child(tr!("rail.count.edge", n = resolved)))
            .when(unresolved > 0, |d| {
                d.child(
                    text(t, FS_MICRO)
                        .ml_auto()
                        .font_weight(W_SEMIBOLD)
                        .text_color(t.warn)
                        .child(tr!("fillet.unresolved", n = unresolved)),
                )
            });
        let rows = row_labels(&found).into_iter().zip(m.rows).map(|(label, r)| {
            let (i, ok) = (r.at, r.lost == 0);
            let tip = SharedString::from(tr!("fillet.remove", label = label.clone()));
            let remove = div().id(ElementId::Name(format!("blend-remove:{i}").into()));
            let remove =
                hover_wash(ElementId::Name(format!("blend-remove-wash:{i}").into()), remove, Wash::bg(t.error_tint))
                    .size(px(compact::press(22.)))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(R_SM))
                    .squircle()
                    .cursor_pointer()
                    .text_color(t.text_mute)
                    .child(icon("close", 13., t.text_mute))
                    .tooltip(crate::ui::tooltip::text(tip))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.viewport.update(cx, |v, cx| v.drop_blend_edge(i, cx));
                        }),
                    );
            let mark = if ok { t.accent } else { t.warn };
            let row = text(t, 12.)
                .id(ElementId::Name(format!("blend-edge:{i}").into()))
                .debug_selector(move || format!("blend-edge-{i}"))
                .on_hover(cx.listener(move |this, on: &bool, _, cx| {
                    this.viewport.update(cx, |v, cx| v.blend_row_hover(i, *on, cx));
                }))
                .when(r.lit, |d| d.bg(t.raised));
            hover_wash(ElementId::Name(format!("blend-edge-wash:{i}").into()), row, Wash::bg(t.raised))
                .flex()
                .items_center()
                .gap(px(S_2))
                .p(px(S_1))
                .rounded(px(FLOAT_CHIP_RADIUS))
                .squircle()
                .child(icon(if ok { "edge" } else { "warning" }, 15., mark))
                .child(div().flex_1().min_w_0().truncate().when(!ok, |d| d.text_color(t.warn)).child(label))
                .when(r.edges > 1, |d| {
                    d.child(
                        text(t, FS_MICRO).flex_none().text_color(t.text_dim).child(tr!("rail.count.edge", n = r.edges)),
                    )
                })
                .child(remove)
        });
        let phone = compact::on();
        let list = div()
            .id("blend-edges")
            .flex()
            .flex_col()
            .gap(px(2.))
            .mx(px(-S_1))
            .when(!phone, |d| d.max_h(px(280.)).overflow_y_scroll())
            .children(rows);
        let add = text(t, 12.)
            .id("blend-add")
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .p(px(6.))
            .when(phone, |d| d.min_h(px(compact::TARGET)))
            .rounded(px(R_LG))
            .squircle()
            .border_1()
            .border_color(if m.adding { t.accent } else { t.line })
            .when(m.adding, |d| d.text_color(t.accent_hot))
            .cursor_pointer()
            .child(icon("plus", 14., if m.adding { t.accent_hot } else { t.text }))
            .child(i18n::t("fillet.addEdge"))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.viewport.update(cx, |v, cx| v.add_blend_edge(cx));
                }),
            );
        let add = hover_bg("blend-add-bg", add, t.raised, crate::motion::layer(t.hover_wash, t.raised));
        let options = (!options.is_empty()).then(|| div().flex().flex_col().gap(px(S_2)).children(options));
        let body = div()
            .id("blend-rows")
            .flex()
            .flex_col()
            .gap(px(S_2))
            .min_h_0()
            .mx(px(-S_2))
            .px(px(S_2))
            .when(phone, |d| d.overflow_y_scroll())
            .child(list)
            .child(add)
            .children(options);
        let card = chip(t)
            .id("blend-card")
            .w(px(compact::card_w(super::items::WIDTH)))
            .map(super::sheets::squeezed)
            .p(px(S_3))
            .flex()
            .flex_col()
            .gap(px(S_2))
            .occlude()
            .child(self.tool_header(t, head))
            .when(!folded, |d| d.child(body));
        crate::motion::pop_in("blend-card-in", card).into_any_element()
    }
}

#[cfg(test)]
#[path = "blend_panel_tests.rs"]
mod tests;
