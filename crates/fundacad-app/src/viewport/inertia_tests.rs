use std::time::{Duration, Instant};

use glam::Vec2;

use super::*;

#[test]
fn a_steady_drag_coasts_by_a_third_of_a_second_of_its_velocity() {
    let t0 = Instant::now();
    let mut f = Flick::new(t0);
    for i in 1..=60 {
        let dt = f.tick(t0 + Duration::from_millis(i * 10));
        f.add(Vec2::new(5.0, -2.0), dt);
    }
    // 5 px every 10 ms is 500 px/s, 0.3 s of it is 150 px.
    assert_eq!(INERTIA_S, 0.3);
    assert!(f.coast().abs_diff_eq(Vec2::new(150.0, -60.0), 1e-2), "{}", f.coast());
}

#[test]
fn the_velocity_follows_over_fifty_milliseconds() {
    let t0 = Instant::now();
    let mut f = Flick::new(t0);
    let dt = f.tick(t0 + Duration::from_millis(10));
    f.add(Vec2::new(10.0, 0.0), dt);
    // One step of 10 ms takes a fifth of the way to 1000 px/s.
    assert!((f.coast().x - 200.0 * INERTIA_S).abs() < 0.5, "{}", f.coast());
    let dt = f.tick(t0 + Duration::from_millis(110));
    f.add(Vec2::new(100.0, 0.0), dt);
    assert!((f.coast().x - 1000.0 * INERTIA_S).abs() < 0.5, "a step past the window takes its own speed");
}

#[test]
fn still_or_broken_steps_leave_the_velocity_and_stop_clears_it() {
    let t0 = Instant::now();
    let mut f = Flick::new(t0);
    let dt = f.tick(t0 + Duration::from_millis(50));
    f.add(Vec2::new(20.0, 0.0), dt);
    let v = f.coast();
    f.add(Vec2::ZERO, 0.01);
    f.add(Vec2::new(5.0, 0.0), 0.0);
    f.add(Vec2::new(f32::NAN, 0.0), 0.01);
    assert_eq!(f.coast(), v);
    f.stop();
    assert_eq!(f.coast(), Vec2::ZERO);
}

#[test]
fn a_pause_before_letting_go_leaves_no_coast() {
    let t0 = Instant::now();
    let mut f = Flick::new(t0);
    let dt = f.tick(t0 + Duration::from_millis(10));
    f.add(Vec2::new(10.0, 0.0), dt);
    let moving = f.coast();
    assert_eq!(f.coast_at(t0 + Duration::from_millis(30)), moving);
    assert_eq!(f.coast_at(t0 + Duration::from_millis(200)), Vec2::ZERO);
}
