use gpui::{point, px, Pixels, Point, TestAppContext, VisualTestContext};

use super::polish_tests::{editor, keys, read, shapes, sketch_on_xy, spot, View};
use crate::shell::test_app::open;
use crate::viewport::finger_tests::Hand;

fn tap(hand: &mut Hand, cx: &mut VisualTestContext, at: Point<Pixels>) {
    hand.down(cx, 1, at);
    hand.up(cx, 1, at);
}

fn tap_on(hand: &mut Hand, v: &View, cx: &mut VisualTestContext, x: f64, y: f64) {
    let at = spot(v, cx, x, y);
    tap(hand, cx, at);
}

/// The box's tick, a button before its cross.
fn tick(cx: &mut VisualTestContext, tool: &'static str) -> Point<Pixels> {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let name: &'static str = Box::leak(format!("sketch:size:{tool}:ok").into_boxed_str());
    cx.debug_bounds(name).expect("the box is up").center()
}

fn number(v: &View, cx: &mut VisualTestContext, i: usize, key: &str) -> f64 {
    editor(v, cx, |e| e.entities[i][key].as_f64().unwrap())
}

#[gpui::test]
fn the_tick_takes_the_shape_as_drawn(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    let mut hand = Hand::new();
    keys(cx, "c");
    tap_on(&mut hand, &v, cx, 13.0, -9.0);
    let rim = spot(&v, cx, 24.0, 3.0);
    cx.simulate_mouse_move(rim, None, Default::default());
    cx.run_until_parked();
    let shown = editor(&v, cx, |e| e.preview().unwrap()["radius"].as_f64().unwrap());
    let at = tick(cx, "circle");
    tap(&mut hand, cx, at);
    assert_eq!(shapes(&v, cx), 1);
    assert!((number(&v, cx, 0, "radius") - shown).abs() < 2e-3 && shown > 5.0);
    assert!(editor(&v, cx, |e| e.clicks.is_empty()));

    keys(cx, "c");
    tap_on(&mut hand, &v, cx, -23.0, 11.0);
    cx.simulate_mouse_move(rim, None, Default::default());
    keys(cx, "1 4");
    let at = tick(cx, "circle");
    tap(&mut hand, cx, at);
    assert_eq!((shapes(&v, cx), number(&v, cx, 1, "radius")), (2, 7.0), "a typed size still wins");
}

#[gpui::test]
fn the_tick_places_a_line_and_then_ends_the_chain(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    let mut hand = Hand::new();
    keys(cx, "l");
    tap_on(&mut hand, &v, cx, -17.0, -8.0);
    let end = spot(&v, cx, 21.0, 6.0);
    cx.simulate_mouse_move(end, None, Default::default());
    for done in [false, true] {
        let at = tick(cx, "line");
        tap(&mut hand, cx, at);
        assert_eq!((shapes(&v, cx), editor(&v, cx, |e| e.clicks.is_empty())), (1, done));
    }
    assert_eq!(read(&v, cx, |v| v.said.clone()), None);
}

#[gpui::test]
fn a_dragged_circle_ends_where_the_finger_lifts(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    let mut hand = Hand::new();
    let radius = |v: &View, cx: &mut VisualTestContext, i: usize| number(v, cx, i, "radius");
    keys(cx, "c");
    let (from, to) = (spot(&v, cx, 13.0, -9.0), spot(&v, cx, 24.0, 3.0));
    hand.drag(cx, from, to - from);
    assert_eq!(shapes(&v, cx), 1);
    assert!((radius(&v, cx, 0) - 11f64.hypot(12.)).abs() < 0.8, "{}", radius(&v, cx, 0));

    tap_on(&mut hand, &v, cx, 60.0, 40.0);
    assert_eq!((shapes(&v, cx), editor(&v, cx, |e| e.clicks.len())), (1, 1), "the next tap starts another");
    let (from, to) = (spot(&v, cx, 45.0, 28.0), spot(&v, cx, 60.0, 31.0));
    hand.drag(cx, from, to - from);
    assert_eq!(shapes(&v, cx), 2);
    assert!((radius(&v, cx, 1) - 9.).abs() < 0.8, "from a tapped center, {}", radius(&v, cx, 1));

    tap_on(&mut hand, &v, cx, -23.0, 11.0);
    tap_on(&mut hand, &v, cx, -23.0, 19.0);
    assert_eq!(shapes(&v, cx), 3);
    assert!((radius(&v, cx, 2) - 8.).abs() < 0.8, "two taps, {}", radius(&v, cx, 2));
}

#[gpui::test]
fn a_finger_that_barely_moved_is_one_point(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    let mut hand = Hand::new();
    keys(cx, "c");
    let from = spot(&v, cx, 13.0, -9.0);
    hand.drag(cx, from, point(px(9.), px(3.)));
    assert_eq!((shapes(&v, cx), editor(&v, cx, |e| e.clicks.len())), (0, 1));
}
