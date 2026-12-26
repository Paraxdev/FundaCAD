use gpui::{point, px, size, Pixels, Point, TestAppContext, VisualTestContext};

use super::polish_tests::{editor, keys, read, settle, shapes, sketch_on_xy, spot, View};
use crate::shell::test_app::open;
use crate::viewport::finger_tests::Hand;

/// The app on a phone held sideways, 3120 by 1440 pixels at the scale it runs in.
pub(crate) fn phone(app: &mut TestAppContext) -> Option<(View, &mut VisualTestContext)> {
    app.update(|cx| cx.set_global(crate::ui::ForFingers));
    let (_, v, cx) = open(app, None)?;
    high(cx, 640.);
    Some((v, cx))
}

fn high(cx: &mut VisualTestContext, height: f32) {
    cx.simulate_resize(size(px(1387.), px(height)));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

fn tap(hand: &mut Hand, cx: &mut VisualTestContext, at: Point<Pixels>) {
    hand.tap(cx, at);
}

fn part(cx: &mut VisualTestContext, name: String) -> gpui::Bounds<Pixels> {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.debug_bounds(Box::leak(name.into_boxed_str())).expect("the box is up")
}

fn tap_on(hand: &mut Hand, v: &View, cx: &mut VisualTestContext, x: f64, y: f64) {
    let at = spot(v, cx, x, y);
    tap(hand, cx, at);
}

/// The box's tick, a button before its cross.
fn tick(cx: &mut VisualTestContext, tool: &'static str) -> Point<Pixels> {
    part(cx, format!("sketch:size:{tool}:ok")).center()
}

fn number(v: &View, cx: &mut VisualTestContext, i: usize, key: &str) -> f64 {
    editor(v, cx, |e| e.entities[i][key].as_f64().unwrap())
}

#[gpui::test]
fn the_tick_takes_the_shape_as_drawn(app: &mut TestAppContext) {
    let Some((v, cx)) = phone(app) else { return };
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
    let Some((v, cx)) = phone(app) else { return };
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
    let Some((v, cx)) = phone(app) else { return };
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

    tap_on(&mut hand, &v, cx, -25.0, 10.0);
    tap_on(&mut hand, &v, cx, -25.0, 25.0);
    assert_eq!(shapes(&v, cx), 3);
    assert!((radius(&v, cx, 2) - 15.).abs() < 0.8, "two taps, {}", radius(&v, cx, 2));
}

#[gpui::test]
fn a_finger_that_barely_moved_is_one_point(app: &mut TestAppContext) {
    let Some((v, cx)) = phone(app) else { return };
    sketch_on_xy(&v, cx);
    let mut hand = Hand::new();
    keys(cx, "c");
    let from = spot(&v, cx, 13.0, -9.0);
    hand.drag(cx, from, point(px(9.), px(3.)));
    assert_eq!((shapes(&v, cx), editor(&v, cx, |e| e.clicks.len())), (0, 1));
}

fn view(v: &View, cx: &mut VisualTestContext) -> (f32, f32, glam::Vec3) {
    settle(v, cx);
    read(v, cx, |v| (v.win.camera.yaw, v.win.camera.pitch, v.win.camera.target))
}

#[gpui::test]
fn a_drag_whose_tool_ended_places_nothing(app: &mut TestAppContext) {
    let Some((v, cx)) = phone(app) else { return };
    sketch_on_xy(&v, cx);
    let mut hand = Hand::new();
    let (from, to) = (spot(&v, cx, 13.0, -9.0), spot(&v, cx, 24.0, 3.0));
    for key in ["l", "c", "escape"] {
        keys(cx, "c");
        hand.pull(cx, from, to - from);
        keys(cx, key);
        hand.up(cx, 1, to);
        assert_eq!((shapes(&v, cx), editor(&v, cx, |e| e.clicks.len())), (0, 0), "{key}");
    }
}

#[gpui::test]
fn one_finger_turns_the_sketch_view_unless_it_draws(app: &mut TestAppContext) {
    let Some((v, cx)) = phone(app) else { return };
    let mut hand = Hand::new();
    let by = point(px(70.), px(-40.));
    cx.update(|_, cx| v.update(cx, |v, cx| v.begin_sketch(cx)));
    let was = view(&v, cx);
    let mid = read(&v, cx, |v| v.win.bounds.center());
    hand.drag(cx, mid, by);
    assert_ne!(view(&v, cx).0, was.0, "while a plane is picked");
    assert!(read(&v, cx, |v| v.sketch.is_none() && v.sketch_ui.picking));

    sketch_on_xy(&v, cx);
    keys(cx, "r");
    let (a, b) = (spot(&v, cx, -9.0, 7.0), spot(&v, cx, 16.0, 21.0));
    let was = view(&v, cx);
    hand.drag(cx, a, b - a);
    assert_eq!((view(&v, cx), shapes(&v, cx)), (was, 1));
    keys(cx, "escape");
    let edge = spot(&v, cx, 3.0, 7.0);
    tap(&mut hand, cx, edge);
    let picked = editor(&v, cx, |e| e.selected.clone());
    assert_eq!(picked.len(), 1);

    let empty = spot(&v, cx, -31.0, -13.0);
    hand.drag(cx, empty, by);
    let turned = view(&v, cx);
    assert!(turned.0 != was.0 && turned.1 != was.1);
    assert_eq!(editor(&v, cx, |e| e.selected.clone()), picked, "turning the view drops no selection");

    cx.update(|_, cx| v.update(cx, |v, _| v.win.display.sketch.lock_view = true));
    let empty = spot(&v, cx, -31.0, -13.0);
    hand.drag(cx, empty, by);
    assert_eq!(view(&v, cx).0, turned.0);
}

#[gpui::test]
fn more_fingers_move_the_view_and_leave_a_half_drawn_shape(app: &mut TestAppContext) {
    let Some((v, cx)) = phone(app) else { return };
    sketch_on_xy(&v, cx);
    let mut hand = Hand::new();
    keys(cx, "c");
    let (from, to) = (spot(&v, cx, 13.0, -9.0), spot(&v, cx, 24.0, 3.0));
    let half = |v: &View, cx: &mut VisualTestContext| editor(v, cx, |e| (e.clicks.clone(), e.preview()));
    let far = point(px(90.), px(60.));
    for fingers in [2, 3] {
        for dragging in [false, true] {
            let was = view(&v, cx);
            if dragging {
                hand.pull(cx, from, to - from);
            } else {
                tap(&mut hand, cx, from);
                cx.simulate_mouse_move(to, None, Default::default());
                hand.down(cx, 1, to);
            }
            let shape = half(&v, cx);
            assert!(shape.1.is_some());
            for id in 2..=fingers {
                hand.down(cx, id, to + point(px(60. * id as f32), px(8.)));
            }
            let moves: Vec<_> = (1..=fingers)
                .map(|id| (id, if id == 1 { to } else { to + point(px(60. * id as f32), px(8.)) } + far))
                .collect();
            hand.moved(cx, &moves);
            for (id, at) in moves {
                hand.up(cx, id, at);
            }
            let now = view(&v, cx);
            assert_eq!(half(&v, cx), shape, "{fingers} fingers, dragging {dragging}");
            assert_eq!(shapes(&v, cx), 0);
            assert_eq!(now.0 != was.0, fingers == 3, "{fingers} fingers, dragging {dragging}");
            assert!(fingers == 3 || now.2 != was.2, "two pan, dragging {dragging}");
            keys(cx, "escape");
            cx.update(|_, cx| v.update(cx, |v, _| (v.win.camera.yaw, v.win.camera.pitch) = (was.0, was.1)));
            if !editor(&v, cx, |e| e.tool.draws()) {
                keys(cx, "c");
            }
        }
    }
}

#[gpui::test]
fn a_second_finger_takes_a_box_back(app: &mut TestAppContext) {
    let Some((v, cx)) = phone(app) else { return };
    sketch_on_xy(&v, cx);
    let mut hand = Hand::new();
    keys(cx, "r");
    tap_on(&mut hand, &v, cx, -9.0, 7.0);
    tap_on(&mut hand, &v, cx, 16.0, 21.0);
    keys(cx, "escape");
    cx.update(|_, cx| v.update(cx, |v, _| v.win.display.sketch.lock_view = true));
    let (from, to) = (spot(&v, cx, -14.0, 3.0), spot(&v, cx, 22.0, 26.0));
    let picked = |v: &View, cx: &mut VisualTestContext| editor(v, cx, |e| e.selected.len());
    hand.pull(cx, from, to - from);
    assert_eq!(picked(&v, cx), 1);
    let second = to + point(px(50.), px(9.));
    hand.down(cx, 2, second);
    assert_eq!(picked(&v, cx), 0);
    hand.up(cx, 2, second);
    hand.up(cx, 1, to);
    hand.drag(cx, from, to - from);
    assert_eq!((picked(&v, cx), read(&v, cx, |v| v.sketch_ui.boxing.is_none())), (1, true));
}

/// Ends the sketch. True when a half drawn shape is offered back.
fn finish(v: &View, cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| v.update(cx, |v, cx| v.finish_sketch(cx)));
    settle(v, cx);
    read(v, cx, |v| v.dropped.is_some())
}

