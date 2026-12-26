use super::fitted;

#[test]
fn a_large_tablet_keeps_the_systems_scale() {
    assert_eq!(fitted(2., 2560, 1600), 2.);
}

#[test]
fn a_small_or_upright_screen_shrinks_until_the_app_fits() {
    let upright = fitted(2., 1600, 2560);
    assert_eq!(upright, 1.6);
    assert_eq!(1600. / upright, 1000.);
    assert_eq!(fitted(3., 2400, 1080), 1080. / 640.);
}

#[test]
fn the_scale_never_drops_below_one() {
    assert_eq!(fitted(2., 720, 1280), 1.);
    assert_eq!(fitted(f32::NAN, 0, 0), 1.);
}
