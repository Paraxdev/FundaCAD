use std::f32::consts::TAU;

use super::*;

const SIZE: Vec2 = Vec2::new(900.0, 600.0);

fn under(cam: &Camera, ndc: Vec2, aspect: f32) -> Vec3 {
    let half_h = cam.distance * half_tan();
    let view = cam.view();
    cam.target + view.row(0).truncate() * (ndc.x * half_h * aspect) + view.row(1).truncate() * (ndc.y * half_h)
}

#[test]
fn zoom_keeps_the_point_under_the_cursor() {
    let mut cam = Camera::default();
    let ndc = Vec2::new(0.4, -0.3);
    let before = under(&cam, ndc, 1.5);
    cam.zoom_at(3.0, ndc, 1.5);
    let after = under(&cam, ndc, 1.5);
    assert!((before - after).length() < 1e-4, "{before} vs {after}");
}

#[test]
fn the_centre_ray_points_at_the_target() {
    let cam = Camera::default();
    let (origin, dir) = cam.ray(Vec2::ZERO, 1.5);
    let to_target = (cam.target - origin).normalize();
    assert!(dir.dot(to_target) > 0.9999, "{dir} vs {to_target}");
}

#[test]
fn pitch_stops_short_of_the_poles() {
    let mut cam = Camera::default();
    cam.orbit(Vec2::new(0.0, 10_000.0), 600.0);
    assert!(cam.pitch <= PITCH_LIMIT);
    assert!(cam.view().is_finite());
}

#[test]
fn a_drag_across_the_view_height_turns_a_full_turn() {
    let mut cam = Camera::default();
    let yaw = cam.yaw;
    cam.orbit(Vec2::new(SIZE.y, 0.0), SIZE.y);
    assert!((cam.yaw - (yaw - TAU)).abs() < 1e-5, "{}", cam.yaw);
    let mut tall = Camera::default();
    tall.orbit(Vec2::new(100.0, 0.0), 1200.0);
    assert!((tall.yaw - (yaw - TAU / 12.0)).abs() < 1e-5);
    let mut phone = Camera::default();
    phone.orbit(Vec2::new(100.0, 0.0), 380.0);
    assert!((phone.yaw - (yaw - TAU / 6.0)).abs() < 1e-5, "a low view turns no faster than a 600 px one");
}

#[test]
fn an_orbit_keeps_the_pivot_on_its_pixel() {
    let mut cam = Camera { target: Vec3::new(5.0, -3.0, 2.0), distance: 80.0, ..Default::default() };
    let pivot = Vec3::new(12.0, 4.0, -6.0);
    let before = cam.pixel(pivot, SIZE).unwrap();
    let reach = cam.eye().distance(pivot);
    for step in [Vec2::new(40.0, 0.0), Vec2::new(-13.0, 22.0), Vec2::new(7.0, -31.0)] {
        cam.orbit_about(pivot, step, SIZE.y);
        let after = cam.pixel(pivot, SIZE).unwrap();
        assert!(before.distance(after) < 0.05, "{before} vs {after}");
    }
    assert!((cam.eye().distance(pivot) - reach).abs() < 1e-3, "the eye keeps its distance to the pivot");
}

#[test]
fn an_orbit_about_the_target_leaves_the_target() {
    let mut cam = Camera { target: Vec3::new(1.0, 2.0, 3.0), ..Default::default() };
    cam.orbit(Vec2::new(30.0, -20.0), SIZE.y);
    assert!((cam.target - Vec3::new(1.0, 2.0, 3.0)).length() < 1e-5);
}

#[test]
fn an_orbit_held_at_the_pole_does_not_drift_the_pivot() {
    let mut cam = Camera { pitch: PITCH_LIMIT, distance: 50.0, ..Default::default() };
    let pivot = Vec3::new(3.0, 1.0, 0.0);
    let before = cam.pixel(pivot, SIZE).unwrap();
    cam.orbit_about(pivot, Vec2::new(0.0, 200.0), SIZE.y);
    assert_eq!(cam.pitch, PITCH_LIMIT);
    assert!(before.distance(cam.pixel(pivot, SIZE).unwrap()) < 0.05);
}

