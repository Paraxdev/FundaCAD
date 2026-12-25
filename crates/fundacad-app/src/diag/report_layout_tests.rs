use gpui::prelude::*;
use gpui::{Context, Entity, Render, ScrollHandle, Window};

use super::Diag;

struct Bench(Entity<Diag>);

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::div().size_full().child(self.0.clone())
    }
}

#[test]
fn the_report_buttons_share_one_line_in_any_language() {
    let mut app = crate::shell::test_app::with_real_letters();
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::ui::reach::init(cx);
        crate::commands::bind(cx);
    });
    let (_, cx) = app.add_window_view(|window, cx| {
        let diag = cx.new(|cx| Diag {
            form: None,
            console: false,
            crash: None,
            focus: cx.focus_handle(),
            console_scroll: ScrollHandle::new(),
            _poll: None,
        });
        diag.update(cx, |d, cx| d.open_report(window, cx));
        gpui_kit::base::Root::new(cx.new(|_| Bench(diag)), window, cx)
    });
    for lang in ["en", "de", "es", "fr", "ja", "zh-CN"] {
        crate::i18n::speak(lang);
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let tops = ["report-cancel", "report-copy", "report-open"].map(|b| cx.debug_bounds(b).expect(b).top());
        assert!(tops.iter().all(|t| *t == tops[0]), "{lang}: {tops:?}");
    }
}
