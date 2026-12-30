//! The error notice in the middle of the title bar, FundaCAD 1's ui/errorNotice.ts and ErrorNotice.vue. One at a
//! time: a newer error replaces the text and counts, so a burst is one notice saying how many, not a stack.

use crate::ui::compact;
use std::time::Duration;

use gpui::{App, SharedString, Window};

use super::confirm::Choice;
use super::toast::{Toast, ToastAction};

pub const HOLD: Duration = Duration::from_millis(9000);

#[derive(Clone)]
pub struct Notice {
    pub message: SharedString,
    /// Errors since the notice last went away, this one included.
    pub count: u32,
    pub action: Option<ToastAction>,
    /// A time of its own, which only ever lengthens [`HOLD`].
    pub own: Option<Duration>,
    /// The console's entry of it.
    pub entry: Option<u64>,
    /// Changes on every error, so the timer of an earlier one lets it be.
    pub seq: u64,
    /// No timer runs, so it has a button to close it.
    pub stays: bool,
    /// The seq it arrived with, kept through a burst so it pops in once.
    pub first: u64,
}

#[derive(Default)]
pub struct Slot {
    pub current: Option<Notice>,
    seq: u64,
    /// The pointer is on the notice: its time runs out only once it leaves, as ErrorNotice.vue pauses the hold.
    pub held: bool,
}

impl Slot {
    pub fn show(&mut self, toast: Toast, entry: Option<u64>) -> u64 {
        let Toast { message, action, own, .. } = toast;
        self.seq += 1;
        let (count, first) = self.current.as_ref().map_or((1, self.seq), |n| (n.count + 1, n.first));
        self.current = Some(Notice { message, count, action, own, entry, seq: self.seq, stays: false, first });
        self.seq
    }