#[gpui::test]
fn a_half_drawn_shape_comes_back_after_finishing(app: &mut TestAppContext) {
    let Some((v, cx)) = phone(app) else { return };
    sketch_on_xy(&v, cx);
    let mut hand = Hand::new();
    keys(cx, "r");
    tap_on(&mut hand, &v, cx, -9.0, 7.0);
    tap_on(&mut hand, &v, cx, 16.0, 21.0);
    keys(cx, "c");
    tap_on(&mut hand, &v, cx, 13.0, -9.0);
    assert!(!finish(&v, cx), "one point draws nothing");

    cx.update(|_, cx| v.update(cx, |v, cx| v.edit_last_sketch(cx)));
    settle(&v, cx);
    keys(cx, "c");
    tap_on(&mut hand, &v, cx, 13.0, -9.0);
    let rim = spot(&v, cx, 24.0, 3.0);
    cx.simulate_mouse_move(rim, None, Default::default());
    let half = editor(&v, cx, |e| e.preview());
    assert!(finish(&v, cx));
    assert!(read(&v, cx, |v| v.sketch.is_none()));
    cx.update(crate::overlay::press_toast);
    settle(&v, cx);
    assert_eq!((editor(&v, cx, |e| e.preview()), shapes(&v, cx)), (half, 1));
    let at = tick(cx, "circle");
    tap(&mut hand, cx, at);
    assert_eq!((shapes(&v, cx), finish(&v, cx)), (2, false));

    cx.update(|_, cx| v.update(cx, |v, cx| v.edit_last_sketch(cx)));
    settle(&v, cx);
    keys(cx, "l");
    tap_on(&mut hand, &v, cx, -31.0, -12.0);
    tap_on(&mut hand, &v, cx, -3.0, -19.0);
    let on = spot(&v, cx, 24.0, 3.0);
    cx.simulate_mouse_move(on, None, Default::default());
    assert_eq!((shapes(&v, cx), finish(&v, cx)), (3, false), "a line chain has all its lines");
}

