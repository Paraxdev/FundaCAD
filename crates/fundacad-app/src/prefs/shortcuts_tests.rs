use gpui::{point, px, AppContext as _, Modifiers, TestAppContext, VisualTestContext};

use crate::shell::Shell;
use crate::viewport::Viewport;

fn shortcuts(app: &mut TestAppContext) -> &mut VisualTestContext {
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(crate::theme::Settings::default(), vec![], cx);
        crate::theme::kit::bind(cx);
        crate::overlay::init(cx);
        crate::prefs::install(cx);
        crate::commands::bind(cx);
    });
    let view = app.update(|cx| cx.new(|_| Viewport::new()));
    let (_, cx) =
        app.add_window_view(|window, cx| Shell::new(view, crate::document::Document::named("a".into()), window, cx));
    cx.simulate_resize(gpui::size(px(1440.), px(2400.)));
    cx.update(super::toggle);
    cx.run_until_parked();
    cx
}

fn click(selector: &'static str, cx: &mut VisualTestContext) {
    let b = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(b.center(), Modifiers::default());
    cx.run_until_parked();
}

fn capturing(cx: &mut VisualTestContext) -> Option<String> {
    cx.read(|cx| super::view(cx).and_then(|v| v.read(cx).capturing.clone()))
}

fn query(cx: &mut VisualTestContext) -> String {
    cx.read(|cx| super::view(cx).map(|v| v.read(cx).query(cx)).unwrap_or_default())
}

fn changed(cx: &mut VisualTestContext) -> usize {
    cx.read(|cx| crate::commands::user_keys(cx).len())
}

/// Extrude's key chip in the model group, and the id of its row.
fn chip(cx: &mut VisualTestContext) -> (&'static str, String) {
    let id = cx.read(|cx| {
        let (rows, _) = crate::commands::rows(cx);
        rows.iter().find(|r| r.id.starts_with("extrude|")).expect("a row").id.clone()
    });
    (format!("sc-key:{id}").leak(), id)
}

#[test]
fn a_click_on_the_search_box_or_beside_the_row_ends_the_key_capture() {
    let mut app = TestAppContext::single();
    let cx = shortcuts(&mut app);
    let (key, id) = chip(cx);
    click(key, cx);
    assert_eq!(capturing(cx).as_deref(), Some(id.as_str()));
    click("sc-search", cx);
    assert_eq!(capturing(cx), None);
    cx.simulate_input("ex");
    assert_eq!((query(cx).as_str(), changed(cx)), ("ex", 0));

    click(key, cx);
    let pane = cx.debug_bounds("sc-pane").unwrap();
    cx.simulate_click(pane.origin + point(px(3.), px(3.)), Modifiers::default());
    cx.run_until_parked();
    assert_eq!(capturing(cx), None);

    click(key, cx);
    cx.simulate_keystrokes("ctrl-alt-shift-y");
    cx.run_until_parked();
    assert_eq!(capturing(cx), None, "a chip still takes the next key");
}

#[test]
fn the_window_opens_ready_to_search_and_escape_clears_then_closes() {
    let mut app = TestAppContext::single();
    let cx = shortcuts(&mut app);
    cx.simulate_input("ex");
    assert_eq!(query(cx), "ex");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(query(cx), "");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(cx.read(|cx| super::view(cx).is_none()));
}
