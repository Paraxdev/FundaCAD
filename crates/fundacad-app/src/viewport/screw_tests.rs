use glam::{DQuat, DVec3};
use serde_json::json;

use super::*;

const ORIGIN: DVec3 = DVec3::new(3.0, -2.0, 5.0);

fn dir() -> DVec3 {
    DVec3::new(1.0, 2.0, 2.0) / 3.0
}

fn near(a: DVec3, b: DVec3) {
    assert!((a - b).abs().max_element() < 1e-9, "{a} != {b}");
}

#[test]
fn the_axis_reads_a_world_name_or_a_line() {
    let line = revolve_axis(&json!({"axis": {"origin": [3, -2, 5], "dir": [1, 2, 2]}})).unwrap();
    assert_eq!(line.0, ORIGIN);
    near(line.1, dir());
    assert_eq!(revolve_axis(&json!({"axis": "X"})), Some((DVec3::ZERO, DVec3::X)));
    assert_eq!(revolve_axis(&json!({"axis": "Y"})), Some((DVec3::ZERO, DVec3::Y)));
    assert_eq!(revolve_axis(&json!({"axis": "Z"})), Some((DVec3::ZERO, DVec3::Z)));
    assert_eq!(
        revolve_axis(&json!({"axis": {"origin": [1, 2, 3], "dir": [0, 0, 0]}})),
        Some((DVec3::new(1.0, 2.0, 3.0), DVec3::Z))
    );
    assert_eq!(revolve_axis(&json!({"axis": {"dir": [0, -4, 0]}})), Some((DVec3::ZERO, -DVec3::Y)));
    assert_eq!(revolve_axis(&json!({"axis": 4})), None);
    assert_eq!(revolve_axis(&json!({})), None);
}

#[test]
fn the_pitch_is_the_rise_per_turn() {
    assert_eq!(rise_of(-540.0, -5.0), 7.5);
    assert_eq!(pitch_from_rise(7.5, -540.0), Some(-5.0));
    assert_eq!(pitch_from_rise(3.0, 90.0), Some(12.0));
    assert_eq!(pitch_from_rise(7.5, 0.0), None);
}

#[test]
fn a_drag_pitch_stops_at_the_profile_past_one_turn() {
    assert_eq!(clamp_drag_pitch(0.4, 2.0, 360.0), 0.4);
    assert_eq!(clamp_drag_pitch(0.4, 2.0, -360.0), 0.4);
    assert_eq!(clamp_drag_pitch(0.4, 2.0, 361.0), 2.0);
    assert_eq!(clamp_drag_pitch(-0.4, 2.0, 361.0), -2.0);
    assert_eq!(clamp_drag_pitch(2.0, 2.0, 720.0), 2.0);
    assert_eq!(clamp_drag_pitch(-3.5, 2.0, 720.0), -3.5);
    assert_eq!(clamp_drag_pitch(1e-10, 2.0, 720.0), 0.0);
    assert_eq!(clamp_drag_pitch(0.0, 2.0, 720.0), 0.0);
    assert_eq!(clamp_drag_pitch(0.4, 0.0, 720.0), 0.4);
}

#[test]
fn helix_segments_follow_the_turns_within_bounds() {
    assert_eq!(helix_segments(0.0), 2);
    assert_eq!(helix_segments(90.0), 4);
    assert_eq!(helix_segments(-720.0), 32);
    assert_eq!(helix_segments(360.0 * 500.0), 2000);
    assert_eq!(helix_segments(f64::NAN), 2);
}

#[test]
fn the_screw_path_runs_from_the_profile_to_the_sweep_end() {
    let at = DVec3::new(7.0, 1.5, -2.0);
    let path = screw_path(at, (ORIGIN, DVec3::new(1.0, 2.0, 2.0)), -540.0, 4.0, 12);
    assert_eq!(path.len(), 13);
    near(path[0], at);
    let axial = (at - ORIGIN).dot(dir());
    let radial = at - ORIGIN - dir() * axial;
    let end = ORIGIN + dir() * (axial - 6.0) + DQuat::from_axis_angle(dir(), (-540f64).to_radians()) * radial;
    near(path[12], end);
    let mid = ORIGIN + dir() * (axial - 3.0) + DQuat::from_axis_angle(dir(), (-270f64).to_radians()) * radial;
    near(path[6], mid);
    for p in &path {
        let r = p - ORIGIN - dir() * (p - ORIGIN).dot(dir());
        assert!((r.length() - radial.length()).abs() < 1e-9);
    }
}

#[test]
fn the_screw_path_is_empty_on_the_axis_and_keeps_two_segments() {
    assert_eq!(screw_path(ORIGIN + dir() * 4.5, (ORIGIN, dir()), 360.0, 2.0, 8), Vec::<DVec3>::new());
    assert_eq!(screw_path(DVec3::new(7.0, 1.5, -2.0), (ORIGIN, DVec3::ZERO), 360.0, 2.0, 8), Vec::<DVec3>::new());
    assert_eq!(screw_path(DVec3::new(7.0, 1.5, -2.0), (ORIGIN, dir()), 90.0, 0.0, 0).len(), 3);
}

