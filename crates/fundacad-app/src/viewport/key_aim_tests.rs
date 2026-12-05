use glam::Vec3;

use super::*;
use crate::viewport::studio::{DEFAULT_KEY_AZIMUTH, DEFAULT_KEY_ELEVATION};

#[test]
fn angles_read_back_the_direction_they_make() {
    let (az, el) = key_angles(Vec3::from_array(key_direction(DEFAULT_KEY_AZIMUTH, DEFAULT_KEY_ELEVATION)));
    assert!((az - DEFAULT_KEY_AZIMUTH).abs() < 1e-3 && (el - DEFAULT_KEY_ELEVATION).abs() < 1e-3);
    assert_eq!(key_angles(Vec3::Z), (0.0, 90.0));
}

#[test]
fn a_swing_past_half_a_turn_reads_the_short_way_round() {
    assert_eq!(fold(190.0), -170.0);
    assert_eq!(fold(-180.0), 180.0);
    assert_eq!(fold(45.0), 45.0);
}

#[test]
fn a_drag_turns_the_light_by_the_move_and_snaps_it() {
    let start = (0.0, 0.0);
    let (az, el) = aimed(start, Vec3::X, Vec3::new(1.0, 1.0, 0.0).normalize(), 5.0);
    assert!((az - 45.0).abs() < 1e-3 && el.abs() < 1e-3, "{az} {el}");
    let (az, _) = aimed(start, Vec3::X, Vec3::new(1.0, 0.03, 0.0).normalize(), 5.0);
    assert_eq!(az, 0.0);
    let (az, _) = aimed(start, Vec3::X, Vec3::new(1.0, 0.03, 0.0).normalize(), 0.0);
    assert!(az > 1.0);
}

#[test]
fn the_aim_point_is_on_the_near_side_or_the_outline_under_a_miss() {
    let hit = aim_point(Vec3::new(0.0, -10.0, 0.0), Vec3::Y, Vec3::ZERO, 2.0);
    assert!(hit.distance(Vec3::new(0.0, -2.0, 0.0)) < 1e-5);
    let miss = aim_point(Vec3::new(5.0, -10.0, 0.0), Vec3::Y, Vec3::ZERO, 2.0);
    assert!(miss.distance(Vec3::new(2.0, 0.0, 0.0)) < 1e-5);
}
