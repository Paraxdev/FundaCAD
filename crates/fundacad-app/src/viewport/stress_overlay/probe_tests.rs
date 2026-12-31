use glam::Vec3;

use super::{ring, round4};

#[test]
fn a_spot_ring_lies_round_its_centre_across_the_normal() {
    let at = Vec3::new(1., 2., 3.);
    let n = Vec3::new(0., 0., 2.);
    let pts = ring(at, n, 5.);
    assert_eq!(pts.first(), pts.last());
    for p in &pts {
        assert!(((*p - at).length() - 5.).abs() < 1e-4);
        assert!((*p - at).dot(Vec3::Z).abs() < 1e-4);
    }
    assert!(ring(at, Vec3::ZERO, 1.).iter().all(|p| ((*p - at).length() - 1.).abs() < 1e-4));
}

#[test]
fn a_placed_spot_keeps_four_decimals() {
    assert_eq!(round4(1.234_56), 1.2346);
    assert_eq!(round4(-0.000_01), 0.);
    assert!(round4(-0.000_01).is_sign_positive());
}

#[test]
fn the_readout_goes_when_the_pointer_leaves_the_view() {
    use gpui::{AppContext as _, TestAppContext};

    use crate::theme::ActiveTheme as _;
    use crate::viewport::Viewport;

    let mut app = TestAppContext::single();
    app.update(|cx| crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx));
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.stress.probe.mode = super::Mode::Probe;
            v.stress.probe.cursor = Some((glam::Vec2::new(10., 10.), "12 MPa".into()));
            assert!(v.stress_layer(cx.theme()).is_some());
            v.stress_left(cx);
            assert!(v.stress.probe.cursor.is_none() && v.stress_layer(cx.theme()).is_none());
            assert_eq!(v.stress.probe.mode, super::Mode::Probe, "probing goes on");
        })
    });
}
