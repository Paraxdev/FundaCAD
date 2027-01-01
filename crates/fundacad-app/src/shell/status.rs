//! The readouts along the bottom of the stage, FundaCAD 1's FpsReadout, RoundTripReadout, SelectionReadout and
//! PromptBanner: separate pills for the render rate, the last rebuild and the selection, and the prompt above them.
//! The bottom middle is the stretch of its row the rail labels and the right column leave free (useClearSpan), so
//! nothing runs under a card.

use std::cell::Cell;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::layout::{floating_low, left_clear, right_clear};
use super::value_popup::room;
use crate::motion::{hover_wash, layer, Wash};
use crate::overlay::{toast, Toast};
use crate::theme::{line_normal, Theme, FLOAT_GAP, MONO_FONT, R_PILL, S_0, S_1, S_2, S_3, S_4, S_5};
use crate::ui::{chip, frost, icon, text};

const MAX_W: f32 = 560.;
const READOUT_FS: f32 = 11.;
const PROMPT_FS: f32 = 12.;
/// `#viewport .prompt`: 36 px over the float gap, clear of the render readout.
const PROMPT_LIFT: f32 = 36.;
/// From the middle to the selection on its right and the rebuild time on its left, so neither moves as the rate does.
const SEL_OFFSET: f32 = 64.;

thread_local! {
    static PROMPTING: Cell<bool> = const { Cell::new(false) };
    static SELECTED: Cell<bool> = const { Cell::new(false) };
}

/// How far up from the bottom of the window the readouts reach, or the prompt over them when one shows, with a gap
/// above. The toast stack starts no lower, as FundaCAD 1's did over its prompt (--prompt-clear).
pub fn reach() -> Pixels {
    let readout = px(S_4) + line_normal(READOUT_FS) + px(2. * S_0 + 2. + FLOAT_GAP);
    if crate::ui::compact::on() {
        return px(super::sheets::floor() + if SELECTED.get() { line_normal(READOUT_FS) / px(1.) + S_2 } else { 0. });
    }
    if PROMPTING.get() {
        return readout.max(px(FLOAT_GAP + PROMPT_LIFT) + line_normal(PROMPT_FS) + px(2. * S_3 + 2. + FLOAT_GAP));
    }
    readout
}

/// The left and right insets of the free stretch in a stage `width` wide. Below `MAX_W` of room the right inset
/// gives way first, then the left, as promptInsets did.
pub fn span(width: f32) -> (f32, f32) {
    if crate::ui::compact::on() {
        return super::sheets::span();
    }
    let (mut left, mut right) = (left_clear(), right_clear());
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

/// The stretch of the bottom row no panel covers, the widest one between floating panels.
fn free(width: f32) -> (f32, f32) {
    let low = px(S_4) + line_normal(READOUT_FS) + px(2. * S_0 + 2.);
    let mut open = vec![(left_clear(), width - right_clear())];
    for (from, to) in floating_low(low) {
        let around = |(lo, hi): (f32, f32)| [(lo, hi.min(from - FLOAT_GAP)), (lo.max(to + FLOAT_GAP), hi)];
        open = open.into_iter().flat_map(around).filter(|(lo, hi)| lo < hi).collect();
    }
    open.into_iter().max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0))).unwrap_or((0., 0.))
}

/// Where each readout of the bottom row starts, None for one there is no room for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Row {
    rebuild: Option<f32>,
    render: Option<f32>,
    count: Option<f32>,
    size: Option<f32>,
}