    pub fn expire(&mut self, seq: u64) -> bool {
        if !self.held && self.current.as_ref().is_some_and(|n| n.seq == seq) {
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
    pub(super) fn show_notice(&mut self, toast: Toast, entry: Option<u64>, cx: &mut gpui::Context<Self>) {
        let seq = self.notice.show(toast, entry);
        self.time_notice(seq, cx);
        cx.notify();
    }

    fn time_notice(&mut self, seq: u64, cx: &mut gpui::Context<Self>) {
        let own = self.notice.current.as_ref().and_then(|n| n.own).unwrap_or_default();
        let hold = super::toast::NoticeTime::saved().stretch(HOLD.max(own));
        if let Some(n) = &mut self.notice.current {
            n.stays = hold.is_none();
        }
        let Some(hold) = hold else { return };
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(hold).await;
            let _ = this.update(cx, |o, cx| {
                if o.notice.expire(seq) {
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

/// Asks nothing, shows `message` in full with a button for each of `ways` and one that closes it.
pub fn say_whole(message: impl Into<SharedString>, ways: Vec<ToastAction>, window: &mut Window, cx: &mut App) {
    let choices = ways.iter().map(|w| Choice::plain(w.label.clone()).icon(w.icon));
    let choices = choices.chain([Choice::plain(crate::i18n::t("common.close"))]).collect();
    let answer = super::confirm(window, cx, message, choices);
    window
        .spawn(cx, async move |cx| {
            let picked = answer.recv().await.ok().flatten();
            if let Some(way) = picked.and_then(|i| ways.get(i)) {
                let _ = cx.update(|window, cx| (way.run)(window, cx));
            }
        })
        .detach();
}

/// `.notice-slot`: the title bar's free middle, `flex: 1; min-width: 0`, the notice centred in it when there is one.
pub fn notice_slot(t: &crate::theme::Theme, cx: &gpui::App) -> gpui::Div {
    use crate::theme::{FLOAT_CHIP_RADIUS, FS_SMALL, R_PILL, S_1, S_2, S_3, W_MEDIUM};
    use crate::ui::tokens::focus_outline;
    use gpui::prelude::FluentBuilder as _;
    use gpui::*;
    let slot = div().flex_1().min_w_0().h_full().flex().items_center().justify_center();
    let Some(overlay) = super::handle(cx) else { return slot };
    let Some(n) = overlay.read(cx).notice.current.clone() else { return slot };
    let (hover, click, act) = (overlay.downgrade(), overlay.downgrade(), overlay.downgrade());
    let entry = n.entry;
    let console = entry.is_some().then(|| ToastAction {
        label: crate::i18n::t("console.title").into(),
        icon: "code",
        run: std::rc::Rc::new(move |_, cx| crate::diag::console::open(entry, cx)),
    });
    let ways: Vec<ToastAction> = n.action.clone().into_iter().chain(console).collect();
    let whole = (n.message.clone(), ways.clone());
    let ring = focus_outline(t);
    let chip = div()
        .id("error-notice")
        .debug_selector(|| "error-notice".into())
        .flex()
        .items_center()
        .gap(px(S_2))
        .h(px(compact::press(26.)))
        .min_w_0()
        .px(px(S_3))
        .rounded(px(FLOAT_CHIP_RADIUS))
        .squircle()
        .bg(t.error_tint)
        .border_1()
        .border_color(t.error.alpha(0.38))
        .text_size(px(12.))
        .font_weight(W_MEDIUM)
        .text_color(t.error)
        .cursor_pointer()
        .tab_index(0)
        .focus_visible(|s| s.shadow(ring))
        .on_hover(move |over: &bool, _, cx| {
            let over = *over;
            let _ = hover.update(cx, |o, cx| {
                o.notice.held = over;
                if let (false, Some(seq)) = (over, o.notice.current.as_ref().map(|n| n.seq)) {
                    o.time_notice(seq, cx);
                    cx.notify();
                }
            });
        })
        .child(div().min_w_0().truncate().child(n.message.clone()))
        .when(n.count > 1, |d| {
            d.child(
                crate::ui::text(t, FS_SMALL)
                    .flex_none()
                    .px(px(S_1 + 2.))
                    .rounded(px(R_PILL))
                    .bg(t.error.alpha(0.22))
                    .text_color(t.error)
                    .child(n.count.to_string()),
            )
        })
        .on_click(move |_, window, cx| {
            let _ = click.update(cx, |o, cx| {
                o.notice.held = false;
                o.notice.dismiss();
                cx.notify();
            });
            let (message, ways) = (whole.0.clone(), whole.1.clone());
            window.defer(cx, move |window, cx| say_whole(message, ways, window, cx));
        });
    let bare = compact::on() && n.action.is_none();
    let action = ways.into_iter().next().map(|a| {
        let label = a.label.clone();
        div()
            .id("error-notice-action")
            .debug_selector(|| "error-notice-action".into())
            .flex_none()
            .px(px(S_2))
            .h(px(compact::press(26.)))
            .flex()
            .items_center()
            .rounded(px(FLOAT_CHIP_RADIUS))
            .squircle()
            .text_size(px(12.))
            .font_weight(W_MEDIUM)
            .text_color(t.text)
            .bg(t.panel_2)
            .cursor_pointer()
            .gap(px(S_1 + 2.))
            .whitespace_nowrap()
            .child(crate::ui::icon(a.icon, 14., t.text))
            .when(!bare, |d| d.child(a.label.clone()))
            .when(bare, |d| d.min_w(px(compact::TARGET)).justify_center().tooltip(crate::ui::tooltip::text(label)))
            .on_click(move |_, window, cx| {
                let _ = act.update(cx, |o, cx| {
                    o.notice.held = false;
                    o.notice.dismiss();
                    cx.notify();
                });
                let run = a.run.clone();
                window.defer(cx, move |window, cx| run(window, cx));
            })
    });
    let close = n.stays.then(|| {
        let shut = overlay.downgrade();
        let ring = focus_outline(t);
        crate::ui::icon_button(t, "error-notice-dismiss", "close", 24., 12., t.text_dim)
            .debug_selector(|| "error-notice-dismiss".into())
            .tab_index(0)
            .focus_visible(|s| s.shadow(ring))
            .cursor_pointer()
            .tooltip(crate::ui::tooltip::text(crate::i18n::t("toast.dismiss")))
            .on_click(move |_, _, cx| {
                let _ = shut.update(cx, |o, cx| {
                    o.notice.held = false;
                    o.notice.dismiss();
                    cx.notify();
                });
            })
    });
    let row = div()
        .flex()
        .items_center()
        .gap(px(S_2))
        .min_w_0()
        .child(chip)
        .when_some(action, |d, a| d.child(a))
        .children(close);
    slot.child(crate::motion::pop_in(("error-notice-in", n.first), row))
}