#[test]
fn a_pan_keeps_the_grabbed_point_under_the_cursor_at_any_depth() {
    for grab in [Vec3::new(0.0, 0.0, 0.0), Vec3::new(-20.0, 15.0, 8.0), Vec3::new(30.0, -40.0, -25.0)] {
        let mut cam = Camera { distance: 120.0, ..Default::default() };
        let from = cam.pixel(grab, SIZE).unwrap();
        let mut cursor = from;
        for step in [Vec2::new(25.0, -10.0), Vec2::new(-60.0, 33.0), Vec2::new(4.0, 90.0)] {
            cursor += step;
            cam.pan_to(grab, cursor, SIZE);
            let at = cam.pixel(grab, SIZE).unwrap();
            assert!(at.distance(cursor) < 0.05, "{grab}: {at} vs {cursor}");
        }
        assert_eq!(cam.distance, 120.0);
    }
}

#[test]
fn a_pan_moves_the_view_not_its_turn() {
    let mut cam = Camera::default();
    let (yaw, pitch) = (cam.yaw, cam.pitch);
    cam.pan_to(Vec3::ZERO, Vec2::new(10.0, 10.0), SIZE);
    assert_eq!((cam.yaw, cam.pitch), (yaw, pitch));
}

fn corners(min: Vec3, max: Vec3) -> impl Iterator<Item = Vec3> {
    (0..8).map(move |i| Vec3::select(glam::BVec3::new(i & 1 != 0, i & 2 != 0, i & 4 != 0), max, min))
}

#[test]
fn a_box_fit_leaves_the_margin_on_its_tightest_side() {
    for (min, max) in [
        (Vec3::new(0.0, 0.0, 0.0), Vec3::new(200.0, 10.0, 10.0)),
        (Vec3::new(-5.0, -5.0, 0.0), Vec3::new(5.0, 5.0, 60.0)),
        (Vec3::new(-1.0, -2.0, -3.0), Vec3::new(4.0, 5.0, 6.0)),
    ] {
        let mut cam = Camera::default();
        assert!(cam.fit_box(min, max, SIZE.x / SIZE.y));
        assert_eq!(cam.target, (min + max) * 0.5);
        let mut lo = Vec2::splat(f32::INFINITY);
        let mut hi = Vec2::splat(f32::NEG_INFINITY);
        for c in corners(min, max) {
            let p = cam.pixel(c, SIZE).unwrap();
            lo = lo.min(p);
            hi = hi.max(p);
        }
        let inset = SIZE * FIT_MARGIN;
        assert!(lo.cmpge(inset - 0.5).all() && hi.cmple(SIZE - inset + 0.5).all(), "{lo} {hi}");
        let tight = (lo - inset).min(SIZE - inset - hi).min_element();
        assert!(tight.abs() < 0.5, "no side touches the margin: {lo} {hi}");
    }
}

#[test]
fn a_box_fit_frames_a_long_part_closer_than_its_sphere() {
    let (min, max) = (Vec3::new(-100.0, -2.0, -2.0), Vec3::new(100.0, 2.0, 2.0));
    let mut by_box = Camera { yaw: -std::f32::consts::FRAC_PI_2, pitch: 0.0, ..Default::default() };
    let mut by_sphere = by_box.clone();
    by_box.fit_box(min, max, 1.5);
    by_sphere.fit((min + max) * 0.5, (max - min).length() * 0.5);
    assert!(by_box.distance < by_sphere.distance);
}

#[test]
fn an_empty_box_is_not_fitted() {
    let mut cam = Camera::default();
    assert!(!cam.fit_box(Vec3::ONE, Vec3::ZERO, 1.5));
    assert!(!cam.fit_box(Vec3::ZERO, Vec3::ZERO, 1.5));
    assert_eq!(cam, Camera::default());
}

#[test]
fn the_field_of_view_is_held_to_its_range() {
    assert_eq!(as_fov(None), FOV_DEFAULT);
    assert_eq!(as_fov(Some(5.0)), FOV_MIN);
    assert_eq!(as_fov(Some(90.0)), FOV_MAX);
    assert_eq!(as_fov(Some(f64::NAN)), FOV_DEFAULT);
    assert_eq!(as_fov(Some(30.0)), 30.0);
}

