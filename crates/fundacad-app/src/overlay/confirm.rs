//! A question with one button per answer, FundaCAD 1's ui/ConfirmDialog.vue.

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::{InputEvent, InputState};

use super::Overlay;
use crate::motion::{hover_bg, Transition};
use crate::theme::{Theme, FLOAT_RADIUS, FS_BODY, FS_MICRO, FS_TITLE, R_LG, S_1, S_2, S_3, S_5, W_MEDIUM};
use crate::ui::tokens::{DISABLED, S_1_5, S_4, Z_MODAL};
use crate::ui::{compact, field, icon, text};

actions!(confirm, [Dismiss]);

const CONTEXT: &str = "Confirm";

/// After gpui_kit::init, so it beats the text field's own escape.
pub fn bind(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", Dismiss, Some("Confirm > Input"))]);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChoiceKind {
    Primary,
    Danger,
    Plain,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub label: SharedString,
    pub hint: Option<SharedString>,
    pub kind: ChoiceKind,
    pub icon: Option<&'static str>,
}

impl Choice {
    pub fn primary(label: impl Into<SharedString>) -> Self {
        Self { label: label.into(), hint: None, kind: ChoiceKind::Primary, icon: None }
    }

    pub fn danger(label: impl Into<SharedString>) -> Self {
        Self { label: label.into(), hint: None, kind: ChoiceKind::Danger, icon: None }
    }

    pub fn plain(label: impl Into<SharedString>) -> Self {
        Self { label: label.into(), hint: None, kind: ChoiceKind::Plain, icon: None }
    }

    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

pub struct Confirm {
    pub question: SharedString,
    pub choices: Vec<Choice>,
    pub tx: async_channel::Sender<Option<usize>>,
    /// The button Enter presses, the primary one at first, else the last, which is Cancel by habit.
    pub active: usize,
    pub held: bool,
    pub moot: Option<Moot>,
    /// What the first choice takes, which waits for it to be filled in.
    pub field: Option<Entry>,
}

pub struct Entry {
    pub input: Entity<InputState>,
    _enter: Subscription,
}

impl Entry {
    pub fn new(input: Entity<InputState>, window: &mut Window, cx: &mut Context<Overlay>) -> Entry {
        let enter = cx.subscribe_in(&input, window, |this, _, e: &InputEvent, window, cx| match e {
            InputEvent::PressEnter { .. } => this.answer(Some(0), window, cx),
            InputEvent::Change => cx.notify(),
            _ => {}
        });
        Entry { input, _enter: enter }
    }

    fn typing(&self, window: &Window, cx: &App) -> bool {
        self.input.focus_handle(cx).is_focused(window)
    }

    fn empty(&self, cx: &App) -> bool {
        self.input.read(cx).value().trim().is_empty()
    }
}

/// When a question that waited no longer needs asking, and what it is answered with then.
pub struct Moot {
    pub gone: Box<dyn Fn(&App) -> bool>,
    pub answer: usize,
    pub _watch: Subscription,
}

impl Confirm {
    pub fn new(question: SharedString, choices: Vec<Choice>, tx: async_channel::Sender<Option<usize>>) -> Self {
        let active = first_active(&choices);
        Self { question, choices, tx, active, held: false, moot: None, field: None }
    }
}

pub fn first_active(choices: &[Choice]) -> usize {
    choices.iter().position(|c| c.kind == ChoiceKind::Primary).unwrap_or(choices.len().saturating_sub(1))
}

impl Overlay {
    fn answer(&mut self, pick: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let unfilled = self.confirm.as_ref().and_then(|c| c.field.as_ref()).is_some_and(|f| f.empty(cx));
        if pick == Some(0) && unfilled {
            return;
        }
        if let Some(c) = self.confirm.take() {
            let _ = c.tx.try_send(pick);
            self.confirm = self.waiting.pop_front();
            self.release_keyboard(window, cx);
            self.enter_field(window, cx);
            cx.notify();
            if !self.answer_moot(window, cx) {
                self.tell_question(cx);
            }
        }
    }

    pub(super) fn tell_question(&self, cx: &mut Context<Self>) {
        if let Some(c) = &self.confirm {
            crate::shell::announce::question(&c.question, cx);
        }
    }

    /// Puts the keyboard into the field of a question that has one.
    pub(super) fn enter_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(f) = self.confirm.as_ref().and_then(|c| c.field.as_ref()) {
            f.input.clone().update(cx, |s, cx| s.focus(window, cx));
        }
    }

    /// True when the question went unasked.
    pub(super) fn answer_moot(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let moot = self.confirm.as_ref().and_then(|c| c.moot.as_ref());
        let answer = moot.filter(|m| (m.gone)(cx)).map(|m| m.answer);
        if answer.is_some() {
            self.answer(answer, window, cx);
        }
        answer.is_some()
    }

