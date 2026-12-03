use glam::Vec3;

use super::{pinch_log, zoom_about, zoom_log};
use crate::viewport::camera::Camera;

#[test]
fn a_wheel_sweep_is_held_and_a_bad_one_does_nothing() {
    assert_eq!(zoom_log(1000.0), zoom_log(240.0));
    assert!(zoom_log(-20.0) < 0.0);
    assert_eq!(zoom_log(f32::NAN), 0.0);
}

#[test]
fn a_pinch_zooms_by_its_own_scale() {
    assert!((pinch_log(0.1) - 1.1f32.ln()).abs() < 1e-6);
    assert!(pinch_log(-0.1) < 0.0);
    assert!(pinch_log(-5.0).is_finite());
    assert_eq!(pinch_log(f32::NAN), 0.0);
}

#[test]
fn a_zoom_about_a_surface_keeps_it_still_and_slows_onto_it() {
    let mut cam = Camera { target: Vec3::ZERO, yaw: 0.0, pitch: 0.0, distance: 10.0 };
    let anchor = Vec3::new(6.0, 1.0, 0.5);
    let dir = (anchor - cam.eye()).normalize();
    let mut steps = Vec::new();
    for _ in 0..5 {
        let before = cam.eye().distance(anchor);
        zoom_about(&mut cam, anchor, 0.3);
        let after = cam.eye().distance(anchor);
        assert!(((anchor - cam.eye()).normalize() - dir).length() < 1e-4);
        steps.push(before - after);
    }
    assert!(steps.windows(2).all(|w| w[1] < w[0]), "{steps:?}");
}

#[test]
fn a_zoom_in_stops_short_of_the_anchor() {
    let mut cam = Camera::default();
    let anchor = cam.target;
    for _ in 0..200 {
        zoom_about(&mut cam, anchor, 2.0);
    }
    assert!(cam.distance >= 1e-3 * 0.999 && cam.distance.is_finite());
    zoom_about(&mut cam, anchor, -2.0);
    assert!(cam.distance > 1e-3);
}

#[test]
fn a_default_wheel_notch_zooms_as_fundacad_1s_hundred_pixels() {
    let notch = zoom_log(3.0 * super::WHEEL_LINE_PX);
    assert!((notch.exp() - 1.0016f32.powf(100.0)).abs() < 1e-3, "{}", notch.exp());
    assert!((notch.exp() - 1.173).abs() < 2e-3);
}

/// A 100 mm box, its front face at y = 0 seen square on from -Y, as the video's wheel dive onto a face.
fn facing_a_box() -> (Camera, Vec3) {
    crate::viewport::clip::set_boxes(vec![(Vec3::new(0.0, 0.0, 0.0), Vec3::new(100.0, 100.0, 100.0))]);
    crate::viewport::clip::set_view_height(1000.0);
    let face = Vec3::new(60.0, 0.0, 40.0);
    let cam = Camera { target: face, yaw: -std::f32::consts::FRAC_PI_2, pitch: 0.0, distance: 200.0 };
    (cam, face)
}

#[test]
fn a_wheel_dive_onto_a_face_stops_where_f32_still_resolves_a_pixel() {
    let (mut cam, face) = facing_a_box();
    for _ in 0..300 {
        zoom_about(&mut cam, face, zoom_log(100.0));
    }
    let gap = -cam.eye().y;
    // FundaCAD 1's minDistanceFor: ten f32 steps of the 100 mm coordinates a pixel, 1000 px tall, 45 degrees.
    let floor = 10.0 * 100.0 * 2f32.powi(-24) * 1000.0 / (2.0 * (22.5f32).to_radians().tan());
    assert!(gap > 0.0 && gap >= floor * 0.99, "gap {gap} under FundaCAD 1's {floor}");
    assert_eq!(crate::viewport::clip::min_distance(), floor.max(2e-3));
}

#[test]
fn an_orbit_after_the_dive_holds_its_pivot_still() {
    let (mut cam, face) = facing_a_box();
    for _ in 0..300 {
        zoom_about(&mut cam, face, zoom_log(100.0));
    }
    let size = glam::Vec2::new(1500.0, 1000.0);
    let at = cam.pixel(face, size).unwrap();
    let mut worst = 0f32;
    for i in 0..60 {
        let d = glam::Vec2::new(if i % 2 == 0 { 1.0 } else { -0.5 }, 0.3);
        cam.orbit_about(face, d, size.y);
        worst = worst.max((cam.pixel(face, size).unwrap() - at).length());
    }
    assert!(worst < 0.5, "the pivot jitters {worst} px");
}

#[test]
fn a_reseat_refuses_a_depth_under_the_least_distance() {
    let (mut cam, face) = facing_a_box();
    let before = cam.clone();
    assert!(!cam.reseat(crate::viewport::clip::min_distance() * 0.5));
    assert_eq!(cam, before);
    assert!(cam.reseat(cam.depth(face)));
}