/// The rate in the middle of the stretch `lo` to `hi`, the rebuild time left of it and the selection right, given
/// their widths and 0 for one that is not there. They give way to a wide selection, then the rebuild time goes first.
fn row((lo, hi): (f32, f32), [mut rebuild, mut render, mut count, mut size]: [f32; 4]) -> Row {
    let past = |w: f32, gap: f32| if w > 0. { w + gap } else { 0. };
    let all = |r: f32, n: f32, c: f32, s: f32| past(r, S_2) + past(n, S_2) + past(c, S_1) + s;
    for go in 0..4 {
        if all(rebuild, render, count, size) <= hi - lo {
            break;
        }
        *[&mut rebuild, &mut render, &mut count, &mut size][go] = 0.;
    }
    let middle = (lo + hi) / 2.;
    let right = past(count, S_1) + size;
    let most = if right > 0. { hi - right - S_2 } else { hi };
    let at = (middle - render / 2.).min(most - render).max(lo + past(rebuild, S_2));
    let end = (middle + SEL_OFFSET).max(at + past(render, S_2)).min(hi - right);
    let shown = |w: f32, x: f32| (w > 0.).then_some(x);
    Row {
        rebuild: shown(rebuild, (middle - SEL_OFFSET).min(at - S_2) - rebuild).map(|x| x.max(lo)),
        render: shown(render, at),
        count: shown(count, end),
        size: shown(size, end + past(count, S_1)),
    }
}

/// How wide a pill of these words is.
fn pill_w(line: &str, window: &Window) -> f32 {
    let run = TextRun {
        len: line.len(),
        font: font(MONO_FONT),
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window.text_system().layout_line(line, px(READOUT_FS), &[run], None);
    line.width.as_f32().ceil() + 2. * S_3
}

pub struct Readouts {
    pub render: SharedString,
    pub render_info: SharedString,
    pub rebuild: SharedString,
    pub selection: Option<String>,
    /// What the selection measures, its name and its value.
    pub measured: Option<(String, String)>,
    pub prompt: Option<String>,
}

fn pill(t: &Theme, ink: Hsla, line: impl Into<SharedString>) -> Div {
    chip(t)
        .px(px(S_3))
        .py(px(S_0))
        .child(text(t, READOUT_FS).font_family(MONO_FONT).whitespace_nowrap().text_color(ink).child(line.into()))
}

/// A click copies the value.
fn measured(t: &Theme, (name, value): (String, String)) -> impl IntoElement {
    let ink =
        |c: Hsla, s: String| text(t, READOUT_FS).font_family(MONO_FONT).whitespace_nowrap().text_color(c).child(s);
    let tip = crate::i18n::tr!("field.copyValue", value = value.clone());
    let pill = chip(t)
        .id("quick-measure")
        .debug_selector(|| "quick-measure".into())
        .flex()
        .flex_none()
        .items_center()
        .gap(px(S_1))
        .px(px(S_3))
        .py(px(S_0))
        .cursor_pointer()
        .children((!name.is_empty()).then(|| ink(t.text_dim.into(), name)))
        .child(ink(t.text.into(), value.clone()))
        .child(icon("copy", READOUT_FS, t.text_dim))
        .tooltip(crate::ui::tooltip::text(tip))
        .on_click(move |_, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(value.clone()));
            toast(cx, Toast::info(crate::i18n::t("console.copied")));
        });
    hover_wash("quick-measure-wash", pill, Wash::bg(layer(t.hover_wash, t.float_chip_bg)))
}

