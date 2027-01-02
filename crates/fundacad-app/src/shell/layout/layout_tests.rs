use gpui::{
    px, size, Bounds, Modifiers, MouseButton, MouseDownEvent, Pixels, Point, TestAppContext, VisualTestContext,
};
use serde_json::json;

use super::{Layout, Part, KEY};
use crate::shell::regions::tests::bare;
use crate::theme::FLOAT_GAP;

pub(super) fn settle(cx: &mut VisualTestContext) {
    for _ in 0..6 {
        cx.executor().advance_clock(std::time::Duration::from_millis(60));
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
    }
}

pub(super) fn seen(cx: &mut VisualTestContext, id: &'static str) -> Bounds<Pixels> {
    cx.debug_bounds(id).unwrap_or_else(|| panic!("no {id}"))
}

pub(super) fn drag(cx: &mut VisualTestContext, from: Point<Pixels>, by: Point<Pixels>) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(from + by, Some(MouseButton::Left), Modifiers::none());
    settle(cx);
}

pub(super) fn let_go(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    settle(cx);
}

fn twice(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_event(MouseDownEvent {
        position: at,
        button: MouseButton::Left,
        modifiers: Modifiers::none(),
        click_count: 2,
        first_mouse: false,
    });
    let_go(cx, at);
}

fn saved(part: Part) -> Option<f64> {
    crate::settings::read::<serde_json::Value>(KEY)?.get(part.key())?.get("width")?.as_f64()
}

#[test]
fn a_field_that_does_not_read_leaves_the_others_as_they_were_saved() {
    let l = Layout::read(&json!({
        "items": {"width": "wide"},
        "history": {"width": 9000},
        "render": {"width": 400.0, "later": true},
        "stress": 5,
        "unknown": {"width": 300}
    }));
    let w = |p: Part| l.spots[p as usize].width;
    assert_eq!(w(Part::Items), None);
    assert_eq!(w(Part::History), Some(560.), "kept inside the widest");
    assert_eq!(w(Part::Render), Some(400.));
    assert_eq!(w(Part::Stress), None);
    assert_eq!(Layout::read(&l.write()), l);
    assert_eq!(Layout::read(&json!("nonsense")), Layout::default());
    assert_eq!(Layout::default().write(), json!({}));

    let l = Layout::read(&json!({"scale": {"rail": 1.25, "panels": "big", "values": 40, "later": 2}}));
    assert_eq!(l.scale, [Some(1.25), None, Some(2.)]);
    assert_eq!(l.write(), json!({"scale": {"rail": 1.25, "values": 2.0}}));
    assert_eq!(Layout::read(&json!({"scale": {"values": 0}})).scale, [None, None, Some(0.75)]);
}

#[test]
fn an_edge_drags_a_panel_wider_and_a_double_click_puts_it_back() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    settle(cx);
    let one = |x: f32| gpui::point(px(x), px(0.));
    for (part, id, by) in [(Part::Items, "edge-items-right", 90.), (Part::History, "edge-history-left", -90.)] {
        let w = |cx: &mut VisualTestContext| cx.update(|_, _| super::width(part));
        let before = seen(cx, id);
        let grip = before.center();
        assert_eq!(before.size.width, px(FLOAT_GAP));
        drag(cx, grip, one(by));
        assert_eq!(w(cx), part.default_width() + 90.);
        assert_eq!(saved(part), None, "nothing is saved before the edge is let go");
        assert_eq!(seen(cx, id).origin.x, before.origin.x + px(by), "the edge stays under the pointer");
        cx.simulate_keystrokes("escape");
        settle(cx);
        assert_eq!(w(cx), part.default_width(), "Esc puts it back");
        let_go(cx, grip + one(by));
        assert_eq!(saved(part), None);

        drag(cx, grip, one(by));
        let_go(cx, grip + one(by));
        assert_eq!(saved(part), Some(f64::from(part.default_width() + 90.)));
        drag(cx, grip + one(by), one(by * 20.));
        assert_eq!(w(cx), super::most(part));
        let_go(cx, grip + one(by * 21.));
        let at = seen(cx, id).center();
        twice(cx, at);
        assert_eq!((w(cx), saved(part)), (part.default_width(), None));
        assert_eq!(seen(cx, id).origin, before.origin);
    }
}

