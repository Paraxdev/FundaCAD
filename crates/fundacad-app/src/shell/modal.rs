//! A minimal modal: a scrim over the window, a card with a title, a body and a row of buttons. Escape closes it.
//! The overlay's question holds plain choices, this holds a form and the busy dialog that waits on a task.

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use crate::motion::{hover_bg, row_bg, Transition};
use crate::theme::{
    Rgb, Theme, FLOAT_CHIP_RADIUS, FS_BODY, FS_SMALL, FS_TITLE, R_LG, S_1, S_2, S_3, S_4, W_MEDIUM, W_SEMIBOLD,
};
use crate::ui::tokens::S_1_5;
use crate::ui::{compact, reach, solid_card, text};

const WIDTH: f32 = 460.;

pub fn modal(
    t: &Theme,
    focus: &FocusHandle,
    title: impl Into<SharedString>,
    body: impl IntoElement,
    buttons: Vec<AnyElement>,
    on_close: impl Fn(&mut Window, &mut App) + 'static,
) -> Div {
    modal_wide(t, WIDTH, focus, title, body, buttons, on_close)
}

/// [`modal`] at a width of its own.
pub fn modal_wide(
    t: &Theme,
    width: f32,
    focus: &FocusHandle,
    title: impl Into<SharedString>,
    body: impl IntoElement,
    buttons: Vec<AnyElement>,
    on_close: impl Fn(&mut Window, &mut App) + 'static,
) -> Div {
    let mut context = KeyContext::default();
    context.add(crate::commands::MODAL);
    context.add(reach::OWNS_TAB);
    let root = focus.clone();
    let compact = compact::on();
    let scrim = div().absolute().inset_0().flex().items_center().justify_center();
    compact::scrim(scrim, S_2).bg(hsla(0., 0., 0., 0.45)).occlude().child(reach::dialog(
        focus,
        solid_card(t)
            .id("modal")
            .track_focus(focus)
            .key_context(context)
            .on_key_down(move |e: &KeyDownEvent, window, cx| {
                if e.keystroke.key == "escape" {
                    cx.stop_propagation();
                    on_close(window, cx);
                } else if let Some(back) = reach::tab(e) {
                    cx.stop_propagation();
                    reach::step(Some(&root), back, window, cx);
                }
            })
            .w(px(width))
            .p(px(S_4))
            .gap(px(S_3))
            .max_h(relative(if compact { 1. } else { 0.9 }))
            .when(compact, |d| d.max_w_full().p(px(S_3)).gap(px(S_2)))
            .bg(t.float_bg_solid)
            .relative()
            .children(crate::guide::spots::here(crate::guide::spots::DIALOG, None))
            .child(text(t, FS_TITLE).font_weight(W_SEMIBOLD).child(title.into()))
            .child(
                div()
                    .id("modal-body")
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .gap(px(S_2))
                    .when(compact, |d| d.overflow_y_scroll())
                    .child(body),
            )
            .child(div().flex().flex_wrap().justify_end().gap(px(S_2)).pt(px(S_2)).children(buttons)),
    ))
}

/// A labelled row of the body.
pub fn row(t: &Theme, label: impl Into<SharedString>, content: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(S_3))
        .child(text(t, FS_SMALL).w(px(96.)).flex_none().text_color(t.text_dim).child(label.into()))
        .child(div().flex_1().min_w_0().flex().flex_wrap().gap(px(S_1)).child(content))
}

#[derive(Clone, Copy, PartialEq)]
enum Tone {
    Plain,
    Primary,
    Danger,
}

/// A footer button's fill at rest and under the pointer, and its ink.
fn tones(t: &Theme, tone: Tone) -> (Rgb, Rgb, Rgb) {
    match tone {
        Tone::Primary => (t.accent, t.accent_hot, t.on_accent),
        Tone::Plain => (t.raised, t.raised_2, t.text),
        Tone::Danger => (t.error_tint, t.error_tint.alpha(1.5), t.error),
    }
}

/// A footer button with no icon, for Cancel, Done and the like. One that acts takes `action` or `danger`.
pub fn button(
    t: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    primary: bool,
    enabled: bool,
) -> Transition<Stateful<Div>> {
    face(t, id, None, label, if primary { Tone::Primary } else { Tone::Plain }, enabled)
}

pub fn action(
    t: &Theme,
    id: impl Into<ElementId>,
    glyph: &str,
    label: impl Into<SharedString>,
    primary: bool,
    enabled: bool,
) -> Transition<Stateful<Div>> {
    face(t, id, Some(glyph), label, if primary { Tone::Primary } else { Tone::Plain }, enabled)
}

/// What removes something for good.
pub fn danger(
    t: &Theme,
    id: impl Into<ElementId>,
    glyph: &str,
    label: impl Into<SharedString>,
    enabled: bool,
) -> Transition<Stateful<Div>> {
    face(t, id, Some(glyph), label, Tone::Danger, enabled)
}

fn face(
    t: &Theme,
    id: impl Into<ElementId>,
    glyph: Option<&str>,
    label: impl Into<SharedString>,
    tone: Tone,
    enabled: bool,
) -> Transition<Stateful<Div>> {
    let (rest, hover, ink) = tones(t, tone);
    let id = id.into();
    let el = text(t, FS_BODY)
        .id(id.clone())
        .h(px(t.hit(28.)))
        .px(px(S_4))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(S_1_5))
        .whitespace_nowrap()
        .rounded(px(R_LG))
        .squircle()
        .font_weight(W_MEDIUM)
        .text_color(ink)
        .when(enabled, |d| d.cursor_pointer())
        .when(!enabled, |d| d.opacity(0.4))
        .children(glyph.map(|g| crate::ui::icon(g, S_4, ink)))
        .child(label.into());
    #[cfg(test)]
    let el = {
        let selector = id.to_string();
        el.debug_selector(move || selector)
    };
    hover_bg(id, el, rest, if enabled { hover } else { rest })
}

/// One option of a segmented choice.
pub fn choice(
    t: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
    enabled: bool,
) -> Transition<Stateful<Div>> {
    let (wash, picked) = (if enabled { t.hover_wash } else { Rgb::TRANSPARENT }, t.accent_wash);
    let id = id.into();
    let el = text(t, FS_SMALL)
        .id(id.clone())
        .h(px(t.hit(22.)))
        .px(px(S_2))
        .flex()
        .items_center()
        .rounded(px(FLOAT_CHIP_RADIUS))
        .squircle()
        .border_1()
        .border_color(if on { t.accent } else { t.control_edge })
        .font_weight(if on { W_SEMIBOLD } else { W_MEDIUM })
        .text_color(if on { t.accent_hot } else { t.text_dim })
        .when(enabled && !on, |d| d.cursor_pointer())
        .when(!enabled, |d| d.opacity(0.4))
        .child(label.into());
    row_bg(id, el, on, wash, picked)
}

pub fn note(t: &Theme, s: impl Into<SharedString>) -> Div {
    text(t, FS_SMALL).text_color(t.text_mute).child(s.into())
}

#[cfg(test)]
#[path = "modal_tests.rs"]
mod tests;