pub fn readouts(t: &Theme, r: Readouts, window: &Window) -> Div {
    let width = super::stage_w(window);
    let (left, right) = span(width);
    PROMPTING.set(r.prompt.is_some());
    if r.prompt.is_none() {
        room::set_box("prompt", room::Side::Middle, None);
    }
    SELECTED.set(r.selection.is_some() || r.measured.is_some());
    if crate::ui::compact::on() {
        return compact_readouts(t, r, left, right);
    }
    let info = r.render_info.clone();
    let dim: Hsla = t.text_dim.into();
    let wide = |s: &str| pill_w(s, window);
    let size_w = r.measured.as_ref().map_or(0., |(name, value)| {
        let name = if name.is_empty() { 0. } else { wide(name) - 2. * S_3 + S_1 };
        name + wide(value) + S_1 + READOUT_FS
    });
    let widths = [wide(&r.rebuild), wide(&r.render), r.selection.as_deref().map_or(0., wide), size_w];
    let row = row(free(width), widths);
    let at = |x: f32| div().absolute().left(px(x)).bottom(px(S_4));
    let render = pill(t, dim, r.render)
        .id("render-readout")
        .debug_selector(|| "render-readout".into())
        .tooltip(crate::ui::tooltip::text(info));
    let rebuild = pill(t, dim, r.rebuild).debug_selector(|| "rebuild-readout".into());
    div()
        .absolute()
        .inset_0()
        .children(row.render.map(|x| at(x).child(render)))
        .children(row.rebuild.map(|x| at(x).child(rebuild)))
        .children(row.count.zip(r.selection).map(|(x, s)| at(x).child(pill(t, t.text.into(), s))))
        .children(row.size.zip(r.measured).map(|(x, s)| at(x).child(measured(t, s))))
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

/// The compact shell's: the selection, and the sketch's line over it. The build and the frame rate stay out.
fn compact_readouts(t: &Theme, r: Readouts, left: f32, right: f32) -> Div {
    let row = |bottom: Pixels, child: Div| {
        div().absolute().left(px(left)).right(px(right)).bottom(bottom).flex().justify_center().child(child)
    };
    let tight = crate::ui::compact::now().tight;
    let floor = px(super::sheets::floor());
    // With the count, or a name its unit already tells, the size would run under the rail's labels.
    let size = r.measured.map(|(name, value)| (if value.contains(['×', '²']) { String::new() } else { name }, value));
    let count = r.selection.filter(|_| !tight && size.is_none());
    div()
        .absolute()
        .inset_0()
        .when_some(count, |d, s| d.child(row(floor, pill(t, t.text.into(), s).min_w_0().overflow_hidden())))
        .when_some(size, |d, s| d.child(row(floor, div().child(measured(t, s))).justify_end()))
        .when_some(r.prompt.filter(|_| !tight), |d, p| d.child(row(reach(), prompt(t, p))))
}

/// Reads the frame meter four times a second and repaints only when the text changes, so an idle window stays idle.
pub fn watch_render(cx: &mut Context<super::Shell>) {
    use crate::viewport::fps::{Reading, REFRESH};
    let mut rate = crate::i18n::t("viewport.status.renderIdle");
    cx.spawn(async move |this, cx| loop {
        cx.background_executor().timer(REFRESH).await;
        let alive = this.update(cx, |shell, cx| {
            let now = std::time::Instant::now();
            let v = shell.viewport.read(cx);
            match v.win.fps.reading(now) {
                None => {}
                Some(Reading::Idle) => rate = crate::i18n::t("viewport.status.renderIdle"),
                Some(Reading::Rate { fps, ms }) => {
                    rate = crate::i18n::tr!("viewport.status.fps", fps = fps.round(), ms = format!("{ms:.1}"))
                }
            }
            let line = crate::viewport::trace::progress::line(&rate, v.realtime_preparing(), v.trace_progress());
            let line = SharedString::from(line);
            if line != shell.render_readout {
                shell.render_readout = line;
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
    div()
        .bg(t.float_chip_bg)
        .shadow(t.float_shadow.clone())
        .occlude()
        .child(frost(R_PILL, 1.))
        .child(room::measure_box("prompt", room::Side::Middle))
        .relative()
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
#[path = "status_measure_tests.rs"]
mod measure_tests;

#[cfg(test)]
mod tests {
    use super::{row, span, FLOAT_GAP, MAX_W, SEL_OFFSET};
    use crate::shell::params::place::{LEFT_CLEAR, RIGHT_CLEAR};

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

    #[test]
    fn the_readouts_share_their_stretch_and_the_size_is_the_last_to_go() {
        let widths = [90., 60., 70., 140.];
        let wide = row((300., 1300.), widths);
        assert_eq!((wide.render, wide.count), (Some(770.), Some(800. + SEL_OFFSET)));
        for hi in (300..1400).step_by(20) {
            let row = row((300., hi as f32), widths);
            let shown = [row.rebuild, row.render, row.count, row.size];
            let spots: Vec<_> = shown.iter().zip(widths).filter_map(|(x, w)| x.map(|x| (x, x + w))).collect();
            assert!(spots.iter().all(|(a, b)| *a >= 300. && *b <= hi as f32 + 0.01), "{hi}: {spots:?}");
            assert!(spots.windows(2).all(|s| s[0].1 < s[1].0), "{hi}: {spots:?}");
            assert_eq!(row.size.is_some(), hi >= 440, "{hi}");
            assert!(shown.windows(2).all(|s| s[0].is_none() || s[1].is_some()), "{hi}: {shown:?}");
        }
    }
}
