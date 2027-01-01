use gpui::{point, px, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext};

use crate::commands::{self, Group};

const IDS: [&str; 30] = [
    "row-00", "row-01", "row-02", "row-03", "row-04", "row-05", "row-06", "row-07", "row-08", "row-09", "row-10",
    "row-11", "row-12", "row-13", "row-14", "row-15", "row-16", "row-17", "row-18", "row-19", "row-20", "row-21",
    "row-22", "row-23", "row-24", "row-25", "row-26", "row-27", "row-28", "row-29",
];

fn palette(app: &mut TestAppContext) -> &mut VisualTestContext {
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx);
        crate::theme::kit::bind(cx);
        crate::overlay::init(cx);
        for id in IDS {
            commands::register(cx, id, id, Group::Tools, |_, _| {});
        }
    });
    let mut made = None;
    let (_, cx) = app.add_window_view(|window, cx| {
        let overlay = crate::overlay::new(cx);
        made = Some(overlay.clone());
        gpui_kit::base::Root::new(overlay, window, cx)
    });
    cx.update(|window, cx| {
        window.activate_window();
        crate::overlay::toggle_palette(window, cx);
    });
    settle(cx);
    assert!(made.is_some());
    cx
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
}

fn shows(cx: &mut VisualTestContext, row: &'static str) -> bool {
    let list = cx.debug_bounds("palette-list").expect("the list");
    cx.debug_bounds(row).is_some_and(|b| b.top() >= list.top() - px(1.) && b.bottom() <= list.bottom() + px(1.))
}

#[test]
fn the_list_follows_the_arrows_both_ways_round() {
    let mut app = TestAppContext::single();
    let cx = palette(&mut app);
    assert!(shows(cx, "hit-0"));
    assert!(!shows(cx, "hit-20"));
    for _ in 0..20 {
        cx.simulate_keystrokes("down");
        settle(cx);
    }
    assert!(shows(cx, "hit-20"));
    for _ in 0..21 {
        cx.simulate_keystrokes("up");
        settle(cx);
    }
    assert!(shows(cx, "hit-29"), "up from the first row wraps to the last");
    cx.simulate_keystrokes("down");
    settle(cx);
    assert!(shows(cx, "hit-0"));
}

#[test]
fn typing_goes_back_to_the_top_of_a_scrolled_list() {
    let mut app = TestAppContext::single();
    let cx = palette(&mut app);
    let list = cx.debug_bounds("palette-list").expect("the list");
    cx.simulate_event(ScrollEvent {
        position: list.center(),
        delta: ScrollDelta::Pixels(point(px(0.), px(-500.))),
        ..Default::default()
    });
    settle(cx);
    assert!(!shows(cx, "hit-0"));
    cx.simulate_input("row");
    settle(cx);
    assert!(shows(cx, "hit-0"));
}

#[test]
fn an_empty_search_starts_with_the_plugin_tools_that_take_the_selection() {
    use crate::selection::{Pick, PickKind};
    use gpui::AppContext as _;
    let mut app = TestAppContext::single();
    let cx = palette(&mut app);
    let first =
        |cx: &mut VisualTestContext| cx.update(|_, cx| crate::overlay::handle(cx).unwrap().read(cx).hits(cx)[0].id);
    let v = cx.update(|_, cx| {
        let v = cx.new(|_| crate::viewport::Viewport::new());
        crate::plugins::offers::offer_for_test(cx, &["row-20"], PickKind::Body);
        crate::plugins::offers::look_at_for_test(cx, &v);
        v
    });
    assert_eq!(first(cx), "row-00");
    cx.update(|_, cx| v.update(cx, |v, cx| v.set_selection(vec![Pick::Body { body: "b1".into() }], cx)));
    assert_eq!(first(cx), "row-20");
    cx.simulate_input("row-1");
    settle(cx);
    assert!(first(cx).starts_with("row-1"), "a search keeps its own order");
}
