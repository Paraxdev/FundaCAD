//! History's busy chip: the step being built, the time it has taken and a Cancel, shown once a rebuild outlasts the
//! delay, as TimelineBar.vue's timeline-busy.

use std::time::{Duration, Instant};

use gpui::*;

use super::announce::Announcer;
use super::Shell;
use crate::i18n;
use crate::theme::{inner_radius, Theme, FLOAT_RADIUS, FS_MICRO, FS_SMALL, S_1, S_2, W_SEMIBOLD};
use crate::timeline::build_busy::{elapsed_text, DELAY};
use crate::timeline::{self as steps, labels};
use crate::ui::tokens::BORDER;
use crate::ui::{icon, text, Button, Control as _, Variant};
use crate::viewport::build_wait::build_progress;

const TICK: Duration = Duration::from_millis(500);

impl Shell {
    /// Times the rebuild from the viewport's state, and keeps the chip redrawing while one runs.
    pub(super) fn watch_build(&mut self, cx: &mut Context<Self>) {
        if !self.clock_build(cx) || self.timeline.build_ticking {
            return;
        }
        self.timeline.build_ticking = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DELAY).await;
            loop {
                let going = this
                    .update(cx, |s, cx| {
                        let busy = s.clock_build(cx);
                        s.timeline.build_ticking = busy;
                        cx.notify();
                        busy
                    })
                    .unwrap_or(false);
                if !going {
                    break;
                }
                cx.background_executor().timer(TICK).await;
            }
        })
        .detach();
    }

    fn clock_build(&mut self, cx: &mut App) -> bool {
        let v = self.viewport.read(cx);
        let (stopping, opened) = (v.build_stopping(), v.opened());
        let building = (self.source.is_some() && v.building()).then(|| v.build_seen().opened);
        self.timeline.build.observe(building, Instant::now());
        let long = self.timeline.build.shown(Instant::now()).is_some();
        Announcer::build(&self.announcer, long, stopping, opened, cx);
        building.is_some()
    }

    /// The id of the step the running build is at, once the chip shows.
    pub(super) fn building_step(&self, cx: &App) -> Option<String> {
        self.timeline.build.shown(Instant::now())?;
        let report = self.viewport.read(cx).build_report()?;
        let at =
            usize::try_from(report.feature).ok().filter(|_| report.phase == fundacad_client::build_phase::FEATURE)?;
        steps::ids(&fundacad_client::built(&self.timeline.doc)).into_iter().nth(at)
    }

    pub(super) fn build_chip(&self, t: &Theme, cx: &App) -> Option<AnyElement> {
        let elapsed = self.timeline.build.shown(Instant::now())?;
        let v = self.viewport.read(cx);
        // The engine counts steps in the list it builds, without the suppressed ones and those past the rollback.
        let built = fundacad_client::built(&self.timeline.doc);
        let names: Vec<String> = steps::features(&built).into_iter().map(labels::row_name).collect();
        let (what, pct) = match v.build_report() {
            Some(r) => build_progress(&r, &names),
            None => (i18n::t("history.build.building"), 0),
        };
        let stopping = v.build_stopping();
        let me = self.viewport.downgrade();
        let label = i18n::t(if stopping { "history.build.stopping" } else { "history.cancel" });
        let cancel = Button::new("history-build-cancel", label)
            .icon("close")
            .variant(Variant::Danger)
            .disabled(stopping)
            .tab_last()
            .on_click(move |_, _, cx| {
                let _ = me.update(cx, |v, cx| v.stop_build(cx));
            });
        let head = div()
            .flex()
            .items_center()
            .gap(px(S_2))
            .child(icon("sync", 12., t.accent))
            .child(
                text(t, FS_SMALL)
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(W_SEMIBOLD)
                    .child(i18n::t("history.busy.rebuilding")),
            )
            .child(text(t, FS_MICRO).flex_none().text_color(t.text_mute).child(elapsed_text(elapsed)));
        let tip: SharedString = what.clone().into();
        let stage = text(t, FS_MICRO)
            .id("history-build-stage")
            .truncate()
            .text_color(t.text_dim)
            .tooltip(crate::ui::tooltip::text(tip))
            .child(what);
        let bar = super::transfer::busy_bar(t, pct);
        let foot = div().flex().items_center().gap(px(S_2)).child(div().flex_1().min_w_0().child(bar)).child(
            div()
                .id("history-build-stop")
                .debug_selector(|| "history-build-stop".into())
                .tooltip(crate::ui::tooltip::text(i18n::t("history.busy.stop")))
                .child(cancel),
        );
        Some(
            div()
                .id("history-build")
                .debug_selector(|| "history-build".into())
                .flex_none()
                .mx(px(S_2))
                .mb(px(S_2))
                .p(px(S_2))
                .flex()
                .flex_col()
                .gap(px(S_1))
                .rounded(px(inner_radius(FLOAT_RADIUS, S_2 + BORDER)))
                .squircle()
                .bg(t.float_chip_bg)
                .child(head)
                .child(stage)
                .child(foot)
                .into_any_element(),
        )
    }
}