    pub(super) fn confirm_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(c) = &self.confirm else { return };
        let n = c.choices.len().max(1);
        let typing = c.field.as_ref().is_some_and(|f| f.typing(window, cx));
        let tab = matches!(key, "tab" | "shift-tab");
        if typing && !tab && !matches!(key, "escape" | "enter") {
            return;
        }
        let back = match key {
            "escape" => return self.answer(None, window, cx),
            "enter" | "space" => return self.answer(Some(if typing { 0 } else { c.active }), window, cx),
            "left" | "up" | "shift-tab" => true,
            "right" | "down" | "tab" => false,
            _ => return,
        };
        // The field is the stop after the last button, for Tab alone.
        let stops = n + usize::from(tab && c.field.is_some());
        let unfilled = c.field.as_ref().is_some_and(|f| f.empty(cx));
        let step = |at: usize| (at + if back { stops - 1 } else { 1 }) % stops;
        let mut to = step(if typing { n } else { c.active });
        if to == 0 && unfilled {
            to = step(to);
        }
        if to == n {
            self.enter_field(window, cx);
        } else {
            if typing {
                window.focus(&self.focus, cx);
            }
            if let Some(c) = &mut self.confirm {
                c.active = to;
            }
        }
        cx.notify();
    }

    pub(super) fn render_confirm(&self, t: &Theme, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let c = self.confirm.as_ref()?;
        let mut row = div().flex().flex_wrap().gap(px(S_2)).mt(px(S_5));
        let unfilled = c.field.as_ref().is_some_and(|f| f.empty(cx));
        let lit = if c.field.as_ref().is_some_and(|f| f.typing(window, cx)) { 0 } else { c.active };
        for (i, choice) in c.choices.iter().enumerate() {
            row = row.child(
                button(t, i, choice, (i == lit, unfilled && i == 0))
                    .on_click(cx.listener(move |this, _, window, cx| this.answer(Some(i), window, cx))),
            );
        }
        let card = div()
            .id("confirm")
            .occlude()
            .w(px(420.))
            .when(compact::on(), |d| d.max_w_full().max_h_full().overflow_y_scroll())
            .p(px(S_5))
            .rounded(px(FLOAT_RADIUS))
            .squircle()
            .bg(t.panel)
            .shadow(t.float_shadow.clone())
            .relative()
            .key_context(CONTEXT)
            .on_action(cx.listener(|this, _: &Dismiss, window, cx| this.answer(None, window, cx)))
            .children(crate::guide::spots::here(crate::guide::spots::DIALOG, None))
            .child(text(t, FS_TITLE).font_weight(W_MEDIUM).child(c.question.clone()))
            .children(
                c.field
                    .as_ref()
                    .map(|f| div().mt(px(S_3)).child(field::Field::new("confirm-field").input(f.input.clone()))),
            )
            .child(row);
        #[cfg(test)]
        let card = card.debug_selector(|| "confirm-card".into());
        let scrim = compact::scrim(div(), S_2)
            .id("confirm-scrim")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(t.scrim_flat)
            .occlude()
            .child(crate::motion::glass_in("confirm-in", card));
        Some(deferred(scrim).with_priority(Z_MODAL).into_any_element())
    }
}

/// `.btn` with `.ui-confirm-primary` or `.ui-confirm-danger`, its hint under the label.
fn button(t: &Theme, i: usize, choice: &Choice, (active, off): (bool, bool)) -> Transition<Stateful<Div>> {
    let (bg, fg, hover) = match choice.kind {
        ChoiceKind::Primary => (t.accent, t.bg, t.accent_hot),
        ChoiceKind::Danger => (t.error_tint, t.error, t.error_tint.alpha(1.5)),
        ChoiceKind::Plain => (t.raised, t.text, t.hover_wash),
    };
    let fg: Hsla = fg.into();
    let ring: Hsla = t.accent.into();
    let el = text(t, FS_BODY)
        .id(("choice", i))
        .flex_1()
        .max_w_full()
        .when(compact::on(), |d| d.min_h(px(compact::TARGET)))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(S_1 / 2.))
        .py(px(S_2))
        .px(px(S_3))
        .rounded(px(R_LG))
        .squircle()
        .text_color(fg)
        .font_weight(W_MEDIUM)
        .border_1()
        .border_color(if active { ring } else { transparent_black() })
        .map(|d| if off { d.opacity(DISABLED).cursor_default() } else { d.cursor_pointer() })
        .child(
            div()
                .max_w_full()
                .flex()
                .items_center()
                .gap(px(S_1_5))
                .children(choice.icon.map(|g| icon(g, S_4, fg)))
                .child(div().min_w_0().child(choice.label.clone())),
        )
        .when_some(choice.hint.clone(), |d, h| {
            d.child(text(t, FS_MICRO).text_center().text_color(fg.opacity(0.8)).child(h))
        });
    #[cfg(test)]
    let el = el.debug_selector(move || format!("confirm-choice-{i}"));
    hover_bg(("choice-bg", i), el, bg, hover)
}
