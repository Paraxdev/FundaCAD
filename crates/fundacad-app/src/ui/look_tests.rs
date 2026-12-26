use super::*;
// gpui::* brings its own `test` attribute in through the glob.
use std::prelude::v1::test;

#[test]
fn disabled_kills_hover_and_press() {
    let s = Status { disabled: true, ..Status::ACTIVE };
    assert_eq!((s.hot(), s.pressed()), (0., 0.));
    assert_eq!((Status::ACTIVE.hot(), Status::ACTIVE.pressed()), (1., 1.));
    assert_eq!(Status::REST.with_on(true), Status::ON);
}

#[test]
fn lerp_is_exact_at_the_ends() {
    let (a, b) = (Rgb::BLACK, Rgb::WHITE);
    assert_eq!(lerp(a, b, 0.), a);
    assert_eq!(lerp(a, b, 1.), b);
    assert_eq!(Status::ALL.len(), 6);
}

fn boxed(w: Option<f32>, h: Option<f32>, pad: Pad) -> Look {
    let mut l = Look::new(&crate::ui::tokens::tests::theme(crate::theme::palette::NOIR_ID));
    (l.w, l.h, l.pad, l.text, l.edge_w) = (w, h, pad, 12., 1.);
    l
}

#[test]
fn a_press_shrinks_a_fixed_box_inside_a_margin_that_keeps_its_place() {
    let base = boxed(Some(30.), Some(22.), Pad::yx(2., 3.));
    let full = base.clone().press(0.5, Status::ACTIVE);
    assert_eq!(full, Look { w: Some(15.), h: Some(11.), inset: (7.5, 5.5), ..base.clone() });
    let half = base.clone().press(0.5, Status { press: 0.5, ..Status::HOVER });
    assert_eq!(half, Look { w: Some(22.5), h: Some(16.5), inset: (3.75, 2.75), ..base.clone() });
}

#[test]
fn a_press_takes_an_auto_box_inset_from_its_padding_and_no_more() {
    // 6 + 6 padding, 16 line, 2 border: 30 tall, so half the height is 7.5 a side, more than the 6 of the y padding.
    let base = boxed(None, None, Pad::yx(6., 10.));
    let l = base.clone().press(0.5, Status::ACTIVE);
    assert_eq!(l, Look { pad: Pad(0., 2.5, 0., 2.5), inset: (7.5, 6.), ..base });
}

#[test]
fn no_press_or_a_disabled_press_leaves_the_box_alone() {
    let base = boxed(Some(30.), None, Pad::yx(6., 10.));
    assert_eq!(base.clone().press(0.94, Status::HOVER), base);
    assert_eq!(base.clone().press(0.94, Status { disabled: true, ..Status::ACTIVE }), base);
    assert_eq!(base.clone().press(1., Status::ACTIVE), base);
}
