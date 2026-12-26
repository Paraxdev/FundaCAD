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

fn snaps() -> Snaps {
    Snaps { step: 1.0, planes: vec![-3.0, 20.0, 31.7], grid: Some(5.0), reach: 0.5 }
}

#[test]
fn a_face_near_another_lands_on_its_plane() {
    let g = grip(10.0, 1.0, Motion::Slide);
    assert_eq!(value(&g, 10.0, 21.4, &snaps()), (31.7, Snapped::Face));
    assert_eq!(value(&g, 10.0, 9.8, &snaps()), (20.0, Snapped::Face));
}

#[test]
fn then_on_a_grid_line_then_on_a_round_value() {
    let g = grip(10.0, 1.0, Motion::Slide);
    assert_eq!(value(&g, 10.0, 4.7, &snaps()), (15.0, Snapped::Grid));
    assert_eq!(value(&g, 10.0, 2.3, &snaps()), (12.0, Snapped::Round));
    let none = Snaps { grid: None, ..snaps() };
    assert_eq!(value(&g, 10.0, 4.7, &none), (15.0, Snapped::Round));
}

#[test]
fn a_symmetric_face_snaps_by_where_it_sits() {
    let g = grip(10.0, 2.0, Motion::Slide);
    assert_eq!(value(&g, 5.0, 14.8, &snaps()), (40.0, Snapped::Face));
}

#[test]
fn fine_steps_a_tenth_and_snaps_to_nothing_else() {
    let g = grip(10.0, 1.0, Motion::Slide);
    assert_eq!(value(&g, 10.0, 9.84, &snaps().fine()), (19.8, Snapped::Round));
}

#[test]
fn round_and_turning_faces_only_take_round_values() {
    let g = grip(10.0, -2.0, Motion::Radial);
    assert_eq!(value(&g, 10.0, 0.2, &snaps()), (10.0, Snapped::Round));
    let turn = grip(90.0, 5.0, Motion::Turn);
    let s = Snaps { step: 5.0, ..snaps() };
    assert_eq!(value(&turn, 0.0, 3.1, &s), (105.0, Snapped::Round));
    assert_eq!(value(&turn, 0.0, 100.0, &s), (359.9, Snapped::Round));
}

#[test]
fn a_snap_never_crosses_zero() {
    let g = grip(4.0, 1.0, Motion::Slide);
    assert_eq!(value(&g, 4.0, -7.0, &snaps()).0, 0.1);
}

#[test]
fn the_grid_counts_only_along_a_world_axis_and_planes_merge() {
    assert_eq!(grid_along(-Vec3::Y, 10.0), Some(10.0));
    assert_eq!(grid_along(Vec3::new(1.0, 1.0, 0.0).normalize(), 10.0), None);
    assert_eq!(planes([3.0, 1.0, 3.00001, f32::NAN]), vec![1.0, 3.0]);
}

#[test]
fn the_step_follows_the_zoom() {
    assert_eq!(step(0.1), 0.5);
    assert_eq!(step(-1.0), 5.0);
}
