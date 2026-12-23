use glam::{Vec2, Vec3};

use super::*;

#[test]
fn an_edge_filling_the_view_or_a_view_on_a_detail_votes_for_the_one_edge() {
    assert!(zoomed_in(Some(900.0), 1000.0, None, None));
    assert!(!zoomed_in(Some(500.0), 1000.0, Some(0.1), Some(100.0)));
    assert!(zoomed_in(Some(50.0), 1000.0, Some(0.03), Some(100.0)));
    assert!(!zoomed_in(Some(50.0), 1000.0, Some(0.2), Some(100.0)));
}

#[test]
fn a_missing_or_broken_reading_withholds_its_vote() {
    assert!(!zoomed_in(None, 1000.0, None, Some(100.0)));
    assert!(!zoomed_in(Some(f32::NAN), 1000.0, Some(0.2), Some(100.0)));
    assert!(!zoomed_in(Some(950.0), 0.0, Some(0.01), Some(100.0)));
    assert!(!zoomed_in(None, 1000.0, Some(0.01), Some(0.0)));
}

#[test]
fn the_screen_extent_is_the_projected_boxs_diagonal_and_none_behind_the_camera() {
    let line = [Vec3::ZERO, Vec3::new(3.0, 0.0, 0.0), Vec3::new(3.0, 4.0, 0.0)];
    let flat = |p: Vec3| Some(Vec2::new(p.x, p.y) * 10.0);
    assert!((screen_extent(&line, flat).unwrap() - 50.0).abs() < 1e-4);
    assert_eq!(screen_extent(&line, |p: Vec3| (p.y < 1.0).then(|| Vec2::new(p.x, p.y))), None);
    assert_eq!(screen_extent(&line[..1], flat), None);
}

#[test]
fn a_pixels_world_size_is_the_same_at_the_target_orthographic_or_perspective_and_none_behind_the_eye() {
    use gpui::{point, px, size, Bounds};

    use crate::viewport::Camera;

    let mut v = Viewport::new();
    v.win.bounds = Bounds { origin: point(px(0.), px(0.)), size: size(px(800.), px(600.)) };
    let at = |v: &mut Viewport, yaw: f32, pitch: f32| {
        v.win.camera = Camera { target: Vec3::ZERO, yaw, pitch, distance: 50.0 };
        (v.win.camera.ortho_now(), v.px_size(Vec3::ZERO).unwrap())
    };
    let (ortho, flat) = at(&mut v, 0.0, 0.0);
    let (persp, angled) = at(&mut v, 0.4, 0.3);
    assert!(ortho && !persp);
    let expect = 2.0 * v.win.camera.half_height() as f64 / 600.0;
    assert!((flat - expect).abs() < expect * 1e-3, "{flat} {expect}");
    assert!((angled - expect).abs() < expect * 1e-3, "{angled} {expect}");
    let behind = v.win.camera.eye() * 3.0 - v.win.camera.target * 2.0;
    assert_eq!(v.px_size(behind), None);
}
