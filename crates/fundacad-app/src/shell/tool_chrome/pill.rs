use std::cell::Cell;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::ToolChrome;
use crate::motion::prompt_in;
use crate::shell::status;
use crate::shell::value_popup::room;
use crate::theme::{Theme, FLOAT_GAP, FS_SMALL, MONO_FONT, R_PILL, R_SM, S_1, S_2, S_3, S_5, W_MEDIUM, W_SEMIBOLD};
use crate::ui::{frost, text};

const MAX_W: f32 = 720.;
const DOT: f32 = 6.;

/// `.prompt-key`: a key cap in the pill, beside the name or inside the line.
pub fn key_cap(t: &Theme, key: SharedString) -> Div {
    div()
        .flex_none()
        .px(px(S_1))
        .border_1()
        .border_color(t.line_strong)
        .rounded(px(R_SM))
        .squircle()
        .font_family(MONO_FONT)
        .text_size(px(10.))
        .line_height(px(15.))
        .font_weight(W_SEMIBOLD)
        .text_color(t.text_dim)
        .child(key)
}

/// FundaCAD 1's `#viewport .prompt`: the accent dot, the tool's name and key, and its line in plain words, a glass
/// pill centred in the stretch of the bottom row the cards leave free, just above the status line. As `.prompt.titled`
/// it wraps, a line too long to sit beside the name takes the row under it.
pub fn pill(t: &Theme, c: &ToolChrome, stage_w: f32) -> Div {
    let (left, right) = status::span(stage_w);
    let dot = div().flex_none().size(px(DOT)).rounded_full().bg(t.accent).shadow(vec![BoxShadow {
        color: t.accent.alpha(0.35).into(),
        offset: point(px(0.), px(0.)),
        blur_radius: px(4.),
        spread_radius: px(0.),
        inset: false,
    }]);
    let title = div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(S_2))
        .font_weight(W_SEMIBOLD)
        .child(c.name.clone())
        .children(c.key.clone().map(|k| key_cap(t, k)));
    let body = text(t, FS_SMALL)
        .id("tool-prompt")
        .debug_selector(|| "tool-prompt".into())
        .relative()
        .min_w_0()
        .max_w(px(MAX_W))
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(px(S_3))
        .gap_y(px(S_1))
        .px(px(S_5))
        .py(px(S_3))
        .rounded(px(R_PILL))
        .bg(t.float_chip_bg)
        .shadow(t.float_shadow.clone())
        .font_weight(W_MEDIUM)
        .occlude()
        .child(frost(R_PILL, 0.))
        .child(room::measure_box("pill", room::Side::Middle))
        .child(dot)
        .child(title)
        .when(!c.prompt.is_empty(), |d| d.child(div().min_w_0().child(c.prompt.line())));
    // Measured on the still wrapper, so the toasts above do not ride the 6px slide.
    let measure = canvas(
        |bounds, window, _| {
            if set_top(Some(bounds.top() / px(1.))) {
                window.on_next_frame(|window, _| window.refresh());
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full();
    div()
        .absolute()
        .left(px(left))
        .right(px(right))
        .bottom(status::reach())
        .flex()
        .justify_center()
        .child(prompt_in(entrance_id(c), body))
        .child(measure)
}

/// `prompt-in` plays again for a new tool only, a line that counts picks would blink on each one.
pub(in crate::shell) fn entrance_id(c: &ToolChrome) -> SharedString {
    format!("tool-pill:{}", c.name).into()
}

thread_local! {
    static TOP: Cell<Option<f32>> = const { Cell::new(None) };
}

/// Where the pill's top was last painted, None while none is up. Returns whether it changed.
pub(in crate::shell) fn set_top(top: Option<f32>) -> bool {
    TOP.with(|c| c.replace(top) != top)
}

/// `--prompt-clear`: how far the toasts rise from the bottom of a window `window_h` tall to stand a float gap above
/// the pill, 0 while none is up.
pub fn prompt_clear(window_h: f32) -> f32 {
    TOP.with(Cell::get).map_or(0., |top| (window_h - top + FLOAT_GAP).max(0.).round())
}

#[cfg(test)]
#[path = "pill_tests.rs"]
mod tests;
