//! The error notice in the middle of the title bar, FundaCAD 1's ui/errorNotice.ts and ErrorNotice.vue. One at a
//! time: a newer error replaces the text and counts, so a burst is one notice saying how many, not a stack.

use std::time::Duration;

use gpui::SharedString;

use super::toast::ToastAction;

pub const HOLD: Duration = Duration::from_millis(9000);

#[derive(Clone)]
pub struct Notice {
    pub message: SharedString,
    /// Errors since the notice last went away, this one included.
    pub count: u32,
    pub action: Option<ToastAction>,
    /// Changes on every error, so the timer of an earlier one lets it be.
    pub seq: u64,
    /// The seq it arrived with, kept through a burst so it pops in once.
    pub first: u64,
}

#[derive(Default)]
pub struct Slot {
    pub current: Option<Notice>,
    seq: u64,
}

impl Slot {
    pub fn show(&mut self, message: SharedString, action: Option<ToastAction>) -> u64 {
        self.seq += 1;
        let (count, first) = self.current.as_ref().map_or((1, self.seq), |n| (n.count + 1, n.first));
        self.current = Some(Notice { message, count, action, seq: self.seq, first });
        self.seq
    }

    pub fn expire(&mut self, seq: u64) -> bool {
        if self.current.as_ref().is_some_and(|n| n.seq == seq) {
            self.current = None;
            return true;
        }
        false
    }

    pub fn dismiss(&mut self) -> bool {
        self.current.take().is_some()
    }
}

impl super::Overlay {
    pub(super) fn show_notice(
        &mut self,
        message: SharedString,
        action: Option<ToastAction>,
        cx: &mut gpui::Context<Self>,
    ) {
        let seq = self.notice.show(message, action);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HOLD).await;
            let _ = this.update(cx, |o, cx| {
                if o.notice.expire(seq) {
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// `.notice-slot`: centred in the title bar, a red chip with the text and a count, the action beside it.
    pub(super) fn render_notice(
        &mut self,
        t: &crate::theme::Theme,
        cx: &mut gpui::Context<Self>,
    ) -> Option<gpui::AnyElement> {
        use crate::theme::{FS_SMALL, S_1, S_2, S_3, W_MEDIUM};
        use gpui::prelude::FluentBuilder as _;
        use gpui::*;
        let n = self.notice.current.clone()?;
        let edge = t.error.alpha(0.38);
        let chip = div()
            .id("error-notice")
            .occlude()
            .flex()
            .items_center()
            .gap(px(S_2))
            .h(px(26.))
            .min_w_0()
            .px(px(S_3))
            .rounded(px(13.))
            .bg(t.error_tint)
            .border_1()
            .border_color(edge)
            .text_size(px(12.))
            .font_weight(W_MEDIUM)
            .text_color(t.error)
            .cursor_pointer()
            .child(div().min_w_0().truncate().child(n.message.clone()))
            .when(n.count > 1, |d| {
                d.child(
                    crate::ui::text(t, FS_SMALL)
                        .flex_none()
                        .px(px(S_1 + 2.))
                        .rounded(px(8.))
                        .bg(t.error.alpha(0.22))
                        .text_color(t.error)
                        .child(n.count.to_string()),
                )
            })
            .on_click(cx.listener(|this, _, window, cx| {
                this.notice.dismiss();
                cx.notify();
                window.defer(cx, |_, cx| crate::diag::open_console(cx));
            }));
        let action = n.action.clone().map(|a| {
            div()
                .id("error-notice-action")
                .occlude()
                .flex_none()
                .px(px(S_2))
                .h(px(26.))
                .flex()
                .items_center()
                .rounded(px(13.))
                .text_size(px(12.))
                .font_weight(W_MEDIUM)
                .text_color(t.text)
                .bg(t.panel_2)
                .cursor_pointer()
                .child(a.label.clone())
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.notice.dismiss();
                    cx.notify();
                    let run = a.run.clone();
                    window.defer(cx, move |window, cx| run(window, cx));
                }))
        });
        let row = div()
            .flex()
            .items_center()
            .gap(px(S_2))
            .max_w(relative(0.4))
            .min_w_0()
            .child(chip)
            .when_some(action, |d, a| d.child(a));
        let slot = div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(crate::shell::TITLE_H))
            .flex()
            .items_center()
            .justify_center()
            .child(row);
        Some(crate::motion::pop_in(("error-notice-in", n.first), slot).into_any_element())
    }
}
