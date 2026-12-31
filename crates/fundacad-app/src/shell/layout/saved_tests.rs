use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext};
use serde_json::json;

use super::super::tests::{seen, settle};
use super::super::{change, now, Layout, Part, Place, RailAt};
use super::{list, KEY};
use crate::shell::regions::tests::bare;

fn run(cx: &mut VisualTestContext, id: &'static str) {
    cx.update(|w, cx| crate::commands::run(id, w, cx));
    settle(cx);
}

fn found(cx: &mut VisualTestContext, label: &str) -> bool {
    cx.update(|_, cx| crate::commands::available(cx).iter().any(|c| c.label == label))
}

fn arrange() {
    change(|l| {
        l.dock(Part::Items, Place::Right, 0);
        l.set_width(Part::Items, 400.);
        l.rail = RailAt::Top;
    });
}

#[test]
fn a_named_layout_is_saved_found_picked_and_deleted() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    settle(cx);
    cx.update(|_, _| arrange());
    let mine = now();
    run(cx, "toggle-history");
    run(cx, "layout-save");
    cx.simulate_input("Bench");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(list().iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), ["Bench"]);
    assert!(found(cx, "Layout: Bench"));

    run(cx, "layout-reset");
    assert_eq!(now(), Layout::default());
    seen(cx, "docked-history");
    run(cx, "layout-1");
    assert_eq!(now(), mine);
    assert!(cx.debug_bounds("docked-history").is_none(), "Items and History come and go with it");

    // The same name again replaces it, whatever its case.
    cx.update(|_, _| change(|l| l.rail = RailAt::Right));
    run(cx, "layout-save");
    cx.simulate_input(" bench ");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!((list().len(), list()[0].look.layout.rail), (1, RailAt::Right));

    run(cx, "layout-save");
    let bin = seen(cx, "layout-delete-0").center();
    cx.simulate_click(bin, Modifiers::none());
    settle(cx);
    assert!(list().is_empty() && !found(cx, "Layout: bench"));
    cx.update(crate::overlay::press_toast);
    settle(cx);
    assert!(found(cx, "Layout: bench"), "Undo has it back");
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(cx.debug_bounds("layout-delete-0").is_none());
}

#[test]
fn an_empty_name_saves_nothing() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    settle(cx);
    run(cx, "layout-save");
    cx.simulate_input("   ");
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert!(list().is_empty());
    let at = seen(cx, "layout-keep").center();
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    settle(cx);
    assert!(list().is_empty() && cx.debug_bounds("layout-keep").is_some(), "it still asks");
}

#[test]
fn a_saved_list_that_does_not_read_keeps_what_does() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    settle(cx);
    crate::settings::write(
        KEY,
        &json!([5, {"name": " "}, {"name": "One", "layout": "x", "items": 3}, {"name": "ONE"}, {"layout": {}}]),
    );
    let all = list();
    assert_eq!(all.len(), 1);
    assert_eq!((all[0].look.layout, all[0].look.items), (Layout::default(), true));
}
