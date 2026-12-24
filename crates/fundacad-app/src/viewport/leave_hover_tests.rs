use gpui::{point, px, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext};

use crate::selection::Pick;
use crate::viewport::point_pick::tests::place;
use crate::viewport::renderer::WHOLE;
use crate::viewport::section_tool::tests::mounted;
use crate::viewport::Viewport;

pub(super) fn hover(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.run_until_parked();
}

/// The middle of a face of the slanted box that is turned to the eye.
pub(super) fn face_middle(v: &Viewport) -> Point<Pixels> {
    let mids =
        [[6.0, 0.0, 0.0], [-6.0, 0.0, 0.0], [0.0, 4.0, 0.0], [0.0, -4.0, 0.0], [0.0, 0.0, 3.0], [0.0, 0.0, -3.0]];
    let eye = v.win.camera.eye();
    let at = mids
        .into_iter()
        .map(glam::Vec3::from_array)
        .min_by(|a, b| place(*a).distance(eye).total_cmp(&place(*b).distance(eye)));
    v.to_screen(place(at.unwrap())).unwrap()
}

#[gpui::test]
fn leaving_the_view_drops_the_hover_so_a_row_can_light_its_face(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    let at = cx.update(|_, cx| face_middle(v.read(cx)));
    hover(cx, at);
    assert!(cx.update(|_, cx| v.read(cx).hover.is_some() && v.read(cx).hover_key().is_some()));

    hover(cx, point(px(-40.), px(-40.)));
    cx.update(|_, cx| {
        let view = v.read(cx);
        assert!(view.hover.is_none() && view.picking.hover_edge.is_none() && view.picking.drag_edge.is_none());
        assert_eq!(view.hover_key(), None);
        v.update(cx, |v, cx| v.set_highlight(Some(("body1".into(), WHOLE)), cx));
        assert_eq!(v.read(cx).hover_key(), Some((0, WHOLE, false)));
    });
}

#[gpui::test]
fn leaving_with_a_press_held_keeps_the_hover(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    let at = cx.update(|_, cx| face_middle(v.read(cx)));
    hover(cx, at);
    cx.update(|_, cx| v.update(cx, |v, _| v.picking.pressed = Some((at, Default::default()))));
    hover(cx, point(px(-40.), px(-40.)));
    assert!(cx.update(|_, cx| v.read(cx).hover.is_some()));
}

#[gpui::test]
fn a_click_after_coming_back_takes_the_face_again(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    let at = cx.update(|_, cx| face_middle(v.read(cx)));
    hover(cx, at);
    hover(cx, point(px(-40.), px(-40.)));
    hover(cx, at);
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    let picks = cx.update(|_, cx| v.read(cx).selection().picks.clone());
    assert_eq!(picks, [Pick::Body { body: "body1".into() }]);
}
