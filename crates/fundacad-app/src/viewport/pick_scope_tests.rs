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
