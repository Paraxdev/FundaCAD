use glam::{Vec2, Vec3};

use super::*;
use crate::viewport::camera::{HOME_PITCH, HOME_YAW};

#[test]
fn the_picture_looks_from_the_home_corner_at_the_boxes_middle() {
    let cam = camera((Vec3::new(0., 0., 0.), Vec3::new(40., 20., 10.))).unwrap();
    assert_eq!((cam.yaw, cam.pitch), (HOME_YAW, HOME_PITCH));
    assert!(cam.target.distance(Vec3::new(20., 10., 5.)) < 1e-4);
    let eye = cam.eye() - cam.target;
    assert!(eye.y < 0. && eye.x > 0. && eye.z > 0., "front right and above: {eye:?}");
}

#[test]
fn every_corner_of_the_model_lands_inside_the_picture() {
    let (min, max) = (Vec3::new(-5., -30., 0.), Vec3::new(5., 30., 8.));
    let cam = camera((min, max)).unwrap();
    let px = Vec2::new(WIDTH as f32, HEIGHT as f32);
    let mut touches = false;
    for i in 0..8 {
        let c = Vec3::select(glam::BVec3::new(i & 1 != 0, i & 2 != 0, i & 4 != 0), max, min);
        let p = cam.pixel(c, px).unwrap();
        assert!(p.x >= 0. && p.y >= 0. && p.x <= px.x && p.y <= px.y, "corner {c} at {p}");
        touches |= p.x < px.x * 0.25 || p.x > px.x * 0.75 || p.y < px.y * 0.25 || p.y > px.y * 0.75;
    }
    assert!(touches, "the model fills the picture rather than sitting small in it");
}

#[test]
fn an_empty_model_has_no_picture() {
    assert!(camera((Vec3::ONE, Vec3::ZERO)).is_none());
    assert!(camera((Vec3::splat(f32::NAN), Vec3::ONE)).is_none());
}

#[test]
fn a_flat_or_point_model_still_gets_a_camera() {
    let cam = camera((Vec3::ZERO, Vec3::ZERO)).unwrap();
    assert!(cam.distance.is_finite() && cam.distance > 0.);
}

#[test]
fn rows_are_padded_to_the_copy_alignment() {
    assert_eq!(padded_row(480), 2048);
    assert_eq!(padded_row(1), 256);
    assert_eq!(padded_row(65), 512);
}

#[test]
fn unpad_drops_the_padding_and_swaps_bgra() {
    let row = 256;
    let mut data = vec![0u8; row * 2];
    data[..8].copy_from_slice(&[1, 2, 3, 0, 4, 5, 6, 0]);
    data[row..row + 8].copy_from_slice(&[7, 8, 9, 0, 10, 11, 12, 0]);
    assert_eq!(unpad(&data, row as u32, 2, 2, false), [1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255, 10, 11, 12, 255]);
    assert_eq!(unpad(&data, row as u32, 2, 2, true)[..4], [3, 2, 1, 255]);
}

#[test]
fn what_differs_between_black_and_white_ground_is_see_through() {
    let half = |ground: u8| (f32::from(ground) * 0.5 + 100. * 0.5) as u8;
    let black = [10, 20, 30, 255, 0, 0, 0, 255, half(0), half(0), half(0), 255, 0, 0, 0, 255];
    let white = [10, 20, 30, 255, 255, 255, 255, 255, half(255), half(255), half(255), 255, 1, 1, 1, 255];
    let got = see_through(&black, &white);
    assert_eq!(got[..8], [10, 20, 30, 255, 0, 0, 0, 0], "a solid pixel stays and bare ground is gone");
    let [r, _, _, a] = got[8..12] else { unreachable!() };
    assert!(r.abs_diff(100) <= 1 && a.abs_diff(128) <= 1, "half covered with a gray of 100: {r} {a}");
    assert_eq!(got[12..], [0, 0, 0, 255], "a shadow's black that only wavers is solid");
}

#[test]
fn a_still_shrinks_to_fit_the_texture_the_readback_and_the_pixel_budget() {
    let big = (u32::MAX, u64::MAX);
    assert_eq!(still_size(1000., 500., 2., big), Some((2000, 1000)));
    let (w, h) = still_size(2000., 1000., 4., (4096, u64::MAX)).unwrap();
    assert!(w <= 4096 && h <= 4096 && w >= 4000, "{w} {h}");
    let buffer = 256 << 20;
    let (w, h) = still_size(3000., 1700., 4., (16384, buffer)).unwrap();
    assert!(u64::from(padded_row(w)) * u64::from(h) <= buffer && u64::from(w) * u64::from(h) <= STILL_PIXELS);
    let (w, _) = still_size(9000., 100., 1., (8192, u64::MAX)).unwrap();
    assert!(w <= 8192, "an oversize view is brought below its own size rather than let through");
    assert_eq!(still_size(0., 100., 1., big), None);
}

#[gpui::test]
fn a_build_that_failed_leaves_no_picture_of_the_one_before_it_in_the_file(app: &mut gpui::TestAppContext) {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-failed-picture", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("block.funda");
    let mut doc = crate::files::new_document();
    doc.insert(
        "features".into(),
        serde_json::json!([{"id": "f1", "type": "box", "length": 30, "width": 20, "height": 12}]),
    );
    crate::files::write(&path, &doc, None).unwrap();
    let Some((_files, v, cx)) = crate::shell::test_app::open(app, Some(path)) else { return };
    crate::shell::test_app::wait("the box", cx, |cx| v.read(cx).shows_model() && !v.read(cx).building());
    let picture = |v: &mut Viewport| {
        v.picture_for_file().and_then(|p| crate::home::thumbs::jpeg(p, std::time::Duration::from_secs(20)))
    };
    if cx.update(|_, cx| v.update(cx, |v, _| picture(v))).is_none() {
        eprintln!("skipped: no GPU");
        return;
    }
    cx.update(|_, cx| {
        v.update(cx, |v, _| {
            let session = v.session.as_mut().unwrap();
            session.sent += 1;
            v.build_seen.failed = Some((session.sent, "no".into()));
            assert!(!v.building() && v.shows_model());
            assert_eq!(picture(v), None);
        })
    });
}
