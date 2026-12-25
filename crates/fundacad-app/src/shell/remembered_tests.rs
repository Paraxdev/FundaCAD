//! What the Items filter, History's related filter and the two cards remember, across new Shells.

use gpui::{AppContext as _, Entity, TestAppContext, VisualTestContext};

use super::{test_app, Shell};
use crate::document::Document;
use crate::items::Filter;
use crate::viewport::Viewport;

fn shell(viewport: &Entity<Viewport>, cx: &mut VisualTestContext) -> Entity<Shell> {
    let v = viewport.clone();
    let made =
        cx.update(|window, cx| cx.new(|cx| Shell::new(v, Document::named(crate::files::shown_name(None)), window, cx)));
    cx.run_until_parked();
    made
}

fn left(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> (Filter, bool, bool, bool) {
    cx.update(|_, cx| {
        let s = shell.read(cx);
        (s.items.filter, s.timeline.related_off, s.view_ctl.items_hidden, s.view_ctl.history_hidden)
    })
}

fn run(id: &str, cx: &mut VisualTestContext) {
    cx.update(|window, cx| crate::commands::run(id, window, cx));
    cx.run_until_parked();
}

#[test]
fn a_new_shell_has_the_filter_and_cards_as_they_were_left() {
    let mut app = TestAppContext::single();
    let Some((_, viewport, cx)) = test_app::open(&mut app, None) else { return };
    let first = shell(&viewport, cx);
    assert_eq!(left(&first, cx), (Filter::All, false, false, false));

    cx.update(|window, cx| {
        first.update(cx, |s, cx| {
            s.act(super::items::Act::Filter(Filter::Sketches), window, cx);
            s.timeline.toggle_related();
        })
    });
    run("toggle-history", cx);
    let second = shell(&viewport, cx);
    assert_eq!(left(&second, cx), (Filter::Sketches, true, false, true));

    run("toggle-items", cx);
    run("toggle-history", cx);
    cx.update(|_, cx| second.update(cx, |s, _| s.timeline.toggle_related()));
    let third = shell(&viewport, cx);
    assert_eq!(left(&third, cx), (Filter::Sketches, false, true, false));
}

#[test]
fn a_broken_value_starts_as_the_first_time() {
    let mut app = TestAppContext::single();
    let Some((_, viewport, cx)) = test_app::open(&mut app, None) else { return };
    crate::settings::write("items.filter", &7);
    crate::settings::write("history.related", &"no");
    crate::settings::write("shell.items", &"0");
    crate::settings::write("shell.history", &serde_json::json!({}));
    let made = shell(&viewport, cx);
    assert_eq!(left(&made, cx), (Filter::All, false, false, false));
}