#[test]
fn a_wider_lens_frames_from_closer() {
    let (min, max) = (Vec3::splat(-10.0), Vec3::splat(10.0));
    let mut narrow = Camera::default();
    set_fov(20.0);
    narrow.fit_box(min, max, 1.5);
    let mut wide = Camera::default();
    set_fov(60.0);
    wide.fit_box(min, max, 1.5);
    set_fov(FOV_DEFAULT);
    assert!(wide.distance < narrow.distance);
    assert!((fov_y() - FOV_DEFAULT.to_radians()).abs() < 1e-6);
}

#[test]
fn a_reseat_moves_the_target_along_the_view_axis_and_leaves_the_image() {
    let mut cam = Camera { target: Vec3::new(3.0, 1.0, 2.0), yaw: 0.7, pitch: 0.3, distance: 10.0 };
    let (eye, point) = (cam.eye(), Vec3::new(5.0, 4.0, 1.0));
    let before = cam.pixel(point, SIZE).unwrap();
    cam.reseat(4.0);
    assert!(cam.eye().distance(eye) < 1e-4);
    assert!((cam.depth(cam.target) - 4.0).abs() < 1e-4);
    assert!(cam.pixel(point, SIZE).unwrap().distance(before) < 1e-3);
}

#[test]
fn a_box_wholly_to_one_side_is_off_screen() {
    let cam = Camera { target: Vec3::ZERO, yaw: 0.0, pitch: 0.0, distance: 10.0 };
    let aspect = SIZE.x / SIZE.y;
    assert!(!cam.box_off_screen(Vec3::splat(-1.0), Vec3::splat(1.0), aspect));
    assert!(cam.box_off_screen(Vec3::new(-1.0, 40.0, -1.0), Vec3::new(1.0, 42.0, 1.0), aspect));
    assert!(cam.box_off_screen(Vec3::new(30.0, -1.0, -1.0), Vec3::new(32.0, 1.0, 1.0), aspect));
}

#[test]
fn a_target_far_out_of_the_model_comes_back_into_its_ball() {
    let mut cam = Camera { target: Vec3::ZERO, yaw: 0.0, pitch: 0.0, distance: 100.0 };
    cam.contain(Vec3::ZERO, 5.0);
    assert_eq!(cam.distance, 100.0, "inside the ball it stays");
    let mut cam = Camera { target: Vec3::new(-60.0, 0.0, 0.0), yaw: 0.0, pitch: 0.0, distance: 160.0 };
    let eye = cam.eye();
    cam.contain(Vec3::ZERO, 5.0);
    assert!(cam.eye().distance(eye) < 1e-3, "the image does not move");
    assert!((cam.target.distance(Vec3::ZERO) - 7.5).abs() < 1e-3, "the target sits on the 1.5x ball");
}

#[test]
fn the_home_view_looks_from_fundacad_1s_home_eye() {
    let c = Camera::default();
    let dir = (c.eye() - c.target).normalize();
    assert!(dir.distance(Vec3::new(80.0, -120.0, 90.0).normalize()) < 1e-4);
}

#[test]
fn top_and_bottom_look_straight_along_z_with_x_to_the_right() {
    for (pitch, look) in [(PITCH_LIMIT, -1.0), (-PITCH_LIMIT, 1.0)] {
        let cam = Camera { yaw: -std::f32::consts::FRAC_PI_2, pitch, distance: 10.0, ..Default::default() };
        let view = cam.view();
        assert!(view.is_finite());
        assert!((-view.row(2).truncate()).abs_diff_eq(Vec3::new(0.0, 0.0, look), 1e-6));
        assert!(view.row(0).truncate().abs_diff_eq(Vec3::X, 1e-6));
    }
}

#[test]
fn the_turntable_up_matches_world_z_off_the_poles() {
    let cam = Camera { yaw: 0.7, pitch: 0.4, distance: 10.0, ..Default::default() };
    let z_up = Mat4::look_at_rh(cam.eye(), cam.target, Vec3::Z);
    assert!(cam.view().abs_diff_eq(z_up, 1e-5));
}

