use std::time::{Duration, Instant};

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

/// The same image: the eye where it was and looking the same way.
fn same_view(a: &Camera, b: &Camera) -> bool {
    a.eye().abs_diff_eq(b.eye(), 1e-2) && (a.yaw - b.yaw).abs() < 1e-5 && (a.pitch - b.pitch).abs() < 1e-5
}

/// Steps `with` and `without` side by side, the first reseated first, and checks every frame shows the same.
fn eases_alike(mut with: Motion, mut without: Motion, cam: &Camera) {
    let (mut a, mut b) = (cam.clone(), cam.clone());
    let anchor = Vec3::new(12.0, 4.0, -1.0);
    assert!(with.reseat_on(&mut a, anchor));
    assert!(same_view(&a, &b), "the reseat moved the image");
    assert!((a.distance - b.distance).abs() > 1.0, "the target moved to the anchor's depth");
    let t0 = Instant::now();
    for i in 1..200 {
        let now = t0 + Duration::from_millis(16 * i);
        let (ma, mb) = (with.step(&mut a, now, false), without.step(&mut b, now, false));
        assert!(same_view(&a, &b), "frame {i}: {:?} vs {:?}", a.eye(), b.eye());
        if !ma && !mb {
            return;
        }
    }
    panic!("never settled");
}

#[test]
fn a_reseat_while_an_orbit_eases_keeps_every_frame_of_it() {
    let c = cam();
    let mut with = Motion::default();
    with.orbit_about(&c, Vec3::new(3.0, -1.0, 0.0), Vec2::new(60.0, 25.0), 600.0);
    let mut without = Motion::default();
    without.orbit_about(&c, Vec3::new(3.0, -1.0, 0.0), Vec2::new(60.0, 25.0), 600.0);
    eases_alike(with, without, &c);
}

#[test]
fn a_reseat_while_a_pan_eases_lands_where_the_pan_would() {
    let c = cam();
    let mut with = Motion::default();
    with.goal(&c).pan(Vec2::new(-80.0, 30.0), 600.0);
    let mut without = Motion::default();
    without.goal(&c).pan(Vec2::new(-80.0, 30.0), 600.0);
    eases_alike(with, without, &c);
}

#[test]
fn a_reseat_stops_a_flight_where_it_is_and_a_hard_one_refuses_it() {
    let mut c = cam();
    let to = Camera { yaw: c.yaw + 1.0, ..c.clone() };
    let mut m = Motion::default();
    m.fly(&mut c, to.clone(), false);
    m.step(&mut c, Instant::now(), false);
    let shown = c.clone();
    assert!(m.reseat_on(&mut c, Vec3::new(12.0, 4.0, -1.0)));
    assert!(same_view(&c, &shown) && m.heading().is_none(), "the flight stopped where it was shown");
    let mut c = cam();
    let mut m = Motion::default();
    m.fly_hard(&mut c, to, false);
    let before = c.clone();
    assert!(!m.reseat_on(&mut c, Vec3::new(12.0, 4.0, -1.0)));
    assert_eq!(c, before);
}

#[test]
fn a_halted_orbit_then_reseated_stays_put() {
    let mut c = cam();
    let mut m = Motion::default();
    m.orbit_about(&c, Vec3::ZERO, Vec2::new(40.0, 0.0), 600.0);
    m.halt_orbit(&c);
    assert!(m.reseat_on(&mut c, Vec3::new(12.0, 4.0, -1.0)));
    let seated = c.clone();
    assert!(!m.step(&mut c, Instant::now(), false), "nothing left to ease");
    assert_eq!(c, seated);
}

#[test]
fn a_depth_behind_the_eye_is_refused() {
    let mut c = cam();
    let behind = c.eye() - (c.target - c.eye());
    let before = c.clone();
    assert!(!Motion::default().reseat_on(&mut c, behind));
    assert_eq!(c, before);
}

#[test]
fn a_reseat_under_a_held_orbit_a_view_step_turned_keeps_every_frame_of_it() {
    let c = cam();
    let pivot = Vec3::new(3.0, -1.0, 0.0);
    let turned = Camera { yaw: c.yaw + 0.6, pitch: c.pitch - 0.2, ..c.clone() };
    let held = |m: &mut Motion| {
        m.orbit_about(&c, pivot, Vec2::new(60.0, 25.0), 600.0);
        m.turned(&c, &turned, Some(pivot));
    };
    let (mut with, mut without) = (Motion::default(), Motion::default());
    held(&mut with);
    held(&mut without);
    eases_alike(with, without, &turned);
}

#[test]
fn a_shifted_seat_keeps_the_eye_and_a_clamped_distance_takes_the_rest_of_the_step() {
    let mut c = cam();
    let eye = c.eye();
    super::super::reseat::shift_seat(&mut c, -30.0, -30.0);
    assert!(c.eye().abs_diff_eq(eye, 1e-3) && (c.distance - 50.0).abs() < 1e-4);
    let mut c = cam();
    super::super::reseat::shift_seat(&mut c, -200.0, -200.0);
    assert!(c.eye().abs_diff_eq(eye, 1e-2), "{} vs {eye}", c.eye());
    assert!(c.distance > 0.0 && c.distance < 1.0);
}
