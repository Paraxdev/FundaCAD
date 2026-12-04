use gpui::{point, px, size, Bounds};

use super::{at, frac, Part};
use crate::ui::colour::hsv_to_rgb;

#[test]
fn the_square_sets_saturation_and_value_and_keeps_the_hue() {
    let held = [214.0, 0.2, 0.9];
    assert_eq!(at(Part::Square, held, (0.75, 0.25)), [214.0, 0.75, 0.75]);
    assert_eq!(at(Part::Square, held, (0.3, 1.0)), [214.0, 0.3, 0.0]);
    assert_eq!(at(Part::Square, held, (0.0, 0.0)), [214.0, 0.0, 1.0]);
}

#[test]
fn the_strip_sets_the_hue_and_keeps_the_rest() {
    let held = [214.0, 0.65, 0.4];
    assert_eq!(at(Part::Hue, held, (0.25, 0.8)), [90.0, 0.65, 0.4]);
    assert_eq!(at(Part::Hue, held, (1.0, 0.1)), [360.0, 0.65, 0.4]);
    assert_eq!(hsv_to_rgb(at(Part::Hue, held, (1.0, 0.1))), hsv_to_rgb(at(Part::Hue, held, (0.0, 0.1))));
}

#[test]
fn a_point_reads_as_fractions_of_the_area_clamped_to_its_edges() {
    let b = Bounds { origin: point(px(30.), px(-12.)), size: size(px(200.), px(80.)) };
    assert_eq!(frac(b, point(px(80.), px(48.))), Some((0.25, 0.75)));
    assert_eq!(frac(b, point(px(10.), px(90.))), Some((0.0, 1.0)));
    assert_eq!(frac(b, point(px(260.), px(-40.))), Some((1.0, 0.0)));
    let flat = Bounds { origin: point(px(30.), px(-12.)), size: size(px(200.), px(0.)) };
    assert_eq!(frac(flat, point(px(80.), px(48.))), None);
}
