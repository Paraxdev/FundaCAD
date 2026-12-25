use gpui::{point, px, Modifiers, MouseButton, TestAppContext};

use crate::selection::Pick;
use crate::viewport::section_tool::tests::mounted;

#[gpui::test]
fn esc_drops_an_open_box_and_keeps_the_selection(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    let kept = vec![Pick::Body { body: "body1".into() }];
    cx.update(|_, cx| v.update(cx, |v, cx| v.set_selection(kept.clone(), cx)));
    let (from, to) = (point(px(4.), px(5.)), point(px(60.), px(70.)));
    // With no engine session a drag opens no box by itself, so it is opened as the drag would.
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.picking.pressed = None;
            v.area_begin(from, Default::default());
            v.area_to(to, cx);
        })
    });
    assert!(cx.update(|_, cx| v.read(cx).area_open()));

    assert!(cx.update(|_, cx| v.update(cx, |v, cx| v.escape_local(cx))));
    assert!(cx.update(|_, cx| !v.read(cx).area_open()));
    cx.simulate_mouse_move(point(px(90.), px(95.)), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert!(!v.read(cx).area_open());
        assert_eq!(v.read(cx).selection().picks, kept);
    });
    assert!(!cx.update(|_, cx| v.update(cx, |v, cx| v.escape_local(cx))), "the next Esc goes on");
}
