//! FundaCAD 1's SafeModeBanner: why this session is safe, what is off, Restart normally and Report a problem.

use gpui::*;

use crate::i18n::{t, tr};
use crate::overlay::{self, Toast};
use crate::safe_mode;
use crate::theme::{Theme, FLOAT_GAP, FS_SMALL, S_3, S_4, W_SEMIBOLD};
use crate::ui::{float_card, text};

pub fn view(t_: &Theme) -> Option<Div> {
    let reason = safe_mode::active()?;
    let title = t("safeMode.banner.title");
    let mut body = format!("{title} {} {}", reason.why(), t("safeMode.banner.off"));
    if let Some(note) = reason.leave_note() {
        body = format!("{body} {note}");
    }
    let bold = HighlightStyle { font_weight: Some(W_SEMIBOLD), ..Default::default() };
    let words = StyledText::new(body).with_highlights([(0..title.len(), bold)]);
    let restart = super::modal::action(t_, "safe-restart", "sync", t("safeMode.banner.restart"), true, true)
        .on_click(|_, window, cx| restart(window, cx));
    let report = super::modal::action(t_, "safe-report", "bug", t("safeMode.banner.report"), false, true)
        .on_click(|_, window, cx| crate::commands::run("report-problem", window, cx));
    Some(
        div().absolute().top(px(FLOAT_GAP)).left_0().right_0().flex().justify_center().child(
            float_card(t_)
                .id("safe-mode-banner")
                .flex_row()
                .items_center()
                .gap(px(S_3))
                .max_w(px(760.))
                .mx(px(S_4))
                .px(px(S_4))
                .py(px(S_3))
                .child(text(t_, FS_SMALL).flex_1().min_w_0().child(words))
                .child(div().flex_none().child(restart))
                .child(div().flex_none().child(report)),
        ),
    )
}

/// Unsaved work is asked about first, as closing the window does, since this session keeps no recovery copy.
fn restart(window: &mut Window, cx: &mut App) {
    let dirty = crate::files::current(cx).filter(|f| f.read(cx).dirty());
    let Some(files) = dirty else { return leave(cx) };
    let question = tr!("unsaved.beforeClose", name = files.read(cx).name().to_string());
    window
        .spawn(cx, async move |cx| {
            let go = match crate::files::ask_close(question, cx).await {
                crate::files::Close::Save => crate::files::save_async(&files, false, cx).await,
                crate::files::Close::Discard => true,
                crate::files::Close::Stay => false,
            };
            if go {
                let _ = cx.update(|_, cx| leave(cx));
            }
        })
        .detach();
}

fn leave(cx: &mut App) {
    match safe_mode::restart_normally() {
        Ok(()) => cx.quit(),
        Err(e) => overlay::toast(cx, Toast::error(tr!("safeMode.banner.restartFailed", error = e))),
    }
}
