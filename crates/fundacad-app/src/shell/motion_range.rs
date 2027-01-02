//! How far the driven joint of a mechanism runs, in the tool's settings card, and its limits.

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::Shell;
use crate::i18n::{self, tr};
use crate::inspector::fields::Kind;
use crate::theme::{Theme, FS_SMALL, S_1, S_2, W_SEMIBOLD};
use crate::ui::{button::Size, text, tooltip, Button, Control as _};
use crate::viewport::contact_stop::{End, Range};

fn spell(r: &Range, value: f64) -> String {
    let unit = if r.field == "offset" { Kind::Length } else { Kind::Angle }.unit();
    let gap = if unit == "°" { "" } else { " " };
    format!("{}{gap}{unit}", super::history::format_value(value))
}

/// Each end's value and what is there. No value where nothing ends the motion.
pub(super) fn ends(r: &Range) -> [(&'static str, Option<String>, String); 2] {
    let names = ["tool.mechanism.range.lowest", "tool.mechanism.range.highest"];
    std::array::from_fn(|i| {
        let (at, end) = &r.ends[i];
        let why = match end {
            End::Open => i18n::t("tool.mechanism.range.looking"),
            End::Contact(a, b) => tr!("tool.mechanism.range.contact", a = a.as_str(), b = b.as_str()),
            End::Locked => i18n::t("tool.mechanism.range.locks"),
            End::Free => i18n::t("tool.mechanism.range.free"),
        };
        (names[i], matches!(end, End::Contact(..) | End::Locked).then(|| spell(r, *at)), why)
    })
}

impl Shell {
    pub(super) fn range_section(&self, t: &Theme, r: &Range, cx: &mut Context<Self>) -> AnyElement {
        let line = |(name, value, why): (&'static str, Option<String>, String)| {
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .gap(px(S_2))
                        .child(text(t, FS_SMALL).text_color(t.text_dim).child(i18n::t(name)))
                        .children(value.map(|v| text(t, FS_SMALL).child(v))),
                )
                .child(text(t, FS_SMALL).text_color(t.text_mute).child(why))
        };
        let playing = self.viewport.read(cx).drive_playing();
        let found = r.to_set();
        let known = !r.failed && r.ends.iter().all(|(_, end)| *end != End::Open);
        let set = known && found != [None, None] && found != r.limits;
        let act = |id: &'static str, label: &'static str, glyph: &'static str, limits: [Option<f64>; 2]| {
            let button = Button::new(id, i18n::t(label)).size(Size::Row).icon(glyph).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.viewport.update(cx, |v, cx| v.set_drive_limits(limits, cx));
                },
            ));
            div().debug_selector(move || id.into()).child(button)
        };
        let (glyph, word) = if playing { ("pause", "stress.results.pause") } else { ("play", "stress.results.play") };
        let play = Button::new("range-play", i18n::t(word))
            .size(Size::Row)
            .icon(glyph)
            .selected(playing)
            .on_click(cx.listener(|this, _, _, cx| this.viewport.update(cx, |v, cx| v.toggle_drive_play(cx))));
        let play = div()
            .id("range-play-tip")
            .debug_selector(|| "range-play".into())
            .tooltip(tooltip::text(i18n::t("tool.mechanism.range.playTip")))
            .child(play);
        let buttons = div()
            .flex()
            .flex_wrap()
            .justify_end()
            .gap(px(S_2))
            .when(r.limits != [None, None], |d| {
                d.child(act("range-clear", "tool.mechanism.range.clear", "close", [None, None]))
            })
            .when(set, |d| d.child(act("range-set", "tool.mechanism.range.set", "check", found)));
        let failed = || text(t, FS_SMALL).text_color(t.text_mute).child(i18n::t("tool.mechanism.range.failed"));
        div()
            .debug_selector(|| "motion-range".into())
            .flex()
            .flex_col()
            .gap(px(S_1))
            .pt(px(S_2))
            .border_t_1()
            .border_color(t.line)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(S_2))
                    .child(text(t, FS_SMALL).font_weight(W_SEMIBOLD).child(i18n::t("tool.mechanism.range")))
                    .when(!r.failed, |d| d.child(play)),
            )
            .map(|d| match r.failed {
                true => d.child(failed()),
                false => d.children(ends(r).map(line)),
            })
            .child(buttons)
            .into_any_element()
    }
}