#[test]
fn the_axial_extent_spans_every_loop_along_the_axis() {
    let d = dir();
    let (u, v) = d.any_orthonormal_pair();
    let corner = DVec3::new(4.0, -1.0, 2.5);
    let square: Vec<DVec3> =
        [(0.0, 0.0), (3.0, 1.0), (2.0, 4.0), (-1.0, 3.0)].iter().map(|(a, b)| corner + u * *a + d * *b).collect();
    assert!((axial_extent(&[square.clone()], d) - 4.0).abs() < 1e-9);
    let far = vec![corner + d * 9.5 + v * 2.0];
    assert!((axial_extent(&[square, far], d * 3.0) - 9.5).abs() < 1e-9);
    assert_eq!(axial_extent(&[], d), 0.0);
    assert_eq!(axial_extent(&[vec![corner]], d), 0.0);
    assert_eq!(axial_extent(&[vec![corner, corner + d]], DVec3::ZERO), 0.0);
}

#[test]
fn a_drag_angle_stops_at_one_turn_flat_or_colliding_and_twenty_climbing() {
    assert_eq!(clamp_drag_angle(400.0, 0.0, 0.0), 360.0);
    assert_eq!(clamp_drag_angle(-400.0, 0.0, 3.5), -360.0);
    assert_eq!(clamp_drag_angle(360.0, 0.0, 0.0), 360.0);
    assert_eq!(clamp_drag_angle(-1080.0, 2.0, 3.5), -360.0);
    assert_eq!(clamp_drag_angle(1080.0, -3.5, 3.5), 1080.0);
    assert_eq!(clamp_drag_angle(9000.0, 4.0, 3.5), 7200.0);
    assert_eq!(clamp_drag_angle(-9000.0, 1.5, 0.0), -7200.0);
    assert_eq!(clamp_drag_angle(7200.0, 1.5, 0.0), 7200.0);
    assert_eq!(clamp_drag_angle(7215.0, 1.5, 0.0), 7200.0);
}

#[test]
fn a_drag_angle_never_reaches_zero() {
    assert_eq!(clamp_drag_angle(0.0, 2.0, 0.0), 1.0);
    assert_eq!(clamp_drag_angle(-0.5, 0.0, 0.0), -1.0);
    assert_eq!(clamp_drag_angle(0.5, 0.0, 0.0), 1.0);
    assert_eq!(clamp_drag_angle(1.0, 0.0, 0.0), 1.0);
    assert_eq!(clamp_drag_angle(-15.0, 0.0, 0.0), -15.0);
    assert_eq!(clamp_drag_angle(f64::NAN, 2.0, 0.0), 1.0);
    assert_eq!(clamp_drag_angle(f64::INFINITY, 2.0, 0.0), 1.0);
}

#[test]
fn a_turn_reading_unwraps_to_the_multiple_of_a_turn_nearest_the_last() {
    assert_eq!(unwrap_turn(350.0, -5.0), 355.0);
    assert_eq!(unwrap_turn(-170.0, 175.0), -185.0);
    assert_eq!(unwrap_turn(1085.0, 10.0), 1090.0);
    assert_eq!(unwrap_turn(-725.0, 100.0), -620.0);
    assert_eq!(unwrap_turn(42.5, 40.0), 40.0);
    assert_eq!(unwrap_turn(42.5, f64::NAN), 42.5);
    assert_eq!(unwrap_turn(f64::NAN, -33.0), -33.0);
}

#[test]
fn the_arc_spans_a_fixed_screen_length_up_to_seventy_degrees() {
    assert_eq!(arc_span_deg(0.0, 0.2, 72.0), MAX_ARC_DEG);
    assert_eq!(arc_span_deg(-3.0, 0.2, 72.0), MAX_ARC_DEG);
    assert_eq!(arc_span_deg(12.5, 0.0, 72.0), MAX_ARC_DEG);
    assert_eq!(arc_span_deg(12.5, 0.2, f64::NAN), MAX_ARC_DEG);
    assert_eq!(arc_span_deg(4.0, 0.25, 72.0), MAX_ARC_DEG);
    let mid = arc_span_deg(40.0, 0.25, 72.0);
    assert!((mid - 18f64.to_degrees() / 40.0).abs() < 1e-12, "{mid}");
    let at_cap = 72.0 * 0.25 / MAX_ARC_DEG.to_radians();
    assert!((arc_span_deg(at_cap, 0.25, 72.0) - MAX_ARC_DEG).abs() < 1e-9);
}

#[test]
fn the_sweep_arc_leaves_the_sweep_end_climbing_with_the_helix() {
    let at = DVec3::new(7.0, 1.5, -2.0);
    let axis = (ORIGIN, DVec3::new(1.0, 2.0, 2.0));
    let arc = sweep_arc(at, axis, -540.0, 4.0, -30.0, 6);
    assert_eq!(arc.len(), 7);
    near(arc[0], *screw_path(at, axis, -540.0, 4.0, 2).last().unwrap());
    let axial = (at - ORIGIN).dot(dir());
    let radial = at - ORIGIN - dir() * axial;
    for (i, p) in arc.iter().enumerate() {
        let deg = -540.0 - 5.0 * i as f64;
        let expect =
            ORIGIN + dir() * (axial + 4.0 / 360.0 * deg) + DQuat::from_axis_angle(dir(), deg.to_radians()) * radial;
        near(*p, expect);
    }
    let flat = sweep_arc(at, axis, 90.0, 0.0, 70.0, 1);
    assert_eq!(flat.len(), 3);
    near(flat[0], *screw_path(at, axis, 90.0, 0.0, 2).last().unwrap());
    assert!(sweep_arc(ORIGIN + dir() * 3.0, axis, 90.0, 2.0, 30.0, 6).is_empty());
    assert!(sweep_arc(at, (ORIGIN, DVec3::ZERO), 90.0, 2.0, 30.0, 6).is_empty());
}
