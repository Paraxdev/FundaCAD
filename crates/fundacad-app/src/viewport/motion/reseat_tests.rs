use glam::{Vec2, Vec3};

use super::super::super::camera::Camera;
use super::super::Motion;

fn cam() -> Camera {
    Camera { target: Vec3::new(5.0, -3.0, 2.0), distance: 80.0, ..Default::default() }
}

#[test]
fn a_zoom_over_the_model_moves_the_target_to_the_anchors_depth_and_keeps_the_image() {
    let mut c = cam();
    let size = Vec2::new(800.0, 600.0);
    let anchor = Vec3::new(12.0, 4.0, -1.0);
    let (eye, fwd) = (c.eye(), (c.target - c.eye()).normalize());
    let depth = c.depth(anchor);
    let at = c.pixel(anchor, size).unwrap();
    let mut m = Motion::default();
    assert!(m.zoom_starts(|_| true), "no channel yet");
    assert!(m.reseat_on(&mut c, anchor));
    assert!(c.target.abs_diff_eq(eye + fwd * depth, 1e-3), "{} vs {}", c.target, eye + fwd * depth);
    assert!(c.pixel(anchor, size).unwrap().abs_diff_eq(at, 1e-2));
    let seated = c.clone();
    m.reseat_on(&mut c, anchor);
    assert!(c.target.abs_diff_eq(seated.target, 1e-3) && (c.distance - seated.distance).abs() < 1e-3, "already there");
}

#[test]
fn a_zoom_that_feeds_the_last_channel_does_not_start_a_new_one() {
    let c = cam();
    let mut m = Motion::default();
    m.zoom(&c, Vec3::X, 0.3, |_| false);
    assert!(!m.zoom_starts(|a| a == Vec3::X));
    assert!(m.zoom_starts(|_| false));
}

#[test]
fn an_eased_orbit_or_a_flight_keeps_its_target() {
    let mut c = cam();
    let mut m = Motion::default();
    m.orbit_about(&c, Vec3::ZERO, Vec2::new(40.0, 0.0), 600.0);
    let before = c.clone();
    assert!(!m.reseat_on(&mut c, Vec3::new(12.0, 4.0, -1.0)));
    assert_eq!(c, before);
    let mut m = Motion::default();
    let to = Camera { yaw: c.yaw + 1.0, ..c.clone() };
    m.fly(&mut c, to, false);
    let before = c.clone();
    assert!(!m.reseat_on(&mut c, Vec3::new(12.0, 4.0, -1.0)));
    assert_eq!(c, before);
}

#[test]
fn a_depth_behind_the_eye_is_refused() {
    let mut c = cam();
    let behind = c.eye() - (c.target - c.eye());
    let before = c.clone();
    assert!(!Motion::default().reseat_on(&mut c, behind));
    assert_eq!(c, before);
}
