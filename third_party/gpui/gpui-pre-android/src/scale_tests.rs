use super::fitted;

/// The logical size `width` by `height` physical pixels give.
fn logical(density: f32, font: f32, width: i32, height: i32) -> (f32, f32) {
    let scale = fitted(density, font, width, height);
    ((width as f32 / scale).round(), (height as f32 / scale).round())
}

#[test]
fn a_large_tablet_keeps_the_systems_scale() {
    assert_eq!(fitted(2., 1., 2560, 1600), 2.);
}

#[test]
fn a_phone_and_a_small_tablet_keep_the_systems_scale_too() {
    assert_eq!(logical(3.5, 1., 3120, 1440), (891., 411.));
    assert_eq!(logical(3.5, 1., 1440, 3120), (411., 891.));
    assert_eq!(fitted(2., 1., 1600, 2560), 2.);
    assert_eq!(fitted(2., 1., 720, 1280), 2.);
}

#[test]
fn a_larger_font_enlarges_the_app_while_it_still_fits() {
    assert_eq!(fitted(2., 1.1, 2560, 1600), 2.2);
    // 1280 by 800 has room for 1.25 before the desktop layout no longer fits.
    assert_eq!(fitted(2., 1.5, 2560, 1600), 2.5);
    assert_eq!(logical(3.5, 2., 3120, 1440), (780., 360.));
}

#[test]
fn a_smaller_font_never_shrinks_what_a_finger_hits() {
    assert_eq!(fitted(3.5, 0.8, 3120, 1440), 3.5);
    assert_eq!(fitted(3.5, f32::NAN, 3120, 1440), 3.5);
}

#[test]
fn the_scale_never_drops_below_one() {
    assert_eq!(fitted(0.75, 1., 720, 1280), 1.);
    assert_eq!(fitted(f32::NAN, 1., 0, 0), 1.);
}
