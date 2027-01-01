//! FundaCAD 1's StressResultsStep.vue and StressVerdict.vue, as text: the verdict, the key rows, Details and warnings.
//! The colours, the legend and the bent shape are view.rs, the probe and its pins probe.rs.

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::model::Detail;
use super::verdict::{deflection_note, finer_helps, plain_warning, verdict, Level};
use super::StressPanel;
use crate::shell::inspect::{action, line};
use crate::shell::view_controls::units::unit;
use crate::theme::{Theme, FS_SMALL, R_XS, S_1, S_2, S_3, W_SEMIBOLD};
use crate::ui::{icon, text};

/// A reading from before the last change stays readable but stops looking current.
const STALE: f32 = 0.55;

impl StressPanel {
    pub(super) fn results(&self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(r) = self.result.as_ref().map(|r| super::verdict::format_result(&r.reply, unit(), &r.kinds)) else {
            return div();
        };
        let r = &r;
        let (model_changed, setup_changed) = self.stale(cx);
        let stale = model_changed || setup_changed;
        let fade = |d: Div| if stale { d.opacity(STALE) } else { d };
        let mut col = div().flex().flex_col().gap(px(S_2));

        if stale {
            let words = crate::i18n::t(if model_changed {
                "stress.results.modelChanged"
            } else {
                "stress.results.setupChanged"
            });
            let warn = t.warn;
            col = col.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(S_2))
                    .px(px(S_3))
                    .py(px(S_2))
                    .border_l(px(3.))
                    .border_color(warn)
                    .rounded(px(R_XS))
                    .squircle()
                    .bg(warn.alpha(0.08))
                    .child(
                        text(t, FS_SMALL)
                            .flex_1()
                            .flex_basis(px(160.))
                            .min_w_0()
                            .text_color(warn.mix(0.6, t.text))
                            .child(words),
                    )
                    .child(
                        action(t, "stress-rerun", "sync", crate::i18n::t("stress.results.runAgain"), true)
                            .ml_auto()
                            .when(self.running, |d| d.opacity(0.45))
                            .when(!self.running, |d| d.on_click(cx.listener(|this, _, _, cx| this.run(cx)))),
                    ),
            );
        }

        let v = verdict(r.told, self.weak_marked());
        let (rule, head) = match v.level {
            Level::Holds => (t.ok, t.text),
            Level::Marginal => (t.warn, t.warn.mix(0.6, t.text)),
            Level::Fails => (t.error, t.error.mix(0.6, t.text)),
            Level::None => (t.control_edge, t.text),
        };
        let bend = deflection_note(r.max_deflection, unit(), self.drawn.deform.map(|d| d.scale));
        col = col.child(fade(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .pl(px(S_3))
                .py(px(S_1))
                .border_l(px(3.))
                .border_color(rule)
                .child(text(t, FS_SMALL).font_weight(W_SEMIBOLD).text_color(head).child(v.headline))
                .children(v.detail.map(|d| text(t, FS_SMALL).text_color(t.text_dim).child(d)))
                .children(bend.map(|b| text(t, FS_SMALL).text_color(t.text_dim).child(b))),
        ));
        if let Some(ran) = &self.ran {
            col = col.child(fade(text(t, FS_SMALL).text_color(t.text_mute).child(ran.setup.summary())));
        }
        col = col.child(self.view_rows(t, model_changed, window, cx));

        for (i, (k, val)) in r.rows.iter().enumerate() {
            let yields = i == 0 && r.yields;
            let row = if yields {
                div()
                    .flex()
                    .justify_between()
                    .gap(px(S_2))
                    .child(text(t, FS_SMALL).text_color(t.text_mute).child(k.clone()))
                    .child(text(t, FS_SMALL).text_color(t.error.mix(0.6, t.text)).child(val.clone()))
            } else {
                line(t, k.clone(), val.clone())
            };
            col = col.child(fade(row));
        }

        let fine = self.ran.as_ref().is_some_and(|r| r.setup.detail == Detail::Fine);
        let open = self.details_open;
        col = col.child(
            div()
                .id("stress-details")
                .flex()
                .items_center()
                .gap(px(S_1))
                .cursor_pointer()
                .child(icon(if open { "caretDown" } else { "caretRight" }, 12., t.text_dim))
                .child(text(t, FS_SMALL).text_color(t.text_dim).child(crate::i18n::t("stress.results.details")))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.details_open = !this.details_open;
                    cx.notify();
                })),
        );
        if open {
            col = col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(S_1))
                    .children(r.details.iter().map(|(k, v)| line(t, k.clone(), v.clone())))
                    .when(fine, |d| {
                        d.child(
                            text(t, FS_SMALL).text_color(t.text_mute).child(crate::i18n::t("stress.result.fineNote")),
                        )
                    }),
            );
        }
        let warn = t.warn.mix(0.6, t.text);
        let finer = !fine && !stale && r.warnings.iter().any(|w| finer_helps(w).is_some());
        col.children(r.warnings.iter().map(|w| text(t, FS_SMALL).text_color(warn).child(plain_warning(w, fine)))).when(
            finer,
            |d| {
                d.child(
                    div().flex().child(
                        action(t, "stress-finer", "sync", crate::i18n::t("stress.results.runFiner"), true)
                            .when(self.running, |d| d.opacity(0.45))
                            .when(!self.running, |d| d.on_click(cx.listener(|this, _, _, cx| this.run_fine(cx)))),
                    ),
                )
            },
        )
    }
}