#[gpui::test]
fn the_notice_of_another_document_brings_no_shape_back(app: &mut TestAppContext) {
    let Some((v, cx)) = phone(app) else { return };
    sketch_on_xy(&v, cx);
    half_circle(&mut Hand::new(), &v, cx);
    assert!(finish(&v, cx));
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(crate::files::new_document(), cx)).unwrap());
    settle(&v, cx);
    sketch_on_xy(&v, cx);
    assert!(!finish(&v, cx));
    cx.update(crate::overlay::press_toast);
    settle(&v, cx);
    assert!(read(&v, cx, |v| v.sketch.is_none()));
}

#[gpui::test]
fn only_a_tap_on_a_value_asks_for_the_keyboard(app: &mut TestAppContext) {
    let Some((v, cx)) = phone(app) else { return };
    sketch_on_xy(&v, cx);
    let mut hand = Hand::new();
    let up = |cx: &mut VisualTestContext| {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        read(&v, cx, |v| v.win.keyboard)
    };
    keys(cx, "r");
    tap_on(&mut hand, &v, cx, -9.0, 7.0);
    let corner = spot(&v, cx, 16.0, 21.0);
    cx.simulate_mouse_move(corner, None, Default::default());
    keys(cx, "2");
    assert!(!up(cx), "a size typed on a keyboard with keys");
    let field = cx.debug_bounds("sketch:size:rectangle:field:1").expect("the height").center();
    tap(&mut hand, cx, field);
    assert!(up(cx));
    assert_eq!((shapes(&v, cx), editor(&v, cx, |e| e.dims_in.as_ref().unwrap().focus)), (0, 1));
    keys(cx, "1 3");
    let at = tick(cx, "rectangle");
    tap(&mut hand, cx, at);
    assert_eq!((shapes(&v, cx), number(&v, cx, 0, "width"), number(&v, cx, 0, "height")), (1, 2.0, 13.0));
    assert!(!up(cx));

    let (from, to) = (spot(&v, cx, 21.0, -9.0), spot(&v, cx, 33.0, -3.0));
    hand.drag(cx, from, to - from);
    assert_eq!((shapes(&v, cx), up(cx)), (2, false));
}

