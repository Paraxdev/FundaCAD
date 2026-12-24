use std::time::{Duration, Instant};

use glam::{Vec2, Vec3};

use super::super::super::camera::Camera;
use super::super::Motion;
use super::{allowed, Channel};

fn run(motion: &mut Motion, cam: &mut Camera, frames: usize, mut each: impl FnMut(&Camera)) {
    let start = Instant::now();
    for i in 0..frames {
        motion.step(cam, start + Duration::from_millis(16 * i as u64), false);
        each(cam);
    }
}

#[test]
fn a_channel_hands_out_its_whole_goal_whatever_the_slicing() {
    let (mut a, mut b) = (Channel::new(Vec3::ZERO), Channel::new(Vec3::ZERO));
    a.add(0.8);
    b.add(0.8);
    let (mut sa, mut sb) = (0.0, 0.0);
    for _ in 0..200 {
        sa += a.step(0.125, 1.0 / 60.0, 0.0);
        sb += b.step(0.125, 1.0 / 120.0, 0.0);
        sb += b.step(0.125, 1.0 / 120.0, 0.0);
    }
    assert!(a.settled() && b.settled());
    assert!((sa - 0.8).abs() < 1e-5 && (sb - 0.8).abs() < 1e-5);
}

#[test]
fn an_eased_zoom_keeps_its_anchor_on_its_pixel_every_frame() {
    let mut cam = Camera { target: Vec3::new(5.0, -3.0, 2.0), distance: 80.0, ..Default::default() };
    let size = Vec2::new(800.0, 600.0);
    let anchor = Vec3::new(12.0, 4.0, -1.0);
    let at = cam.pixel(anchor, size).unwrap();
    let mut motion = Motion::default();
    motion.zoom(&cam, anchor, 0.5, |_| true);
    let before = cam.distance;
    run(&mut motion, &mut cam, 120, |c| {
        let now = c.pixel(anchor, size).unwrap();
        assert!(now.distance(at) < 0.05, "{now} {at}");
    });
    assert!(!motion.moving());
    assert!((cam.distance - before * (-0.5f32).exp()).abs() < 1e-3);
}

#[test]
fn the_distance_eases_in_log_scale_alike_in_and_out() {
    let path = |log: f32| {
        let mut cam = Camera { distance: 100.0, ..Default::default() };
        let mut motion = Motion::default();
        motion.zoom(&cam, cam.target, log, |_| true);
        let mut out = Vec::new();
        run(&mut motion, &mut cam, 8, |c| out.push((100f32.ln() - c.distance.ln()) / log));
        out
    };
    let (zoom_in, zoom_out) = (path(2.0), path(-2.0));
    assert!(zoom_in[0] > 0.0 && zoom_in[7] < 1.0);
    for (a, b) in zoom_in.iter().zip(&zoom_out) {
        assert!((a - b).abs() < 1e-4, "{a} {b}");
    }
}

#[test]
fn a_zoom_in_past_the_anchor_stops_short_and_settles() {
    let mut cam = Camera { distance: 10.0, ..Default::default() };
    let anchor = cam.target;
    let mut motion = Motion::default();
    motion.zoom(&cam, anchor, 40.0, |_| true);
    run(&mut motion, &mut cam, 600, |_| {});
    assert!(!motion.moving());
    let least = crate::viewport::clip::min_distance();
    assert!(cam.distance >= least * 0.99 && cam.distance < least * 10.0);
    assert!(allowed(&cam, anchor, 1.0).abs() < 1e-3);
}

#[test]
fn a_new_anchor_starts_its_own_channel() {
    let cam = Camera::default();
    let mut motion = Motion::default();
    motion.zoom(&cam, Vec3::ZERO, 0.2, |_| true);
    motion.zoom(&cam, Vec3::X, 0.2, |a| a == Vec3::X);
    assert_eq!(motion.zooms.len(), 2);
    motion.zoom(&cam, Vec3::X, 0.2, |a| a == Vec3::X);
    assert_eq!(motion.zooms.len(), 2);
}

#[test]
fn a_zoom_while_an_orbit_eases_scales_the_orbit_with_it() {
    let mut cam = Camera { distance: 50.0, ..Default::default() };
    let mut motion = Motion::default();
    motion.smooth = Some(super::super::SMOOTH_TIME);
    let start = Instant::now();
    motion.orbit_about(&cam, Vec3::new(10.0, 5.0, 0.0), Vec2::new(200.0, 80.0), 600.0);
    motion.step(&mut cam, start, false);
    motion.zoom(&cam, Vec3::new(-8.0, 3.0, 4.0), 0.6, |_| true);
    motion.step(&mut cam, start + Duration::from_millis(16), false);
    let (pivot, off) = motion.pivot.expect("the orbit is still easing");
    let goal = motion.goal.clone().expect("the orbit is still easing");
    let on_arc = goal.target_turned(pivot, cam.yaw, cam.pitch) + off;
    assert!(on_arc.distance(cam.target) < 1e-3, "{on_arc} {}", cam.target);
}

fn slanted() -> Camera {
    Camera { target: Vec3::new(3.7, -1.2, 0.85), yaw: 0.7, pitch: 0.4, distance: 6.0 }
}

/// A point `reach` from the eye, `deg` off the view axis towards the view's up.
fn off_axis(cam: &Camera, deg: f32, reach: f32) -> Vec3 {
    let eye = cam.eye();
    let fwd = (cam.target - eye).normalize();
    let (s, c) = deg.to_radians().sin_cos();
    eye + (fwd * c + cam.up() * s) * reach
}

struct Flat;

