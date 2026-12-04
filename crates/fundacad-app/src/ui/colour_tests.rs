use super::*;

fn near(a: Hsv, b: Hsv) -> bool {
    (a[0] - b[0]).abs() < 0.1 && (a[1] - b[1]).abs() < 1e-3 && (a[2] - b[2]).abs() < 1e-3
}

#[test]
fn slanted_colours_round_trip_through_hsv() {
    for c in [0x3a7bd5, 0xc0ffee, 0x808080, 0x010203, 0xd53a7b, 0x7bd53a, 0xffffff, 0x000000, 0xfe0001] {
        assert_eq!(hsv_to_rgb(rgb_to_hsv(c)), c, "{c:06x}");
    }
}

#[test]
fn hsv_reads_each_sextant() {
    assert!(near(rgb_to_hsv(0x3a7bd5), [214.84, 0.7277, 0.8353]), "{:?}", rgb_to_hsv(0x3a7bd5));
    assert!(near(rgb_to_hsv(0xd53a7b), [334.84, 0.7277, 0.8353]));
    assert!(near(rgb_to_hsv(0x7bd53a), [94.84, 0.7277, 0.8353]));
    assert!(near(rgb_to_hsv(0x808080), [0.0, 0.0, 0.502]));
    assert_eq!(hsv_to_rgb([120.0, 1.0, 1.0]), 0x00ff00);
    assert_eq!(hsv_to_rgb([214.84, 0.7277, 0.8353]), 0x3a7bd5);
}

#[test]
fn hsv_edges_clamp_and_wrap() {
    assert_eq!(hsv_to_rgb([77.0, 0.0, 0.6]), 0x999999);
    assert_eq!(hsv_to_rgb([77.0, 0.4, 0.0]), 0x000000);
    assert_eq!(hsv_to_rgb([200.0, 1.3, 1.2]), hsv_to_rgb([200.0, 1.0, 1.0]));
    assert_eq!(hsv_to_rgb([200.0, -0.2, 0.5]), hsv_to_rgb([200.0, 0.0, 0.5]));
    assert_eq!(hsv_to_rgb([360.0, 0.8, 0.9]), hsv_to_rgb([0.0, 0.8, 0.9]));
    assert_eq!(hsv_to_rgb([-30.0, 0.8, 0.9]), hsv_to_rgb([330.0, 0.8, 0.9]));
    assert_eq!(hsv_to_rgb([f32::NAN, 0.5, 0.5]), hsv_to_rgb([0.0, 0.5, 0.5]));
    let a = hsv_to_rgb([359.9, 1.0, 1.0]);
    assert_eq!(a >> 16, 0xff);
    assert!(a & 0xff <= 1, "{a:06x}");
}

#[test]
fn a_grey_or_black_keeps_the_held_hue() {
    let held = [214.0, 0.6, 0.7];
    assert_eq!(rehue(0x000000, held), [214.0, 0.6, 0.0]);
    let grey = rehue(0x5a5a5a, held);
    assert!(near(grey, [214.0, 0.0, 0.3529]), "{grey:?}");
    assert!(near(rehue(0x3a7bd5, held), [214.84, 0.7277, 0.8353]));
    assert!(near(rehue(0x010101, held), [214.0, 0.0, 0.0039]));
}

#[test]
fn hex_text_takes_the_fc1_forms() {
    assert_eq!(parse_hex("#3A7BD5"), Some(0x3a7bd5));
    assert_eq!(parse_hex("3a7bd5"), Some(0x3a7bd5));
    assert_eq!(parse_hex("#abc"), Some(0xaabbcc));
    assert_eq!(parse_hex(" #a1c "), Some(0xaa11cc));
    for bad in ["#abcd", "#ggg", "", "#", "#12345", "#1234567", "+12345", "#12 345"] {
        assert_eq!(parse_hex(bad), None, "{bad}");
    }
    assert_eq!(to_hex(0x3a7bd5), "#3a7bd5");
    assert_eq!(to_hex(0x00010a), "#00010a");
    assert_eq!(parse_hex(&to_hex(0xc0ffee)), Some(0xc0ffee));
}
