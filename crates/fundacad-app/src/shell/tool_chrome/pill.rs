use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::{Segment, ToolChrome};
use crate::shell::status;
use crate::theme::{Theme, FS_SMALL, MONO_FONT, R_PILL, R_SM, S_1, S_2, S_3, S_5, W_MEDIUM, W_SEMIBOLD};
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
        .font_family(MONO_FONT)
        .text_size(px(10.))
        .line_height(px(15.))
        .font_weight(W_SEMIBOLD)
        .text_color(t.text_dim)
        .child(key)
}

/// FundaCAD 1's `#viewport .prompt`: the accent dot, the tool's name and key, and its line, a glass pill centred in
/// the stretch of the bottom row the cards leave free, just above the status line.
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
    let line = div().min_w_0().flex().flex_wrap().items_center().gap_x(px(S_1)).children(
        c.prompt.runs().into_iter().map(|s| match s {
            Segment::Key(k) => key_cap(t, k),
            Segment::Text(w) => div().min_w_0().child(SharedString::from(w.trim().to_owned())),
            Segment::Sep => div(),
        }),
    );
    let body = text(t, FS_SMALL)
        .id("tool-prompt")
        .relative()
        .min_w_0()
        .max_w(px(MAX_W))
        .flex()
        .items_center()
        .gap(px(S_3))
        .px(px(S_5))
        .py(px(S_3))
        .rounded(px(R_PILL))
        .squircle()
        .bg(t.float_chip_bg)
        .shadow(t.float_shadow.clone())
        .font_weight(W_MEDIUM)
        .occlude()
        .child(frost(R_PILL, 0.))
        .child(dot)
        .child(title)
        .when(!c.prompt.is_empty(), |d| d.child(line));
    div().absolute().left(px(left)).right(px(right)).bottom(status::reach()).flex().justify_center().child(body)
}
