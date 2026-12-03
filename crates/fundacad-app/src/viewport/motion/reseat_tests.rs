use std::time::{Duration, Instant};

use glam::{Vec2, Vec3};

use super::super::super::anchor::{Anchor, Kind};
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

const CENTRE: Vec3 = Vec3::new(12.0, -7.0, 5.0);

/// A camera turned 0.7 and 0.3, its target `along` the view axis and `aside` off it from the ball's centre.
fn aimed(along: f32, aside: f32) -> Camera {
    let mut c = Camera { target: Vec3::ZERO, yaw: 0.7, pitch: 0.3, distance: 300.0 };
    let fwd = (c.target - c.eye()).normalize();
    let side = fwd.cross(Vec3::Z).normalize();
    c.target = CENTRE + fwd * along + side * aside;
    c
}

/// FundaCAD 1's contain, the target `step` toward the eye along the view axis.
fn stepped(c: &Camera, step: f32) -> Camera {
    let fwd = (c.target - c.eye()).normalize();
    Camera { target: c.target - fwd * step, distance: c.distance - step, ..c.clone() }
}

fn near(a: &Camera, b: &Camera) -> bool {
    a.target.abs_diff_eq(b.target, 1e-3)
        && (a.distance - b.distance).abs() < 1e-3
        && (a.yaw, a.pitch) == (b.yaw, b.pitch)
}

#[test]
fn at_rest_over_empty_space_the_target_comes_back_onto_the_ball_where_the_axis_crosses_it_nearest() {
    // r 20 makes the ball 30; 12 off the axis it crosses 27.495 either side of the centre.
    let h = (900f32 - 144.0).sqrt();
    for (along, step) in [(80.0, 80.0 - h), (-80.0, -80.0 + h)] {
        let mut c = aimed(along, 12.0);
        let want = stepped(&c, step);
        let mut m = Motion::default();
        assert!(m.settle(&mut c, None, Some((CENTRE, 20.0))));
        assert!(near(&c, &want), "{along}: {c:?} vs {want:?}");
        assert!((c.target.distance(CENTRE) - 30.0).abs() < 1e-3);
    }
}

#[test]
fn a_target_inside_the_ball_or_on_it_stays_and_one_ulp_out_moves() {
    let mut m = Motion::default();
    let mut inside = aimed(20.0, 12.0);
    let was = inside.clone();
    assert!(!m.settle(&mut inside, None, Some((CENTRE, 20.0))));
    assert_eq!(inside, was);
    let on = aimed(24.0, 18.0);
    let d = on.target.distance(CENTRE);
    let mut r = d / 1.5;
    while r * 1.5 < d {
        r = r.next_up();
    }
    while (r.next_down() * 1.5) >= d {
        r = r.next_down();
    }
    let mut c = on.clone();
    assert!(!m.settle(&mut c, None, Some((CENTRE, r))), "exactly on the ball");
    assert_eq!(c, on);
    assert!(m.settle(&mut c, None, Some((CENTRE, r.next_down()))), "just outside the ball");
}

#[test]
fn the_surface_at_the_centre_wins_over_the_ball_unless_it_is_closer_than_the_least_distance() {
    crate::viewport::clip::set_boxes(vec![(Vec3::new(-20.0, -15.0, 0.0), Vec3::new(20.0, 15.0, 20.0))]);
    crate::viewport::clip::set_view_height(1000.0);
    let mut m = Motion::default();
    let mut c = aimed(80.0, 12.0);
    let want = stepped(&c, c.distance - 37.5);
    assert!(m.settle(&mut c, Some(37.5), Some((CENTRE, 20.0))));
    assert!(near(&c, &want), "{c:?} vs {want:?}");
    let mut c = aimed(80.0, 12.0);
    let want = stepped(&c, 80.0 - (900f32 - 144.0).sqrt());
    let least = crate::viewport::clip::min_distance();
    assert!(m.settle(&mut c, Some(least * 0.5), Some((CENTRE, 20.0))), "refused, so contained");
    assert!(near(&c, &want), "{c:?} vs {want:?}");
    let mut c = aimed(80.0, 12.0);
    let was = c.clone();
    assert!(!m.settle(&mut c, None, None));
    assert_eq!(c, was);
}

#[test]
fn a_wheel_or_orbit_leaves_a_rest_due_and_a_flight_alone_does_not() {
    let t0 = Instant::now();
    let run = |m: &mut Motion, c: &mut Camera| {
        for i in 1..400 {
            if !m.step(c, t0 + Duration::from_millis(16 * i), false) {
                return;
            }
        }
        panic!("never settled");
    };
    let mut m = Motion::default();
    assert!(!m.rest_due());
    let mut c = aimed(80.0, 12.0);
    let mut to = c.clone();
    to.yaw += 0.4;
    m.fly(&mut c, to.clone(), false);
    run(&mut m, &mut c);
    assert!(!m.rest_due(), "a flight lands without a reseat");
    m.orbit_about(&c, CENTRE, Vec2::new(40.0, -15.0), 1000.0);
    run(&mut m, &mut c);
    assert!(m.rest_due());
    m.settle(&mut c, None, None);
    assert!(!m.rest_due());
    // FundaCAD 1's flyTo keeps unsettled, so a wheel cut short by a flight still reseats once it lands.
    let anchor = Anchor { point: CENTRE, kind: Kind::Target, depth: c.depth(CENTRE) };
    m.wheel_at(&mut c, Some(anchor), 0.4, |_, _| false);
    m.fly(&mut c, to, false);
    run(&mut m, &mut c);
    assert!(m.rest_due());
}
