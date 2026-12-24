use super::*;
use crate::viewport::camera::Camera;

const SIZE: (u32, u32) = (1500, 1000);

fn views() -> [Mat4; 2] {
    let cam = Camera::default();
    let near = Mat4::perspective_rh(0.8, 1.5, 1.0, 5000.0);
    [cam.ortho(1.5) * cam.view(), near * cam.view()]
}

#[test]
fn a_boxs_pixels_hold_every_point_of_it_and_little_more() {
    let (lo, hi) = (Vec3::new(3.0, -9.0, 2.0), Vec3::new(17.0, 4.0, 11.0));
    for view_proj in views() {
        let [x, y, w, h] = rect(view_proj, (lo, hi), SIZE).expect("in view");
        assert!(w < SIZE.0 && h < SIZE.1, "{w} x {h}");
        let (mut from, mut to) = (Vec2::splat(1e9), Vec2::splat(-1e9));
        for i in 0..1000 {
            let share = Vec3::new((i % 10) as f32, (i / 10 % 10) as f32, (i / 100) as f32) / 9.0;
            let q = view_proj.project_point3(lo + (hi - lo) * share);
            let p = Vec2::new((q.x * 0.5 + 0.5) * SIZE.0 as f32, (0.5 - q.y * 0.5) * SIZE.1 as f32);
            (from, to) = (from.min(p), to.max(p));
        }
        let (at, end) = (Vec2::new(x as f32, y as f32), Vec2::new((x + w) as f32, (y + h) as f32));
        assert!((from - at).min_element() >= 2.0 && (end - to).min_element() >= 2.0, "{from} {to} in {at} {end}");
        assert!((from - at).max_element() < 4.0 && (end - to).max_element() < 4.0, "{from} {to} in {at} {end}");
    }
}

#[test]
fn a_box_out_of_view_has_no_pixels_and_one_around_the_eye_has_all() {
    let [ortho, near] = views();
    let cam = Camera::default();
    let aside = cam.target + cam.view().inverse().transform_vector3(Vec3::X * 1e5);
    let small = Vec3::splat(3.0);
    assert_eq!(rect(ortho, (aside - small, aside + small), SIZE), None);
    assert_eq!(rect(near, (aside - small, aside + small), SIZE), None);
    assert_eq!(rect(near, (cam.eye() - small, cam.eye() + small), SIZE), Some([0, 0, 1500, 1000]));
}

#[test]
fn a_draws_number_is_whole_not_zero_and_its_own() {
    let mut seen = std::collections::HashSet::new();
    for revision in [0, 1, 1023] {
        for slot in 0..8191 {
            let n = number(revision, slot);
            assert!((1.0..16_777_216.0).contains(&n) && n.fract() == 0.0, "{revision} {slot}: {n}");
            assert!(seen.insert(n as u32), "{revision} {slot}: {n} twice");
        }
    }
}
