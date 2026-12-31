use std::time::Duration;

use gpui::{div, prelude::*, px, size, Context, Entity, Modifiers, Render, TestAppContext, VisualTestContext, Window};

use super::{clock, entries, open, Copied, Diag};
use crate::overlay::{self, Toast};
use crate::theme::ActiveTheme as _;

struct Bar(Entity<Diag>);

impl Render for Bar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.theme().clone();
        div().size_full().child(div().h(px(36.)).flex().child(overlay::notice_slot(&t, cx))).child(self.0.clone())
    }
}

fn window(app: &mut TestAppContext) -> (&mut VisualTestContext, Entity<overlay::Overlay>) {
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx);
        super::super::init(cx);
    });
    let (_, cx) = app.add_window_view(|window, cx| {
        let diag = super::super::view(cx).expect("diag");
        let bar = cx.new(|_| Bar(diag));
        gpui_kit::base::Root::new(bar, window, cx)
    });
    let overlay = cx.update(|window, cx| {
        window.activate_window();
        overlay::new(cx)
    });
    cx.simulate_resize(size(px(1000.), px(700.)));
    (cx, overlay)
}

fn click(cx: &mut VisualTestContext, name: &'static str) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is drawn"));
    cx.simulate_click(at.center(), Modifiers::default());
    cx.run_until_parked();
}

fn copied(cx: &mut VisualTestContext) -> String {
    cx.update(|_, cx| cx.read_from_clipboard()).and_then(|c| c.text()).unwrap_or_default()
}

#[test]
fn show_on_an_error_opens_the_console_on_that_entry() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = window(&mut app);
    cx.update(|_, cx| {
        for i in 0..60 {
            overlay::toast(cx, Toast::warning(format!("Careful {i}")));
        }
        overlay::toast(cx, Toast::error("Open failed\nthe second line says why"));
    });
    let diag = cx.update(|_, cx| super::super::view(cx).unwrap());
    diag.update(cx, |d, _| d.console.show = Some([false, true, false]));
    click(cx, "error-notice-action");
    diag.update(cx, |d, _| {
        let last = entries::all().pop().unwrap();
        assert!(d.console.open);
        assert_eq!((d.console.revealed, d.console.expanded.contains(&last.id)), (Some(last.id), true));
        assert_eq!(d.console.shows(), [true, true, false], "a hidden severity is shown for it");
    });
    let scroll = diag.update(cx, |d, _| d.console.scroll.clone());
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(scroll.offset().y < px(0.), "scrolled to it, {:?}", scroll.offset());
    assert_eq!(cx.update(|_, cx| overlay::notice(cx)), None, "the notice is answered");
}

#[test]
fn the_console_copies_what_the_filters_show_and_clears() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = window(&mut app);
    cx.update(|_, cx| {
        overlay::toast(cx, Toast::error("Open failed"));
        overlay::toast(cx, Toast::warning("Careful"));
        overlay::toast(cx, Toast::info("Saved"));
        open(None, cx);
    });
    click(cx, "console-copy");
    assert_eq!(copied(cx).lines().count(), 2, "info is off at the usual log level: {}", copied(cx));
    click(cx, "info");
    click(cx, "warning");
    click(cx, "console-copy");
    assert_eq!(copied(cx), "   0.000 [ERROR] toast: Open failed\n   0.000 [INFO] toast: Saved");
    let id = entries::all()[2].id;
    let diag = cx.update(|_, cx| super::super::view(cx).unwrap());
    diag.update(cx, |d, cx| d.copy_console(Copied::One(id), cx));
    assert_eq!(copied(cx), "   0.000 [INFO] toast: Saved");
    click(cx, "console-clear");
    assert!(entries::all().is_empty());
}

#[test]
fn the_time_of_an_entry_reads_as_a_clock() {
    assert_eq!(clock(Duration::from_secs(65)), "1:05");
    assert_eq!(clock(Duration::from_secs(3_723)), "1:02:03");
}
