use glam::Vec2;

use super::{advance, tangent, EdgeOn};

#[test]
fn a_drag_along_the_tangent_turns_a_radian_per_ring_radius() {
    let e = EdgeOn { press: Vec2::new(100.0, 100.0), tangent: Vec2::new(62.0, 0.0), radius_px: 62.0 };
    let d = e.degrees(Vec2::new(162.0, 140.0)).unwrap();
    assert!((d - 1f64.to_degrees()).abs() < 1e-3);
    assert!((e.degrees(Vec2::new(69.0, 100.0)).unwrap() + 0.5f64.to_degrees()).abs() < 1e-3);
    assert_eq!(e.degrees(Vec2::new(100.0, 300.0)), Some(0.0));
}

#[test]
fn a_tangent_long_enough_on_screen_is_kept() {
    let t = tangent(Vec2::ZERO, Vec2::new(0.0, 62.0), Vec2::new(40.0, 62.0), true);
    assert_eq!(t, Vec2::new(40.0, 0.0));
}

#[test]
fn a_tangent_at_the_viewer_reads_a_drag_toward_the_pivot_as_toward_the_viewer() {
    let (pivot, grab, ahead) = (Vec2::ZERO, Vec2::new(0.0, 62.0), Vec2::new(1.0, 64.0));
    assert_eq!(tangent(pivot, grab, ahead, true), Vec2::new(0.0, -1.0));
    assert_eq!(tangent(pivot, grab, ahead, false), Vec2::new(0.0, 1.0));
    assert_eq!(tangent(pivot, pivot, pivot, true), Vec2::new(0.0, -1.0));
}

#[test]
fn a_tangent_of_no_length_reads_nothing() {
    let e = EdgeOn { press: Vec2::ZERO, tangent: Vec2::ZERO, radius_px: 62.0 };
    assert_eq!(e.degrees(Vec2::new(10.0, 0.0)), None);
}

#[test]
fn an_edge_on_flick_past_half_a_turn_keeps_its_way_round() {
    assert_eq!(advance(10.0, 250.0, 20.0, false), 240.0);
    assert_eq!(advance(10.0, 250.0, 20.0, true), -120.0);
}
