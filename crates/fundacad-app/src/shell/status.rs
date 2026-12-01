//! The readouts along the bottom of the stage, FundaCAD 1's FpsReadout, RoundTripReadout, SelectionReadout and
//! PromptBanner: separate pills for the render rate, the last rebuild and the selection, and the prompt above them.
//! The bottom middle is the stretch of its row the rail labels and the right column leave free (useClearSpan), so
//! nothing runs under a card.

use std::sync::atomic::{AtomicBool, Ordering};

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::params::place::{LEFT_CLEAR, RIGHT_CLEAR};
use crate::theme::{line_normal, Theme, FLOAT_GAP, MONO_FONT, R_PILL, S_0, S_3, S_4, S_5};
use crate::ui::{chip, text};

const MAX_W: f32 = 560.;
const READOUT_FS: f32 = 11.;
const PROMPT_FS: f32 = 12.;
/// `#viewport .prompt`: 36 px over the float gap, clear of the render readout.
const PROMPT_LIFT: f32 = 36.;
/// RoundTripReadout's `bottom: calc(var(--s-4) + 26px)`.
const REBUILD_LIFT: f32 = 26.;
const SEL_OFFSET: f32 = 64.;

static PROMPTING: AtomicBool = AtomicBool::new(false);

/// How far up from the bottom of the window the readouts reach, or the prompt over them when one shows, with a gap
/// above. The toast stack starts no lower, as FundaCAD 1's did over its prompt (--prompt-clear).
pub fn reach() -> Pixels {
    let readout = px(FLOAT_GAP) + line_normal(READOUT_FS) + px(2. * S_0 + 2. + FLOAT_GAP);
    if PROMPTING.load(Ordering::Relaxed) {
        return readout.max(px(FLOAT_GAP + PROMPT_LIFT) + line_normal(PROMPT_FS) + px(2. * S_3 + 2. + FLOAT_GAP));
    }
    readout
}

/// The left and right insets of the free stretch in a stage `width` wide. Below `MAX_W` of room the right inset
/// gives way first, then the left, as promptInsets did.
pub fn span(width: f32) -> (f32, f32) {
    let (mut left, mut right) = (LEFT_CLEAR, RIGHT_CLEAR);
    let mut short = MAX_W.min(width - 2. * FLOAT_GAP) - (width - left - right);
    if short > 0. {
        let give = short.min(right - FLOAT_GAP);
        right -= give;
        short -= give;
        if short > 0. {
            left = (left - short).max(FLOAT_GAP);
        }
    }
    (left, right)
}

pub struct Readouts {
    pub render: SharedString,
    pub render_info: SharedString,
    pub rebuild: SharedString,
    pub selection: Option<String>,
    pub prompt: Option<String>,
}

fn pill(t: &Theme, ink: Hsla, line: impl Into<SharedString>) -> Div {
    chip(t)
        .px(px(S_3))
        .py(px(S_0))
        .child(text(t, READOUT_FS).font_family(MONO_FONT).whitespace_nowrap().text_color(ink).child(line.into()))
}

pub fn readouts(t: &Theme, r: Readouts, window: &Window) -> Div {
    let width = super::stage_w(window);
    let (left, right) = span(width);
    PROMPTING.store(r.prompt.is_some(), Ordering::Relaxed);
    let info = r.render_info.clone();
    let dim: Hsla = t.text_dim.into();
    let render = pill(t, dim, r.render)
        .id("render-readout")
        .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(info.clone()).build(window, cx));
    let middle = left + (width - left - right) / 2.;
    div()
        .absolute()
        .inset_0()
        .child(
            div()
                .absolute()
                .left(px(left))
                .right(px(right))
                .bottom(px(FLOAT_GAP))
                .flex()
                .justify_center()
                .child(render),
        )
        .child(div().absolute().right(px(S_4)).bottom(px(S_4 + REBUILD_LIFT)).child(pill(t, dim, r.rebuild)))
        .when_some(r.selection, |d, s| {
            d.child(div().absolute().left(px(middle + SEL_OFFSET)).bottom(px(FLOAT_GAP)).child(pill(
                t,
                t.text.into(),
                s,
            )))
        })
        .when_some(r.prompt, |d, p| {
            d.child(
                div()
                    .absolute()
                    .left(px(left))
                    .right(px(right))
                    .bottom(px(FLOAT_GAP + PROMPT_LIFT))
                    .flex()
                    .justify_center()
                    .child(prompt(t, p)),
            )
        })
}

/// Reads the frame meter four times a second and repaints only when the text changes, so an idle window stays idle.
pub fn watch_render(cx: &mut Context<super::Shell>) {
    use crate::viewport::fps::{Reading, REFRESH};
    cx.spawn(async move |this, cx| loop {
        cx.background_executor().timer(REFRESH).await;
        let alive = this.update(cx, |shell, cx| {
            let now = std::time::Instant::now();
            let line: SharedString = match shell.viewport.read(cx).fps.reading(now) {
                None => return,
                Some(Reading::Idle) => crate::i18n::t("viewport.status.renderIdle").into(),
                Some(Reading::Rate { fps, ms }) => {
                    crate::i18n::tr!("viewport.status.fps", fps = fps.round(), ms = format!("{ms:.1}")).into()
                }
            };
            if line != shell.render_readout {
                shell.render_readout = line;
                shell.viewport.update(cx, |v, _| v.fps.skip_next());
                cx.notify();
            }
        });
        if alive.is_err() {
            return;
        }
    })
    .detach();
}

/// `.prompt`: roomier than any other pill, an accent dot before the text.
fn prompt(t: &Theme, line: String) -> Div {
    chip(t)
        .flex()
        .items_center()
        .gap(px(S_3))
        .min_w(px(220.))
        .max_w(px(MAX_W))
        .px(px(S_5))
        .py(px(S_3))
        .rounded(px(R_PILL))
        .border_1()
        .border_color(t.line_strong)
        .child(div().flex_none().size(px(6.)).rounded_full().bg(t.accent))
        .child(text(t, PROMPT_FS).min_w_0().text_color(t.text).child(line))
}

#[cfg(test)]
mod tests {
    use super::{span, FLOAT_GAP, LEFT_CLEAR, MAX_W, RIGHT_CLEAR};

    #[test]
    fn a_wide_stage_keeps_the_line_between_the_rail_and_the_right_column() {
        assert_eq!(span(1440.), (LEFT_CLEAR, RIGHT_CLEAR));
    }

    #[test]
    fn a_small_stage_gives_way_on_the_right_first() {
        let (left, right) = span(1100.);
        assert_eq!(left, LEFT_CLEAR);
        assert_eq!(1100. - left - right, MAX_W);
        let (left, right) = span(700.);
        assert_eq!((left, right), (700. - FLOAT_GAP - MAX_W, FLOAT_GAP));
    }
}
