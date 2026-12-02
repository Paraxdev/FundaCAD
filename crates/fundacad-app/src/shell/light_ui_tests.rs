use super::{apply, fields_of, parse_hex, retype};
use crate::viewport::lights::{Kind, Light};

#[test]
fn a_hex_colour_needs_six_digits() {
    assert_eq!(parse_hex("#ff8000"), Some(0xff8000));
    assert_eq!(parse_hex(" 00ff00 "), Some(0x00ff00));
    assert_eq!(parse_hex("#fff"), None);
    assert_eq!(parse_hex("zzzzzz"), None);
}

#[test]
fn typed_values_outside_their_range_are_refused() {
    let l = Light::new(Kind::Spot, "a", "a");
    assert!(apply(&l, "cone", "0").is_none());
    assert!(apply(&l, "cone", "200").is_none());
    assert_eq!(apply(&l, "cone", "45").unwrap().spot_angle, 45.0);
    assert_eq!(apply(&l, "blend", "50").unwrap().spot_blend, 0.5);
    assert!(apply(&l, "power", "-1").is_none());
    assert!(apply(&l, "width", "0").is_none());
}

#[test]
fn a_light_keeps_its_brightness_on_the_model_when_its_kind_changes() {
    let mut l = Light::new(Kind::Point, "a", "a");
    l.position = [1000.0, 0.0, 0.0];
    l.power = 100.0;
    let sun = retype(&l, Kind::Sun, [0.0; 3]);
    let back = retype(&sun, Kind::Point, [0.0; 3]);
    assert!((back.power - 100.0).abs() < 0.01);
    assert_eq!(sun.kind, Kind::Sun);
    assert!((sun.power - 100.0 / (4.0 * std::f64::consts::PI)).abs() < 0.01);
}

#[test]
fn each_kind_shows_the_fields_it_uses() {
    assert!(fields_of(Kind::Spot).contains(&"cone"));
    assert!(fields_of(Kind::Area).contains(&"width"));
    assert!(!fields_of(Kind::Point).contains(&"cone"));
}
