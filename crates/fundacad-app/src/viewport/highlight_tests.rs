use glam::{Mat4, Vec3};

use super::*;

#[test]
fn a_selected_body_glows_at_the_select_intensity_hovered_or_not() {
    assert_eq!(intensity(1.0, 0.0), GLOW_SELECT);
    assert_eq!(intensity(1.0, 1.0), GLOW_SELECT);
    assert_eq!(intensity(0.0, 1.0), GLOW_HOVER);
    assert_eq!(intensity(0.0, 0.0), Intensity { fill: 0.0, rim: 0.0 });
}

#[test]
fn the_glow_fades_to_a_quarter_as_the_body_fills_the_view() {
    assert_eq!(glow_fade(0.0), 1.0);
    assert_eq!(glow_fade(0.4), 1.0);
    assert!((glow_fade(0.65) - 0.625).abs() < 1e-6);
    assert!((glow_fade(0.9) - 0.25).abs() < 1e-6);
    assert!((glow_fade(1.0) - 0.25).abs() < 1e-6);
}

#[test]
fn coverage_is_the_clipped_share_of_the_screen() {
    let id = Mat4::IDENTITY;
    let half = screen_coverage(Vec3::new(-1.0, -1.0, 0.0), Vec3::new(0.0, 1.0, 0.0), id);
    assert!((half - 0.5).abs() < 1e-6);
    let beyond = screen_coverage(Vec3::splat(-5.0), Vec3::splat(5.0), id);
    assert!((beyond - 1.0).abs() < 1e-6);
    assert_eq!(screen_coverage(Vec3::new(2.0, 2.0, 0.0), Vec3::new(3.0, 3.0, 0.0), id), 0.0);
    assert_eq!(screen_coverage(Vec3::ONE, Vec3::ZERO, id), 0.0);
}

#[test]
fn a_box_around_the_eye_covers_the_whole_view() {
    let view = Mat4::look_at_rh(Vec3::ZERO, Vec3::X, Vec3::Z);
    let proj = Mat4::perspective_rh(0.8, 1.5, 0.1, 100.0);
    assert_eq!(screen_coverage(Vec3::splat(-1.0), Vec3::splat(1.0), proj * view), 1.0);
}