/// A circle about (13, -9) with its rim at (24, 3), one point placed.
fn half_circle(hand: &mut Hand, v: &View, cx: &mut VisualTestContext) {
    keys(cx, "c");
    tap_on(hand, v, cx, 13.0, -9.0);
    let rim = spot(v, cx, 24.0, 3.0);
    cx.simulate_mouse_move(rim, None, Default::default());
    cx.run_until_parked();
}

#[gpui::test]
fn the_tick_is_as_big_as_a_finger_and_takes_every_tap(app: &mut TestAppContext) {
    let Some((v, cx)) = phone(app) else { return };
    sketch_on_xy(&v, cx);
    let mut hand = Hand::new();
    let edge = point(px(20.), px(-20.));
    for (n, how) in ["at its edge", "held", "twice", "sliding off"].into_iter().enumerate() {
        half_circle(&mut hand, &v, cx);
        let ok = part(cx, "sketch:size:circle:ok".into());
        assert!(ok.size.width >= px(44.) && ok.size.height >= px(44.), "{ok:?}");
        let field = part(cx, "sketch:size:circle:field:0".into());
        assert!(field.size.height >= px(44.), "{field:?}");
        match how {
            "at its edge" => hand.tap(cx, ok.center() + edge),
            "held" => hand.rest(cx, ok.center()),
            "twice" => {
                hand.tap(cx, ok.center());
                hand.tap(cx, ok.center());
            }
            _ => hand.drag(cx, ok.center(), point(px(60.), px(70.))),
        }
        assert_eq!((shapes(&v, cx), editor(&v, cx, |e| e.clicks.len())), (n + 1, 0), "{how}");
    }
    let ok = spot(&v, cx, -40.0, 20.0);
    hand.tap(cx, ok);
    assert_eq!(editor(&v, cx, |e| e.clicks.len()), 1, "a later tap draws again");
}

#[gpui::test]
fn two_fingers_about_the_box_still_move_the_view(app: &mut TestAppContext) {
    let Some((v, cx)) = phone(app) else { return };
    sketch_on_xy(&v, cx);
    let mut hand = Hand::new();
    half_circle(&mut hand, &v, cx);
    let ok = tick(cx, "circle");
    let (was, clicks) = (read(&v, cx, |v| v.win.camera.clone()), editor(&v, cx, |e| e.clicks.clone()));
    let at = |x: f32, y: f32| ok + point(px(x), px(y));
    hand.down(cx, 1, at(-90., 0.));
    hand.down(cx, 2, at(90., 0.));
    hand.moved(cx, &[(1, at(-170., 0.)), (2, at(170., 0.))]);
    settle(&v, cx);
    let near = read(&v, cx, |v| v.win.camera.clone());
    assert_ne!(near.distance, was.distance, "a pinch");
    hand.moved(cx, &[(1, at(-170., 15.)), (2, at(170., 15.))]);
    settle(&v, cx);
    assert_ne!(read(&v, cx, |v| v.win.camera.target), near.target, "a pan");
    hand.up(cx, 1, at(-170., 15.));
    hand.up(cx, 2, at(170., 15.));
    assert_eq!((shapes(&v, cx), editor(&v, cx, |e| e.clicks.clone())), (0, clicks));
}

#[gpui::test]
fn the_cross_gives_the_shape_back_through_undo(app: &mut TestAppContext) {
    let Some((v, cx)) = phone(app) else { return };
    sketch_on_xy(&v, cx);
    let mut hand = Hand::new();
    keys(cx, "c");
    tap_on(&mut hand, &v, cx, 13.0, -9.0);
    let field = part(cx, "sketch:size:circle:field:0".into()).center();
    hand.tap(cx, field);
    keys(cx, "1 4");
    let typed = editor(&v, cx, |e| e.dims_in.clone());
    let toasts = |cx: &mut VisualTestContext| cx.update(|_, cx| crate::overlay::toasts(cx).len());
    let undo = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| v.update(cx, |v, cx| v.undo(cx)));
        settle(&v, cx);
    };
    for by_notice in [true, false] {
        let had = toasts(cx);
        let cross = part(cx, "sketch:size:circle:cancel".into()).center();
        hand.tap(cx, cross);
        assert_eq!((editor(&v, cx, |e| e.clicks.len()), toasts(cx)), (0, had + 1));
        if by_notice {
            cx.update(crate::overlay::press_toast);
            settle(&v, cx);
        } else {
            undo(cx);
        }
        assert_eq!(editor(&v, cx, |e| e.dims_in.clone()), typed, "by the notice {by_notice}");
    }
    assert!(finish(&v, cx), "a typed size is a shape though its rim was never set");
    undo(cx);
    assert_eq!(editor(&v, cx, |e| e.dims_in.clone()), typed);
    let at = tick(cx, "circle");
    hand.tap(cx, at);
    assert_eq!((shapes(&v, cx), number(&v, cx, 0, "radius")), (1, 7.0));

    half_circle(&mut hand, &v, cx);
    keys(cx, "escape");
    let offered = read(&v, cx, |v| v.dropped.is_some());
    assert!(offered && toasts(cx) > 0, "Back is Escape on a phone");
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.sketch_do(cx, |e| {
                e.selected = vec![e.entities[0]["id"].as_str().unwrap().into()];
                e.delete_selected()
            })
        })
    });
    assert_eq!(shapes(&v, cx), 0);
    undo(cx);
    assert_eq!((shapes(&v, cx), editor(&v, cx, |e| e.clicks.len())), (1, 0), "what was done since goes back first");
}

