//! The value box of a handle under a finger, at the size of a phone.

use glam::Vec2;
use gpui::{point, px, size, Bounds, Entity, Pixels, Point, TestAppContext, VisualTestContext};

use super::{settled, show_box, steps, Hand};
use crate::edgedrag::Treatment;
use crate::shell::test_app::open;
use crate::viewport::Viewport;

const PHONE: [(f32, f32); 2] = [(412., 891.), (891., 412.)];

fn flat(p: Point<Pixels>) -> Vec2 {
    Vec2::new(p.x.as_f32(), p.y.as_f32())
}

/// Fits the view to a phone and taps an edge of the box.
fn tap_edge(v: &Entity<Viewport>, cx: &mut VisualTestContext, hand: &mut Hand, (w, h): (f32, f32)) {
    cx.simulate_resize(size(px(w), px(h)));
    cx.run_until_parked();
    cx.update(|_, cx| v.update(cx, |v, cx| v.fit_view(cx)));
    while cx.update(|window, cx| {
        window.refresh();
        v.read(cx).win.motion.moving()
    }) {
        cx.run_until_parked();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let edge = cx.update(|_, cx| {
        let v = v.read(cx);
        let b = v.win.bounds;
        let spots = (0..40_000).map(|k| {
            b.origin + point(b.size.width * ((k % 200) as f32 / 200.), b.size.height * ((k / 200) as f32 / 200.))
        });
        let on: Vec<_> = spots.filter(|at| v.picks_ranked(*at, v.edge_reach()).1.is_some()).collect();
        on[on.len() / 2]
    });
    hand.tap(cx, edge);
}

/// Root and tip of the picked edge's handle or the running Fillet's.
fn handle(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> [Point<Pixels>; 2] {
    cx.update(|_, cx| {
        let v = v.read(cx);
        let (root, tip) = match v.blend_target() {
            Some(t) => v.handle_px(t.anchor, v.handle_way(t.anchor, t.tangent).axis(Treatment::Fillet)),
            None => v.blend_handle_frame().and_then(|f| v.handle_px(f.anchor, f.axis())),
        }
        .expect("a handle");
        [root, tip].map(|p| v.win.bounds.origin + point(px(p.x), px(p.y)))
    })
}

fn value_box(cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.debug_bounds("value-popup").expect("the value box")
}

fn gap(b: Bounds<Pixels>, p: Vec2) -> f32 {
    (p - p.clamp(flat(b.origin), flat(b.bottom_right()))).length()
}

/// How near `b` comes to the handle and to where a finger pulls it `on` px past its tip.
fn room(b: Bounds<Pixels>, [root, tip]: [Point<Pixels>; 2], on: f32) -> f32 {
    let (root, tip) = (flat(root), flat(tip));
    let end = tip + (tip - root).normalize() * on;
    (0..=200).map(|i| gap(b, root.lerp(end, i as f32 / 200.))).fold(f32::INFINITY, f32::min)
}

/// The running Fillet's radius.
fn radius(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> f64 {
    steps(v, cx)[2]["radius"].as_f64().unwrap()
}

fn whole(phone: (f32, f32), b: Bounds<Pixels>) -> bool {
    let screen = Bounds::new(Point::default(), size(px(phone.0), px(phone.1)));
    screen.contains(&b.origin) && screen.contains(&b.bottom_right())
}

#[gpui::test]
fn the_box_of_a_pulled_edge_keeps_out_of_the_fingers_way(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    crate::ui::use_fingers();
    gpui::note_pointer(gpui::PointerKind::Touch);
    for phone in PHONE {
        show_box(&v, cx);
        let mut hand = Hand::new();
        tap_edge(&v, cx, &mut hand, phone);
        let at = handle(&v, cx);
        let by = at[1] - at[0];
        let knob = at[0] + by * 0.8;
        hand.pull(cx, knob, by * 0.5);
        let first = value_box(cx);
        assert!(room(first, at, 120.) >= 44., "{phone:?} {first:?} by {at:?}");
        assert!(whole(phone, first), "{phone:?} {first:?}");
        for i in 5..=16 {
            hand.moved(cx, &[(1, knob + by * (i as f32 / 10.))]);
            assert_eq!(value_box(cx).origin, first.origin, "{phone:?} step {i}");
        }
        hand.up(cx, 1, knob + by * 1.6);
        settled(&v, cx);
        assert_eq!(steps(&v, cx).len(), 3);
    }
    gpui::note_pointer(gpui::PointerKind::Mouse);
}

#[gpui::test]
fn the_box_of_fillet_leaves_its_handle_to_the_finger_and_stays(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    crate::ui::use_fingers();
    gpui::note_pointer(gpui::PointerKind::Touch);
    for phone in PHONE {
        show_box(&v, cx);
        let mut hand = Hand::new();
        tap_edge(&v, cx, &mut hand, phone);
        cx.update(|window, cx| crate::commands::run("fillet", window, cx));
        settled(&v, cx);
        cx.run_until_parked();
        let at = handle(&v, cx);
        let by = at[1] - at[0];
        let first = value_box(cx);
        assert!(room(first, at, 120.) >= 44., "{phone:?} {first:?} by {at:?}");
        assert!(whole(phone, first), "{phone:?} {first:?}");
        for (from, to) in [(0.8, 1.4), (0.5, 1.1), (0.9, 0.3)] {
            let (was, from) = (radius(&v, cx), at[0] + by * from);
            hand.pull(cx, from, by * to);
            assert_eq!(value_box(cx).origin, first.origin, "{phone:?} held");
            hand.up(cx, 1, from + by * to);
            settled(&v, cx);
            assert!(radius(&v, cx) > was, "{phone:?} from {from:?}");
            let (now, at) = (value_box(cx), handle(&v, cx));
            assert_eq!(now.origin, first.origin, "{phone:?} let go, {first:?} {now:?} by {at:?}");
        }
        cx.update(|_, cx| v.update(cx, |v, cx| v.finish(false, cx)));
    }
    gpui::note_pointer(gpui::PointerKind::Mouse);
}

/// Runs Fillet on a tapped edge, a phone held upright.
fn fillet(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> (Hand, [Point<Pixels>; 2], Point<Pixels>) {
    crate::ui::use_fingers();
    gpui::note_pointer(gpui::PointerKind::Touch);
    show_box(v, cx);
    let mut hand = Hand::new();
    tap_edge(v, cx, &mut hand, PHONE[0]);
    cx.update(|window, cx| crate::commands::run("fillet", window, cx));
    settled(v, cx);
    cx.run_until_parked();
    (hand, handle(v, cx), number(v, cx))
}

/// The middle of the running tool's number.
fn number(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> Point<Pixels> {
    let id = cx.read(|cx| v.read(cx).running().unwrap().feature.clone());
    let name = format!("tool:{id}:field:0");
    cx.debug_bounds(Box::leak(name.into_boxed_str())).expect("the number").center()
}

fn typing(cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds("number-pad").is_some()
}

#[gpui::test]
fn a_finger_on_the_number_moves_the_box_or_the_handle_under_it_and_a_tap_types(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    let (mut hand, [root, tip], on) = fillet(&v, cx);
    let (first, was, by) = (value_box(cx), radius(&v, cx), point(px(10.), px(60.)));
    hand.drag(cx, on, by);
    assert_eq!(value_box(cx).origin, first.origin + by);
    assert_eq!((radius(&v, cx), typing(cx)), (was, false));

    let knob = root + (tip - root) * 0.8;
    let across = (flat(tip) - flat(root)).normalize().perp() * 32.;
    let near = knob + point(px(across.x), px(across.y));
    let on = number(&v, cx);
    hand.drag(cx, on, near - on);
    let over = value_box(cx);
    assert!(over.contains(&near));
    assert!(flat(number(&v, cx)).distance(flat(near)) < 1.);
    hand.pull(cx, near, (tip - root) * 1.2);
    let clear = value_box(cx);
    assert!(room(clear, [root, tip], 120.) >= 44.);
    hand.up(cx, 1, near + (tip - root) * 1.2);
    settled(&v, cx);
    assert!(radius(&v, cx) > was, "the box kept the finger from the handle");
    assert_eq!(value_box(cx).origin, clear.origin);
    assert!(!typing(cx));

    let chip = cx.debug_bounds("popup-chip-0").unwrap().center();
    let on = number(&v, cx);
    hand.drag(cx, on, knob - chip);
    assert!(cx.debug_bounds("popup-chip-0").unwrap().contains(&knob));
    let was = radius(&v, cx);
    hand.drag(cx, knob, (tip - root) * 0.6);
    settled(&v, cx);
    assert!(radius(&v, cx) > was, "the profile chip kept the finger from the handle");

    let on = number(&v, cx);
    hand.tap(cx, on);
    cx.run_until_parked();
    assert!(typing(cx), "a tap on the number opens the pad");
    gpui::note_pointer(gpui::PointerKind::Mouse);
}

/// A pen sends what a mouse does.
#[gpui::test]
fn a_pen_moves_the_box_by_its_number_and_a_tap_types(app: &mut TestAppContext) {
    use gpui::{Modifiers, MouseButton::Left};
    let Some((_files, v, cx)) = open(app, None) else { return };
    let (_, _, on) = fillet(&v, cx);
    gpui::note_pointer(gpui::PointerKind::Pen);
    let (first, by, none) = (value_box(cx), point(px(10.), px(60.)), Modifiers::none());
    cx.simulate_mouse_down(on, Left, none);
    cx.simulate_mouse_move(on + by * 0.5, Some(Left), none);
    cx.simulate_mouse_move(on + by, Some(Left), none);
    cx.simulate_mouse_up(on + by, Left, none);
    let now = value_box(cx);
    assert_eq!(now.origin, first.origin + by, "{first:?} {now:?}");
    assert!(!typing(cx));
    cx.simulate_click(on + by, none);
    cx.run_until_parked();
    assert!(typing(cx));
    gpui::note_pointer(gpui::PointerKind::Mouse);
}

/// Every tool that shows a box by a handle on a phone, the box off all it is pulled by.
#[gpui::test]
fn no_tool_stands_its_box_on_what_it_is_pulled_by(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    crate::ui::use_fingers();
    gpui::note_pointer(gpui::PointerKind::Touch);
    let mut hand = Hand::new();
    for phone in PHONE {
        for (tool, face) in [
            ("fillet", false),
            ("chamfer", false),
            ("presspull", true),
            ("offset-face", true),
            ("shell", true),
            ("move", true),
            ("extrude", true),
            ("pattern-linear", true),
            ("pattern-circular", true),
        ] {
            show_box(&v, cx);
            tap_edge(&v, cx, &mut hand, phone);
            if face {
                let at = super::on_top(&v, cx);
                hand.tap(cx, at);
            }
            cx.update(|window, cx| crate::commands::run(tool, window, cx));
            settled(&v, cx);
            cx.run_until_parked();
            let b = value_box(cx);
            let h = cx.update(|_, cx| v.update(cx, |v, _| v.value_handles())).expect(tool);
            let near = h
                .lines
                .iter()
                .flat_map(|l| l.windows(2))
                .flat_map(|w| (0..=50).map(|i| gap(b, w[0].lerp(w[1], i as f32 / 50.))));
            let near = near.fold(f32::INFINITY, f32::min);
            assert!(whole(phone, b), "{tool} {phone:?} {b:?}");
            let (root, tip) = (h.lines[0][0], h.lines[0][1]);
            let (knob, by) = (root.lerp(tip, 0.8), (tip - root) * 1.2);
            let at = |p: Vec2| point(px(p.x), px(p.y));
            hand.pull(cx, at(knob), at(by));
            let held = cx.update(|_, cx| v.update(cx, |v, _| v.value_handles())).is_some_and(|h| h.held);
            assert_eq!(value_box(cx).origin, b.origin, "{tool} {phone:?} held");
            hand.up(cx, 1, at(knob + by));
            settled(&v, cx);
            assert!(near >= 44. && held, "{tool} {phone:?} distance {near}, held {held}");
            cx.update(|_, cx| v.update(cx, |v, cx| v.finish(false, cx)));
        }
    }
    gpui::note_pointer(gpui::PointerKind::Mouse);
}