/// A 2 mm part, whose 50 mm view half height puts the greatest distance about 121 mm out.
const SMALL: (Vec3, Vec3) = (Vec3::new(14.0, -9.0, 3.0), Vec3::new(15.2, -7.8, 4.2));

struct Flat;

impl Drop for Flat {
    fn drop(&mut self) {
        crate::viewport::display::set_sketch_flat(false);
    }
}

fn flat() -> Flat {
    crate::viewport::display::set_sketch_flat(true);
    Flat
}

fn slanted(distance: f32) -> Camera {
    Camera { target: Vec3::new(14.6, -8.4, 3.6), yaw: 0.7, pitch: 0.3, distance }
}

#[test]
fn a_perspective_reseat_keeps_within_the_content_limits() {
    let _b = crate::viewport::clip::tests::Boxes::set(vec![SMALL]);
    crate::viewport::clip::set_view_height(1000.0);
    let (lo, hi) = (crate::viewport::clip::min_distance(), crate::viewport::clip::max_distance());
    assert!((hi * half_tan() - 50.0).abs() < 1e-3, "{hi}");
    let depths = [lo * 0.5, lo, 60.0, hi, hi * 1.001, f32::NAN];
    let got: Vec<bool> = depths.iter().map(|&d| slanted(90.0).reseat(d)).collect();
    assert_eq!(got, vec![false, true, true, true, false, false]);
    let mut cam = slanted(90.0);
    let was = cam.clone();
    assert!(!cam.reseat(hi * 1.001));
    assert_eq!(cam, was);
}

#[test]
fn an_orthographic_reseat_takes_any_finite_depth_and_leaves_the_image() {
    let _b = crate::viewport::clip::tests::Boxes::set(vec![SMALL]);
    crate::viewport::clip::set_view_height(1000.0);
    let _f = flat();
    let lo = crate::viewport::clip::min_distance();
    let point = Vec3::new(15.0, -8.1, 4.0);
    for depth in [lo * 0.5, -7.5, 900.0] {
        let mut cam = slanted(90.0);
        let before = cam.pixel(point, SIZE).unwrap();
        assert!(cam.reseat(depth), "{depth}");
        assert_eq!(cam.distance, 90.0);
        let eye = slanted(90.0).eye();
        let fwd = (slanted(90.0).target - eye).normalize();
        assert!((cam.target - (eye + fwd * depth)).length() < 1e-3 + depth.abs() * 1e-6, "{depth}");
        assert!(cam.pixel(point, SIZE).unwrap().distance(before) < 1e-3, "{depth}");
    }
    assert!(!slanted(90.0).reseat(f32::INFINITY));
}

#[test]
fn contain_gives_up_where_the_ball_lies_past_the_greatest_distance_in_perspective_only() {
    let _b = crate::viewport::clip::tests::Boxes::set(vec![SMALL]);
    crate::viewport::clip::set_view_height(1000.0);
    let hi = crate::viewport::clip::max_distance();
    let centre = (SMALL.0 + SMALL.1) * 0.5;
    // Looking along +x at the ball from 300 out, the target 40 short of it: the crossing lies near depth 300.
    let aimed = |depth_to_ball: f32| {
        let target = centre - Vec3::X * (depth_to_ball - 40.0);
        Camera { target, yaw: std::f32::consts::PI, pitch: 0.0, distance: 40.0 }
    };
    let mut cam = aimed(300.0);
    assert!((cam.depth(centre) - 300.0).abs() < 1e-3 && 300.0 > hi);
    let was = cam.clone();
    cam.contain(centre, 1.0);
    assert_eq!(cam, was, "past {hi} it stays");
    let mut cam = aimed(100.0);
    cam.contain(centre, 1.0);
    assert!((cam.depth(cam.target) - 98.5).abs() < 1e-3, "{cam:?}");
    let _f = flat();
    let mut cam = aimed(300.0);
    cam.contain(centre, 1.0);
    assert!(cam.target.distance(centre - Vec3::X * 1.5) < 1e-3, "{cam:?}");
    assert_eq!(cam.distance, 40.0);
}
