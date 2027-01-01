use super::{apply, fields_of, parse_hex, place, place_text, retype};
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
fn a_light_moved_while_it_was_a_point_shines_at_its_spot_again() {
    let centre = [0.0; 3];
    let spot = Light::new(Kind::Spot, "a", "a").moved([0.0, 0.0, 100.0], centre);
    for (target, look) in [(Some([100.0, 0.0, 0.0]), [0.0, 0.0, -1.0]), (None, [-1.0, 0.0, 0.0])] {
        let bulb = retype(&spot.aimed(target, centre), Kind::Point, centre);
        let back =
            retype(&bulb.moved([100.0, 0.0, if target.is_some() { 100.0 } else { 0.0 }], centre), Kind::Spot, centre);
        assert_eq!((back.target, back.direction), (target, look));
    }
}

#[test]
fn a_typed_place_keeps_the_light_aimed_and_a_wrong_one_says_why() {
    let centre = [10.0, 0.0, 0.0];
    let l = Light::new(Kind::Area, "a", "a").aimed(None, centre);
    assert_eq!(place_text(&l, "target0"), None, "no spot, no fields for it");
    let up = place(&l, "position0", "10", centre).unwrap();
    assert_eq!((up.position, up.direction), ([10.0, 0.0, 100.0], [0.0, 0.0, -1.0]));
    let own = up.aimed(Some([10.0, 50.0, 100.0]), centre);
    let lower = place(&own, "target2", "0", centre).unwrap();
    assert_eq!(lower.target, Some([10.0, 50.0, 0.0]));
    assert!(lower.direction[2] < -0.8);
    assert!(place(&own, "target2", "low", centre).unwrap_err().contains("low"));
    assert!(place(&own, "position1", "1e9", centre).unwrap_err().contains("1000000"));
}

#[test]
fn each_kind_shows_the_fields_it_uses() {
    assert!(fields_of(Kind::Spot).contains(&"cone"));
    assert!(fields_of(Kind::Area).contains(&"width"));
    assert!(!fields_of(Kind::Point).contains(&"cone"));
}
