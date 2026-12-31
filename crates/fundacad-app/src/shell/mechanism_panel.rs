//! The card of a mechanism being made: the ground, the joints so far, and the kinds or the drives to choose from.

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::Shell;
use crate::i18n;
use crate::motion::pop_in;
use crate::theme::{Theme, FS_BODY, FS_SMALL, R_SM, S_1, S_2, S_3, S_4, S_5, W_SEMIBOLD};
use crate::tools::mechanism::{JointLine, Step};
use crate::ui::{chip, compact, icon, remove_button, text, Button, Control as _, OptRow};
use crate::viewport::mechanism_pick::MechanismView;

/// More joints than this scroll, so the choices under them stay in view.
const LIST_H: f32 = 168.;

fn line(t: &Theme, name: &'static str, main: String, rest: String) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(S_2))
        .min_w_0()
        .min_h(px(compact::press(S_5)))
        .px(px(S_2))
        .rounded(px(R_SM))
        .squircle()
        .child(icon(name, S_4, t.text_dim))
        .child(text(t, FS_SMALL).flex_none().child(main))
        .child(text(t, FS_SMALL).flex_1().min_w_0().truncate().text_color(t.text_dim).child(rest))
}

fn joins(j: &JointLine) -> String {
    format!("{} → {}", j.a, j.b.as_deref().unwrap_or("…"))
}

impl Shell {
    pub(super) fn mechanism_panel(&self, t: &Theme, m: MechanismView, cx: &mut Context<Self>) -> AnyElement {
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(S_2))
            .child(text(t, FS_BODY).font_weight(W_SEMIBOLD).child(i18n::t("tool.mechanism")))
            .children(super::tool_chrome::esc_note(t, cx));
        let ground = m.ground.map(|g| line(t, "fix", i18n::t("selectionTarget.ground"), g));
        let last = m.joints.len().checked_sub(1);
        let tip = i18n::t("ui.pickList.removeOne");
        // Elsewhere Backspace takes back the choice made after the joint, not the joint.
        let tip = if matches!(m.step, Step::Kind | Step::Joins) { format!("{tip} (Backspace)") } else { tip };
        let back = |cx: &mut Context<Self>| {
            let id = ElementId::from("mechanism-back");
            let el = div()
                .id(id.clone())
                .debug_selector(|| "mechanism-back".into())
                .size(px(S_5))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .tooltip(crate::ui::tooltip::text(tip.clone()))
                .on_click(cx.listener(|this, _, _, cx| this.viewport.update(cx, |v, cx| v.mechanism_drop_joint(cx))));
            remove_button(id, t, el)
        };
        let joints: Vec<Div> = m
            .joints
            .iter()
            .enumerate()
            .map(|(i, j)| {
                let row = line(t, j.mode.icon(), j.id.clone(), joins(j));
                row.when(Some(i) == last, |d| d.child(back(cx)))
            })
            .collect();
        let list = (!joints.is_empty()).then(|| {
            div()
                .id("mechanism-joints")
                .flex()
                .flex_col()
                .gap(px(S_1))
                .max_h(px(LIST_H))
                .overflow_y_scroll()
                .children(joints)
        });
        let keyed = matches!(m.step, Step::Kind | Step::Drive);
        let choices = m.choices.into_iter().enumerate().map(|(i, c)| {
            let row = OptRow::new(ElementId::Name(format!("mechanism-choice:{i}").into()), c.label)
                .icon(c.icon)
                .keyed(i == m.at)
                .when(i < 9, |r| r.hint((i + 1).to_string()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.viewport.update(cx, |v, cx| v.mechanism_choose(i, cx));
                }));
            div().debug_selector(move || format!("mechanism-choice-{}", i + 1)).child(row)
        });
        let choices = keyed.then(|| {
            div().flex().flex_col().gap(px(S_1)).pt(px(S_2)).border_t_1().border_color(t.line).children(choices)
        });
        let cancel = Button::new("mechanism-cancel", i18n::t("common.cancel")).icon("close").on_click(cx.listener(
            |this, _, _, cx| {
                this.viewport.update(cx, |v, cx| {
                    v.mechanism_cancel(cx);
                })
            },
        ));
        let some = ground.is_some() || list.is_some() || choices.is_some();
        let rows = div()
            .id("mechanism-rows")
            .flex()
            .flex_col()
            .gap(px(S_2))
            .min_h_0()
            .mx(px(-S_2))
            .px(px(S_2))
            .overflow_y_scroll()
            .children(ground)
            .children(list)
            .children(choices);
        let card = chip(t)
            .id("mechanism-card")
            .debug_selector(|| "mechanism-card".into())
            .w(px(crate::ui::compact::card_w(super::items::WIDTH)))
            .map(super::sheets::squeezed)
            .p(px(S_3))
            .flex()
            .flex_col()
            .gap(px(S_2))
            .occlude()
            .child(self.tool_header(t, head))
            .when(some && !super::tool_float::folded(), |d| d.child(rows))
            .when(!crate::ui::compact::on(), |d| d.child(div().flex().justify_end().child(cancel)));
        pop_in("mechanism-card-in", card).into_any_element()
    }
}
