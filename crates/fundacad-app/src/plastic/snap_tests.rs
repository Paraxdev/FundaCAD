use glam::Vec3;

use super::*;
use crate::plastic::Driver;

fn grip(start: f64, rate: f64, motion: Motion) -> Grip {
    Grip {
        feature: "ex1".into(),
        driver: Driver::Field { feature: "ex1".into(), field: "distance".into() },
        start,
        rate,
        shift: None,
        mirror: None,
        press_pull: None,
        through: None,
        motion,
    }
}

/// A tenth of a mm per pixel, so a target pulls from 0.4 mm and holds within 0.2.
fn snaps() -> Snaps {
    Snaps { per_px: 0.1, fine: false, planes: vec![-3.0, 10.0, 20.0, 31.7], grid: Some(7.0) }
}

#[test]
fn a_face_near_another_lands_on_its_plane_and_lets_go_without_a_jump() {
    let g = grip(10.0, 1.0, Motion::Slide);
    let at = |t: f32| value(&g, 10.0, t, &snaps());
    assert_eq!([at(21.55), at(21.85)], [(31.7, Snapped::Face); 2]);
    assert_eq!([at(21.4), at(22.0)], [(31.5, Snapped::Round), (31.9, Snapped::Round)]);
    assert_eq!([at(21.2), at(22.2)], [(31.2, Snapped::Round), (32.2, Snapped::Round)]);
}

#[test]
fn a_whole_pull_moves_with_every_pixel_or_rests_on_a_target() {
    let g = grip(10.0, 1.0, Motion::Slide);
    let all: Vec<f64> = (0..=300).map(|i| value(&g, 10.0, i as f32 * 0.1, &snaps()).0).collect();
    for (i, w) in all.windows(2).enumerate() {
        let step = w[1] - w[0];
        assert!((-1e-9..=0.2 + 1e-5).contains(&step), "{step} at {i}");
        assert!((w[1] - (10.1 + i as f64 * 0.1)).abs() <= 0.2 + 1e-5, "{} at {i}", w[1]);
    }
    let still = all.windows(2).filter(|w| w[0] == w[1]).count();
    assert!(still < 75, "{still} of 300 rest on a target");
}

#[test]
fn a_grid_line_then_a_round_value_pull_too() {
    let g = grip(10.0, 1.0, Motion::Slide);
    assert_eq!(value(&g, 10.0, 18.1, &snaps()), (28.0, Snapped::Grid));
    assert_eq!(value(&g, 10.0, 15.1, &snaps()), (25.0, Snapped::Round));
    assert_eq!(value(&g, 10.0, 12.3, &snaps()), (22.3, Snapped::Round));
}

#[test]
fn a_symmetric_face_snaps_by_where_it_sits() {
    let g = grip(10.0, 2.0, Motion::Slide);
    let s = Snaps { per_px: 0.2, ..snaps() };
    assert_eq!(value(&g, 5.0, 14.9, &s), (40.0, Snapped::Face));
}

#[test]
fn fine_steps_a_tenth_and_snaps_to_nothing() {
    let g = grip(10.0, 1.0, Motion::Slide);
    assert_eq!(value(&g, 10.0, 21.68, &snaps().fine()), (31.68, Snapped::Round));
}

#[test]
fn taking_hold_keeps_an_odd_value() {
    let g = grip(10.0372, 1.0, Motion::Slide);
    assert_eq!([0.0, 0.05, -0.15].map(|t| value(&g, 5.0, t, &snaps()).0), [10.0372; 3]);
    assert_eq!(value(&g, 5.0, 0.0, &snaps().fine()).0, 10.0372);
}

#[test]
fn round_and_turning_faces_follow_and_know_no_planes() {
    let g = grip(10.0, -2.0, Motion::Radial);
    assert_eq!(value(&g, 10.0, 0.86, &Snaps { per_px: -0.2, ..snaps() }), (8.3, Snapped::Round));
    let turn = grip(90.0, 5.0, Motion::Turn);
    let s = Snaps { per_px: 0.5, ..snaps() };
    assert_eq!(value(&turn, 0.0, 3.34, &s), (106.7, Snapped::Round));
    assert_eq!(value(&turn, 0.0, 100.0, &s), (359.9, Snapped::Round));
}

#[test]
fn a_pull_never_crosses_zero() {
    let g = grip(4.0, 1.0, Motion::Slide);
    assert_eq!(value(&g, 4.0, -7.0, &snaps()).0, 0.1);
}

#[test]
fn the_grid_counts_only_along_a_world_axis_and_planes_merge() {
    assert_eq!(grid_along(-Vec3::Y, 10.0), Some(10.0));
    assert_eq!(grid_along(Vec3::new(1.0, 1.0, 0.0).normalize(), 10.0), None);
    assert_eq!(planes([3.0, 1.0, 3.00001, f32::NAN]), vec![1.0, 3.0]);
}
