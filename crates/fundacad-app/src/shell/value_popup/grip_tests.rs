use gpui::{point, px, size, Bounds, Modifiers, MouseButton, Pixels, Point, TestAppContext};

use super::{Placement, S_3};

fn at(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

fn showing() -> Placement {
    Placement {
        stage: Bounds::new(at(10., 50.), size(px(900.), px(600.))),
        popup: Bounds::new(at(200., 125.), size(px(210.), px(30.))),
        ..Placement::default()
    }
}

#[test]
fn a_click_keeps_following_and_a_drag_uses_the_rendered_origin_until_reset() {
    let mut p = showing();
    p.press(at(213., 140.), false);
    p.moved(at(215., 141.));
    assert!(p.placed().is_none());
    p.moved(at(313., 200.));
    assert_eq!(p.placed().unwrap().0, at(300., 185.));
    p.press(at(313., 200.), true);
    assert!(p.placed().is_none());
    p.moved(at(412., 415.));
    assert!(p.placed().is_none());
}

#[test]
fn a_resize_keeps_the_grip_and_wrapped_popup_on_stage() {
    let mut p = showing();
    p.manual = Some(at(5000., 5000.));
    assert_eq!(p.placed().unwrap().0, at(700. - S_3, 620. - S_3));
    p.stage.size = size(px(400.), px(340.));
    p.popup.size = size(px(320.), px(120.));
    assert_eq!(p.placed().unwrap().0, at(90. - S_3, 270. - S_3));
    p.popup.size = size(px(500.), px(400.));
    assert_eq!(p.placed().unwrap().0, at(10. + S_3, 50. + S_3));
}

#[test]
fn moving_offset_face_keeps_the_input_focused_and_cancel_ends_the_showing() {
    use crate::shell::regions::tests::with_bodies;
    use crate::viewport::scene::tests::block;
    use glam::Vec3;
    let mut app = TestAppContext::single();
    let mut body = block(Vec3::splat(-5.), Vec3::splat(5.), "box");
    body.id = "body1".into();
    let Some((v, _, cx)) = with_bodies(&mut app, crate::files::new_document(), vec![body]) else { return };
    for action in ["go-model", "offset-face"] {
        cx.update(|window, cx| crate::commands::run(action, window, cx));
        cx.run_until_parked();
    }
    cx.simulate_keystrokes("] enter");
    cx.run_until_parked();
    let start = cx.debug_bounds("tool-popup-grip").expect("visible grip").center();
    let dest = start + at(-80., 60.);
    let mods = Modifiers::default();
    cx.simulate_mouse_move(start, None, mods);
    cx.simulate_mouse_down(start, MouseButton::Left, mods);
    cx.simulate_mouse_move(dest, Some(MouseButton::Left), mods);
    cx.simulate_mouse_up(dest, MouseButton::Left, mods);
    cx.run_until_parked();
    let moved = cx.debug_bounds("tool-popup-grip").unwrap().center();
    assert!((moved.x - dest.x).abs() <= px(1.) && (moved.y - dest.y).abs() <= px(1.));
    assert!(cx.update(|w, _| w.context_stack().iter().any(|c| c.contains("Input"))));
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(cx.read(|cx| v.read(cx).running().is_none()));
    assert!(cx.debug_bounds("tool-popup-grip").is_none());
}
