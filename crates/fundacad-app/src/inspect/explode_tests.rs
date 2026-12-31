use glam::Vec3;

use super::{offsets, Way};

fn cube(at: [f32; 3], half: f32) -> Option<(Vec3, Vec3)> {
    let at = Vec3::from(at);
    Some((at - Vec3::splat(half), at + Vec3::splat(half)))
}

#[test]
fn the_outermost_parts_move_by_the_distance_and_a_missing_one_stays() {
    let row = [cube([-10., 0., 0.], 5.), None, cube([0., 0., 0.], 5.), cube([10., 0., 0.], 5.)];
    let out = offsets(&row, Way::Center, 30.0);
    assert_eq!(out, [Vec3::X * -30.0, Vec3::ZERO, Vec3::ZERO, Vec3::X * 30.0]);
    assert_eq!(offsets(&row, Way::Center, 0.0), [Vec3::ZERO; 4]);
    assert_eq!(offsets(&row[..2], Way::Center, 30.0), [Vec3::ZERO; 2], "one part has nowhere to go");
    assert!(offsets(&[], Way::Center, 30.0).is_empty());
}

#[test]
fn along_an_axis_the_parts_keep_their_order_in_even_steps() {
    let stack = [cube([0., 0., 40.], 5.), cube([9., 0., 0.], 5.), cube([-9., 0., 0.], 5.), cube([0., 0., 5.], 5.)];
    let out = offsets(&stack, Way::Axis(2), 20.0);
    assert_eq!(out, [Vec3::Z * 20.0, Vec3::Z * -20.0, Vec3::Z * -20.0, Vec3::ZERO], "two on one level stay level");
}

#[test]
fn a_long_row_of_close_parts_spreads_along_its_axis() {
    let row: Vec<_> = (0..3000).map(|i| cube([i as f32, 4., -7.], 0.5)).collect();
    let out = offsets(&row, Way::Axis(0), 50.0);
    assert_eq!((out[0], out[2999]), (Vec3::X * -50.0, Vec3::X * 50.0));
    assert!(out.windows(2).all(|w| w[0].x <= w[1].x));
}

#[test]
fn parts_around_one_middle_still_come_apart() {
    let nested = [cube([0.; 3], 10.), cube([0.; 3], 5.), cube([0.; 3], 2.)];
    for way in Way::ALL {
        let out = offsets(&nested, way, 10.0);
        assert_ne!(out[0], out[1], "{way:?}");
        assert_ne!(out[1], out[2], "{way:?}");
    }
}
