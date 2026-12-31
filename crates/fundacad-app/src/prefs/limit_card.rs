//! The card of [`limits`] in Preferences, Experimental: a field for each, stored on Enter or when it is left.

use gpui::*;
use gpui_kit::component::input::{InputEvent, InputState};

use crate::engine::limits::{self, Limit};
use crate::i18n::{t, tr};
use crate::theme::ActiveTheme as _;
use crate::ui::button::{Button, Size};
use crate::ui::field::{Check, Kind};
use crate::ui::tokens::*;
use crate::ui::{prefs_card, Control as _, Field, PrefsCard};

#[cfg(test)]
#[path = "limit_card_tests.rs"]
mod tests;

struct Row {
    limit: Limit,
    input: Entity<InputState>,
    /// Why what is typed was not taken.
    error: Option<String>,
    _events: Subscription,
}

pub struct LimitCard {
    rows: Vec<Row>,
}

impl LimitCard {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let rows = Limit::ALL.map(|limit| {
            let input = cx.new(|cx| InputState::new(window, cx).default_value(limit.text(limit.current())));
            let events = cx.subscribe_in(&input, window, move |this, _, e: &InputEvent, window, cx| {
                if matches!(e, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.commit(limit, window, cx);
                }
            });
            Row { limit, input, error: None, _events: events }
        });
        LimitCard { rows: rows.into() }
    }

    fn commit(&mut self, limit: Limit, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.rows.iter_mut().find(|r| r.limit == limit) else { return };
        match limit.parse(&row.input.read(cx).value()) {
            Ok(v) => {
                row.error = None;
                let text = limit.text(v);
                row.input.update(cx, |s, cx| s.set_value(text, window, cx));
                if limits::set(limit, v) {
                    crate::safe_mode::limits_changed(cx);
                }
            }
            Err(why) => row.error = Some(why),
        }
        cx.notify();
    }

    /// Stores what is typed as the card goes away, before a field that is no longer drawn can say it was left.
    pub fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for limit in Limit::ALL {
            self.commit(limit, window, cx);
        }
    }

    /// Puts the stored value back into a field that holds another, true when one did.
    pub fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let typed = |r: &Row, cx: &App| r.input.read(cx).value() != r.limit.text(r.limit.current()).as_str();
        let Some(row) = self.rows.iter_mut().find(|r| r.input.focus_handle(cx).is_focused(window) && typed(r, cx))
        else {
            return false;
        };
        row.error = None;
        let text = row.limit.text(row.limit.current());
        row.input.update(cx, |s, cx| s.set_value(text, window, cx));
        cx.notify();
        true
    }

    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        limits::reset();
        for row in &mut self.rows {
            row.error = None;
            let text = row.limit.text(row.limit.default());
            row.input.update(cx, |s, cx| s.set_value(text, window, cx));
        }
        cx.notify();
    }
}

impl Render for LimitCard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t_ = &cx.theme().clone();
        let reset = Button::new("prefs-limits-reset", t("prefs.experimental.resetAction"))
            .icon("history")
            .size(Size::Pref)
            .disabled(limits::changed().is_empty())
            .on_click(cx.listener(|this, _, window, cx| this.reset(window, cx)));
        let rows = self.rows.iter().map(|r| {
            let id = r.limit.id();
            let check = if r.error.is_some() { Check::Error } else { Check::Fine };
            let field = Field::new(SharedString::from(format!("prefs-limit-{id}")))
                .kind(Kind::Pref)
                .check(check)
                .input(r.input.clone());
            let default = tr!("prefs.experimental.default", value = r.limit.text(r.limit.default()));
            let hint = format!("{} {default}", t(&format!("prefs.limits.{id}.hint")));
            div()
                .flex()
                .flex_col()
                .gap(px(S_1))
                .child(prefs_card::head(t_, r.limit.title(), true).child(field))
                .children(r.error.clone().map(|e| prefs_card::error(t_, e)))
                .child(prefs_card::hint(t_, hint))
        });
        PrefsCard::new("pc-limits", t("prefs.limits.title")).control(reset).hint(t("prefs.limits.hint")).children(rows)
    }
}
