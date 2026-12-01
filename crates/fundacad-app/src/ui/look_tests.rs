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