#[test]
fn the_keyboard_moves_an_edge() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    settle(cx);
    for (part, id) in [(Part::Items, "edge-items-right"), (Part::History, "edge-history-left")] {
        let at = seen(cx, id).center();
        let mut reached = false;
        for _ in 0..200 {
            cx.simulate_keystrokes("tab");
            if crate::ui::reach::focused_is(cx, id) {
                reached = true;
                break;
            }
        }
        assert!(reached, "{id} at {at:?} is reachable by Tab");
        let start = part.default_width();
        let (wider, narrower) = if part == Part::Items { ("right", "left") } else { ("left", "right") };
        cx.simulate_keystrokes(wider);
        assert_eq!(super::width(part), start + 8.);
        cx.simulate_keystrokes(&format!("shift-{narrower}"));
        assert_eq!(super::width(part), (start - 32.).max(part.spec().least));
        cx.simulate_keystrokes("home");
        assert_eq!(super::width(part), part.spec().least);
        cx.simulate_keystrokes("end");
        assert_eq!(super::width(part), super::most(part));
        cx.simulate_keystrokes("enter");
        assert_eq!((super::width(part), saved(part)), (start, None));
    }
}

#[test]
fn a_wide_panel_gives_way_in_a_narrow_window_and_comes_back() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    cx.update(|_, _| {
        super::change(|l| {
            l.set_width(Part::Items, 460.);
            l.set_width(Part::History, 470.);
        })
    });
    settle(cx);
    let card = |cx: &mut VisualTestContext| {
        let (left, right) = (seen(cx, "edge-items-right"), seen(cx, "edge-history-left"));
        (left.left().as_f32() - FLOAT_GAP, right.right().as_f32())
    };
    assert_eq!(card(cx), (460., 1600. - FLOAT_GAP - 470.));
    cx.simulate_resize(size(px(1240.), px(700.)));
    settle(cx);
    let (left, right) = card(cx);
    assert_eq!(left, 300., "half of what the view leaves");
    assert!(right - left > 400., "the view keeps its place between them");
    cx.simulate_resize(size(px(1600.), px(1100.)));
    settle(cx);
    assert_eq!(card(cx), (460., 1600. - FLOAT_GAP - 470.));
    assert_eq!((super::left_clear(), super::right_clear()), (468. + 196., 372. + 182.));
}

#[test]
fn a_narrow_window_opens_items_and_history_one_at_a_time_and_keeps_the_wide_choice() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    settle(cx);
    let run = |cx: &mut VisualTestContext, id: &'static str| {
        cx.update(|w, cx| crate::commands::run(id, w, cx));
        settle(cx);
    };
    let shown = |cx: &mut VisualTestContext| ["docked-items", "docked-history"].map(|id| cx.debug_bounds(id).is_some());
    let kept = || ["shell.items", "shell.history"].map(crate::settings::read::<bool>);
    run(cx, "toggle-history");
    assert_eq!((shown(cx), kept()), ([true, false], [None, Some(false)]));
    cx.simulate_resize(size(px(1040.), px(760.)));
    settle(cx);
    assert_eq!(shown(cx), [false, false]);
    run(cx, "toggle-history");
    assert_eq!(shown(cx), [false, true]);
    run(cx, "toggle-items");
    assert_eq!(shown(cx), [true, false], "one at a time");
    run(cx, "toggle-items");
    assert_eq!(shown(cx), [false, false]);
    run(cx, "toggle-items");
    cx.simulate_resize(size(px(1600.), px(1100.)));
    settle(cx);
    assert_eq!((shown(cx), kept()), ([true, false], [None, Some(false)]), "as it was left");

    // Side by side in one column they leave the view its room.
    cx.update(|_, _| super::change(|l| l.dock(Part::History, super::Place::Left, 1)));
    run(cx, "toggle-history");
    cx.simulate_resize(size(px(1040.), px(760.)));
    settle(cx);
    assert_eq!(shown(cx), [true, true]);
}

/// A window of 1280 by 720 is no narrow one until everything in it is twice as large.
#[test]
fn a_large_interface_opens_items_and_history_one_at_a_time_too() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    cx.simulate_resize(size(px(1280.), px(720.)));
    settle(cx);
    let card = |cx: &mut VisualTestContext, id| cx.debug_bounds(id);
    assert!(card(cx, "docked-items").is_some() && card(cx, "docked-history").is_some());
    cx.update(|w, cx| w.set_ui_zoom(2., cx));
    settle(cx);
    assert!(!crate::ui::compact::on(), "the desktop layout stays");
    assert!(card(cx, "docked-items").is_none() && card(cx, "docked-history").is_none());
    for (command, id, other) in
        [("toggle-items", "docked-items", "docked-history"), ("toggle-history", "docked-history", "docked-items")]
    {
        cx.update(|w, cx| crate::commands::run(command, w, cx));
        settle(cx);
        let open = card(cx, id).expect("it opens");
        assert!(open.left() >= px(0.) && open.right() <= px(1280.) && open.bottom() <= px(720.), "{id} {open:?}");
        assert!(card(cx, other).is_none());
    }
}
