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
