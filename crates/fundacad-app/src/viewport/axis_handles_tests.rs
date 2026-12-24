use glam::{DQuat, DVec3, Vec2};
use serde_json::json;

use super::*;

const ORIGIN: DVec3 = DVec3::new(3.0, -2.0, 5.0);
const PROFILE: DVec3 = DVec3::new(7.0, 1.5, -2.0);

fn dir() -> DVec3 {
    DVec3::new(1.0, 2.0, 2.0) / 3.0
}

#[test]
fn a_value_writes_rounded_and_zero_takes_its_key_out() {
    let f = json!({"id": "a", "offset": 3.5, "angle": "turn"});
    assert_eq!(with_value(&f, "offset", -2.12345678), json!({"id": "a", "offset": -2.123457, "angle": "turn"}));
    assert_eq!(with_value(&f, "offset", 4e-7), json!({"id": "a", "angle": "turn"}));
    assert_eq!(with_value(&f, "offset", 6e-7), json!({"id": "a", "offset": 1e-6, "angle": "turn"}));
    assert_eq!(with_value(&f, "lead", 0.0), f);
}

#[test]
fn the_hand_closes_on_a_held_handle_and_opens_over_a_free_one() {
    assert_eq!(cursor(true, false), Some(CursorStyle::ClosedHand));
    assert_eq!(cursor(true, true), Some(CursorStyle::ClosedHand));
    assert_eq!(cursor(false, true), Some(CursorStyle::OpenHand));
    assert_eq!(cursor(false, false), None);
}

#[test]
fn the_arc_is_grabbed_within_nine_pixels_of_its_line() {
    let arc = [Vec2::new(103.0, 41.0), Vec2::new(131.0, 62.0), Vec2::new(140.0, 98.0)];
    assert!(arc_hit(&arc, Vec2::new(117.0, 51.5)));
    let normal = Vec2::new(-21.0, 28.0) / 35.0;
    let mid = Vec2::new(117.0, 51.5);
    assert!(arc_hit(&arc, mid + normal * (ARC_GRAB_PX - 1e-3)));
    assert!(!arc_hit(&arc, mid + normal * (ARC_GRAB_PX + 1e-2)));
    assert!(arc_hit(&arc, Vec2::new(140.0, 98.0 + ARC_GRAB_PX - 1e-3)));
    assert!(!arc_hit(&arc, Vec2::new(140.0, 98.0 + ARC_GRAB_PX + 1e-2)));
    assert!(!arc_hit(&arc[..1], Vec2::new(103.0, 41.0)));
    assert!(!arc_hit(&[], Vec2::new(103.0, 41.0)));
}

fn radial() -> DVec3 {
    let rel = PROFILE - ORIGIN;
    rel - dir() * rel.dot(dir())
}

/// A ray from a slanted eye through the point at `deg` round the axis, `rise` along it from `base`.
fn ray_through(base: DVec3, deg: f64, rise: f64) -> (DVec3, DVec3) {
    let target = base + dir() * rise + DQuat::from_axis_angle(dir(), deg.to_radians()) * radial() * 0.6;
    let eye = target + dir() * 40.0 + DVec3::new(3.0, -1.0, 0.5);
    (eye, target - eye)
}

#[test]
fn the_turn_reads_round_the_axis_from_the_profile_on_the_sweep_end_plane() {
    let base = ORIGIN + dir() * -6.5;
    for deg in [-150.0, -15.0, 37.5, 179.0] {
        let (eye, ray) = ray_through(base, deg, 0.0);
        let turn = cursor_turn(base, dir(), radial(), eye, ray * 2.5).unwrap();
        assert!((turn - deg).abs() < 1e-9, "{turn} != {deg}");
    }
    let (eye, ray) = ray_through(base + dir() * 9.0, 37.5, 0.0);
    let turn = cursor_turn(base, dir(), radial(), eye, ray).unwrap();
    assert!((turn - 37.5).abs() > 1.0);
}

#[test]
fn the_turn_holds_while_the_view_is_edge_on_to_the_plane() {
    let base = ORIGIN + dir() * 2.0;
    let side = radial().cross(dir()).normalize();
    let ray = |k: f64| side + dir() * (k / (1.0 - k * k).sqrt());
    let eye = base + radial() * 0.5 - side * 30.0 + dir() * 4.0;
    assert_eq!(cursor_turn(base, dir(), radial(), eye, ray(0.0)), None);
    assert_eq!(cursor_turn(base, dir(), radial(), eye, ray(-0.099)), None);
    assert!(cursor_turn(base, dir(), radial(), eye, ray(-0.101)).is_some());
    assert_eq!(cursor_turn(base, dir(), radial(), base + dir() * 5.0, -dir()), None);
    let (eye, ray) = ray_through(base, 37.5, 0.0);
    assert_eq!(cursor_turn(base, dir(), radial(), eye, -ray), None);
}