#[gpui::test]
fn with_a_mouse_the_cross_offers_the_shape_and_esc_does_not(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    let toasts = |cx: &mut VisualTestContext| cx.update(|_, cx| crate::overlay::toasts(cx).len());
    let mut had = toasts(cx);
    for (cross, more) in [(false, 0), (true, 1)] {
        half_circle(&mut Hand::new(), &v, cx);
        if cross {
            let at = part(cx, "sketch:size:circle:cancel".into());
            assert_eq!(at.size, size(px(24.), px(24.)));
            super::polish_tests::click(cx, at.center());
        } else {
            keys(cx, "escape");
        }
        assert_eq!((editor(&v, cx, |e| e.clicks.len()), toasts(cx)), (0, had + more));
        had += more;
    }
}

#[gpui::test]
fn a_mouse_draws_on_through_the_chip_of_a_typed_value(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    keys(cx, "c");
    super::polish_tests::click_on(&v, cx, 13.0, -9.0);
    super::polish_tests::click_on(&v, cx, 24.0, 3.0);
    keys(cx, "escape");
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.sketch_do(cx, |e| {
                e.set_tool(crate::sketch::Tool::Offset);
                None
            })
        })
    });
    super::polish_tests::click_on(&v, cx, 24.0, 3.0);
    let away = spot(&v, cx, 27.0, 6.0);
    cx.simulate_mouse_move(away, None, Default::default());
    let chip = part(cx, "sketch-entry".into()).center();
    cx.simulate_mouse_move(chip, None, Default::default());
    let (at, cursor) = (read(&v, cx, |v| v.sketch_point(chip)), editor(&v, cx, |e| e.cursor.clone()));
    assert!(cursor.unwrap().p.distance(at.unwrap()) < 1., "the preview follows");
    super::polish_tests::click(cx, chip);
    assert_eq!(shapes(&v, cx), 2);
}

#[gpui::test]
fn a_mouse_on_the_size_box_does_what_it_did(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    keys(cx, "r");
    super::polish_tests::click_on(&v, cx, -9.0, 7.0);
    let corner = spot(&v, cx, 16.0, 21.0);
    cx.simulate_mouse_move(corner, None, Default::default());
    let field = part(cx, "sketch:size:rectangle:field:1".into()).center();
    super::polish_tests::click(cx, field);
    assert_eq!(editor(&v, cx, |e| (e.dims_in.as_ref().unwrap().focus, e.clicks.len())), (0, 1));
    cx.simulate_mouse_move(corner, None, Default::default());
    let at = tick(cx, "rectangle");
    super::polish_tests::click(cx, at);
    assert_eq!((shapes(&v, cx), editor(&v, cx, |e| e.clicks.len())), (0, 1), "the tick waits for a size");
}

#[gpui::test]
fn the_keyboard_coming_and_going_changes_no_shape(app: &mut TestAppContext) {
    let Some((v, cx)) = phone(app) else { return };
    sketch_on_xy(&v, cx);
    let mut hand = Hand::new();
    half_circle(&mut hand, &v, cx);
    let shape = |v: &View, cx: &mut VisualTestContext| editor(v, cx, |e| (e.clicks.clone(), e.preview()));
    let was = shape(&v, cx);
    let field = part(cx, "sketch:size:circle:field:0".into()).center();
    hand.tap(cx, field);
    for height in [300., 640.] {
        high(cx, height);
        settle(&v, cx);
        assert_eq!((shape(&v, cx), shapes(&v, cx)), (was.clone(), 0), "{height} high");
        assert!(read(&v, cx, |v| v.win.keyboard));
    }
    let at = tick(cx, "circle");
    hand.tap(cx, at);
    assert_eq!((shapes(&v, cx), read(&v, cx, |v| v.win.keyboard)), (1, false));
}
