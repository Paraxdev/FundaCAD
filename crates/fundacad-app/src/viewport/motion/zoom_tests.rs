use std::time::{Duration, Instant};

use glam::{Vec2, Vec3};

use super::super::super::camera::Camera;
use super::super::Motion;
use super::{allowed, plane_anchor, Channel};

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
        sa += a.step(0.125, 1.0 / 60.0);
        sb += b.step(0.125, 1.0 / 120.0);
        sb += b.step(0.125, 1.0 / 120.0);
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
fn over_empty_space_the_anchor_is_at_the_target_depth_under_the_cursor() {
    let cam = Camera { distance: 50.0, ..Default::default() };
    let size = Vec2::new(800.0, 600.0);
    let ndc = Vec2::new(0.5, -0.25);
    let p = cam.pixel(plane_anchor(&cam, ndc, size.x / size.y), size).unwrap();
    let want = Vec2::new((ndc.x + 1.0) * 0.5 * size.x, (1.0 - ndc.y) * 0.5 * size.y);
    assert!(p.distance(want) < 0.05, "{p} {want}");
    assert!(cam.depth(plane_anchor(&cam, ndc, 1.0)) - cam.distance < 1e-3);
}

#[test]
fn a_zoom_while_an_orbit_eases_scales_the_orbit_with_it() {
    let mut cam = Camera { distance: 50.0, ..Default::default() };
    let mut motion = Motion::default();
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
