use super::feed::*;
use crate::viewport::camera::Camera as ViewCamera;
use crate::viewport::scene::Body;
use glam::Vec3;

fn triangle(normals: bool) -> Body {
    Body {
        id: "b1".into(),
        etag: "e7".into(),
        positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        normals: normals.then(|| vec![0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0]),
        indices: vec![0, 1, 2],
        ..Default::default()
    }
}

#[test]
fn a_mesh_is_keyed_by_body_and_etag() {
    let b = triangle(true);
    let d = body_desc(&b);
    assert_eq!(d.key, "b1@e7");
    assert_eq!(d.id, "b1");
    assert_eq!(d.xf(), [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
    let m = &d.materials[0];
    assert_eq!((m.metalness, m.roughness), (Some(METALNESS), Some(ROUGHNESS)));
}

#[test]
fn a_mesh_without_normals_gets_flat_ones() {
    let m = mesh_of(&triangle(false));
    assert_eq!(m.positions.len(), 3);
    assert_eq!(m.normals, vec![[0.0, 0.0, 1.0]; 3]);
    assert_eq!(m.tri_count(), 1);
    let given = mesh_of(&triangle(true));
    assert_eq!(given.indices, vec![0, 1, 2]);
}

#[test]
fn the_traced_camera_looks_where_the_viewport_does() {
    let cam = ViewCamera::default();
    let c = camera_of(&cam, 1.5);
    let eye = Vec3::from(c.eye);
    let fwd = (Vec3::from(c.target) - eye).normalize();
    assert!((eye - cam.eye()).length() < 1e-4);
    assert!(fwd.dot((cam.target - cam.eye()).normalize()) > 0.9999);
    assert!(c.ortho.is_none());
    assert!((c.fov - crate::viewport::camera::fov_y().to_degrees()).abs() < 1e-4);
}

#[test]
fn the_background_round_trips_through_the_neutral_tone_map() {
    let bg = background_of([0x2a, 0x2e, 0x33]);
    assert!(bg.iter().all(|v| *v > 0.0 && *v < 0.1));
    let white = inverse_neutral([0.95, 0.95, 0.95]);
    assert!(white[0] > 0.95, "a light ground maps above itself, {white:?}");
}

#[test]
fn the_rig_is_key_and_fill_at_the_brightness() {
    let l = look_of(1.5, [0.1; 3]);
    let lights = l.lights.unwrap();
    let s = lights.as_slice();
    assert_eq!(s.len(), 2);
    assert_eq!(s[0].color, [KEY_INTENSITY * 1.5; 3]);
    assert_eq!(s[1].color, [FILL_INTENSITY * 1.5; 3]);
    assert_eq!(l.env_intensity, 1.5);
    assert_eq!(l.background, Some([0.1; 3]));
}

#[test]
fn bloom_only_shows_once_its_threshold_is_under_one() {
    assert!(bloom_of(DEFAULT_BLOOM, [0.0; 3], 800, 600).is_none());
    let b = bloom_of(1.0, [0.0; 3], 800, 600).unwrap();
    assert!((b.strength - 0.7).abs() < 1e-6);
    assert!((b.threshold - 0.8).abs() < 1e-6);
    assert_eq!(b.side, 400);
    assert!(bloom_of(1.0, [1.0; 3], 800, 600).unwrap().threshold > 1.0, "the ground never blooms");
}

#[test]
fn a_frame_with_an_unsampled_band_is_held_back() {
    let (w, h) = (40u32, 30u32);
    let mut px = vec![255u8; (w * h * 4) as usize];
    assert!(every_pixel_sampled(&px, w, h));
    for x in 0..w {
        px[(((h - 1) * w + x) * 4 + 3) as usize] = 0;
    }
    assert!(!every_pixel_sampled(&px, w, h), "the last row is not sampled yet");
    px.iter_mut().skip(3).step_by(4).for_each(|a| *a = 128);
    assert!(every_pixel_sampled(&px, w, h), "a coarse picture's marker alpha counts as sampled");
    assert!(!every_pixel_sampled(&px[..8], w, h), "a short buffer is not a whole frame");
}

#[test]
fn a_one_pixel_frame_is_checked_at_that_pixel() {
    assert!(every_pixel_sampled(&[9, 9, 9, 255], 1, 1));
    assert!(!every_pixel_sampled(&[9, 9, 9, 0], 1, 1));
}