impl Flat {
    fn on() -> Self {
        crate::viewport::display::set_sketch_flat(true);
        Flat
    }
}

impl Drop for Flat {
    fn drop(&mut self) {
        crate::viewport::display::set_sketch_flat(false);
    }
}

#[test]
fn a_perspective_zoom_stops_at_the_least_depth_along_the_view_not_the_least_reach() {
    let least = crate::viewport::clip::min_distance();
    for deg in [0.0_f32, 30.0] {
        let mut cam = slanted();
        assert!(!cam.ortho_now());
        let anchor = off_axis(&cam, deg, 4.5);
        let mut motion = Motion::default();
        motion.zoom(&cam, anchor, 40.0, |_| true);
        run(&mut motion, &mut cam, 600, |_| {});
        assert!(!motion.moving());
        let depth = cam.depth(anchor);
        let reach = cam.eye().distance(anchor);
        let cos = deg.to_radians().cos();
        assert!((depth / least - 1.0).abs() < 1e-4, "{deg}: depth {depth} least {least}");
        assert!((reach * cos / least - 1.0).abs() < 1e-4, "{deg}: reach {reach}");
    }
}

#[test]
fn a_perspective_anchor_holds_only_while_it_is_ahead_of_the_eye() {
    let least = crate::viewport::clip::min_distance();
    let cam = slanted();
    let eye = cam.eye();
    let fwd = (cam.target - eye).normalize();
    let side = cam.up().cross(fwd) * 0.3 * least;
    let ahead = eye + fwd * 0.5 * least + side;
    let at_floor = eye + fwd * least + side;
    let past_floor = eye + fwd * 1.25 * least + side;
    let behind = eye - fwd * 0.5 * least + side;
    assert_eq!(allowed(&cam, ahead, 0.5), 0.0);
    assert!(allowed(&cam, at_floor, 0.5).abs() < 1e-5);
    assert!((allowed(&cam, past_floor, 0.5) - 1.25_f32.ln()).abs() < 1e-5);
    assert_eq!(allowed(&cam, behind, 0.5), 0.5);
    assert_eq!(allowed(&cam, ahead, -0.5), -0.5);
}

#[test]
fn an_orthographic_zoom_stops_at_the_least_distance_wherever_the_anchor_is() {
    let _flat = Flat::on();
    let least = crate::viewport::clip::min_distance();
    for (deg, reach) in [(30.0_f32, 4.5_f32), (12.0, 0.5 * least), (180.0, 0.5 * least)] {
        let mut cam = slanted();
        assert!(cam.ortho_now());
        let anchor = off_axis(&cam, deg, reach);
        assert_eq!(allowed(&cam, anchor, 0.5), 0.5, "{deg}");
        let mut motion = Motion::default();
        motion.zoom(&cam, anchor, 40.0, |_| true);
        run(&mut motion, &mut cam, 600, |_| {});
        assert!(!motion.moving());
        assert!((cam.distance / least - 1.0).abs() < 1e-4, "{deg}: distance {}", cam.distance);
    }
}

const CUBE: (Vec3, Vec3) = (Vec3::new(30.0, -70.0, 12.0), Vec3::new(130.0, 30.0, 112.0));

#[test]
fn three_hundred_notches_out_from_a_100mm_box_stop_where_it_is_still_30_px() {
    let _b = crate::viewport::clip::tests::Boxes::set(vec![CUBE]);
    let far = crate::viewport::clip::max_distance();
    assert!((far / (2165.0635 / crate::viewport::camera::half_tan()) - 1.0).abs() < 1e-6, "{far}");
    let mut cam = Camera { target: Vec3::new(84.0, -22.0, 60.0), yaw: 0.7, pitch: 0.4, distance: 300.0 };
    let anchor = Vec3::new(101.0, -35.0, 47.0);
    let mut motion = Motion::default();
    let mut most = 0f32;
    for _ in 0..300 {
        motion.zoom(&cam, anchor, -0.16, |_| true);
        run(&mut motion, &mut cam, 3, |c| most = most.max(c.distance));
    }
    run(&mut motion, &mut cam, 600, |c| most = most.max(c.distance));
    assert!(!motion.moving());
    assert!((cam.distance / far - 1.0).abs() < 1e-4, "{} vs {far}", cam.distance);
    assert!(most <= far * (1.0 + 1e-5), "{most} vs {far}");
}

#[test]
fn a_view_past_the_ceiling_holds_still_outward_and_zooms_in_freely() {
    let _b = crate::viewport::clip::tests::Boxes::set(vec![CUBE]);
    let far = crate::viewport::clip::max_distance();
    let anchor = Vec3::new(101.0, -35.0, 47.0);
    let at = |distance: f32| Camera { target: Vec3::new(84.0, -22.0, 60.0), yaw: 0.7, pitch: 0.4, distance };
    let got = [
        allowed(&at(far * 2.0), anchor, -0.5),
        allowed(&at(far * 2.0), anchor, 0.5),
        allowed(&at(far), anchor, -0.5),
        allowed(&at(far * (-0.3f32).exp()), anchor, -0.5),
        allowed(&at(far * (-0.3f32).exp()), anchor, -0.2),
    ];
    let want = [0.0, 0.5, 0.0, -0.3, -0.2];
    assert!(got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-5), "{got:?}");
    let _flat = Flat::on();
    let got = [allowed(&at(far * 2.0), anchor, -0.5), allowed(&at(far * (-0.3f32).exp()), anchor, -0.5)];
    assert!((got[0]).abs() < 1e-5 && (got[1] + 0.3).abs() < 1e-5, "ortho {got:?}");
}
