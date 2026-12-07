use glam::{DVec3, Vec2, Vec3};

use super::{datum_at, step_to_open};
use crate::sketch::Plane;
use crate::viewport::datums::geom::Mark;

fn some(s: &str) -> Option<String> {
    Some(s.to_string())
}

#[test]
fn a_profile_is_asked_before_the_face_it_lies_on() {
    assert_eq!(step_to_open(some("sk1"), Some(some("ex1")), || some("d1")), some("sk1"));
}

#[test]
fn a_face_opens_the_feature_that_made_it() {
    assert_eq!(step_to_open(None, Some(some("ex1")), || some("d1")), some("ex1"));
}

#[test]
fn a_face_with_no_owner_opens_nothing_not_the_datum_behind_it() {
    assert_eq!(step_to_open(None, Some(None), || some("d1")), None);
}

#[test]
fn off_the_model_a_datum_opens_and_an_empty_spot_does_nothing() {
    assert_eq!(step_to_open(None, None, || some("d1")), some("d1"));
    assert_eq!(step_to_open(None, None, || None), None);
}

/// Looking down -Z, a world point lands on screen at its x and y, 1 mm a pixel.
fn top(p: Vec3) -> Option<Vec2> {
    Some(Vec2::new(p.x, p.y))
}

fn marks() -> Vec<Mark> {
    let mut high = Plane::named("XY").unwrap();
    high.origin = DVec3::new(0.0, 0.0, 5.0);
    vec![
        Mark::Plane { id: "p1".into(), plane: high },
        Mark::Axis { id: "a1".into(), origin: DVec3::new(0.0, 4.0, 0.0), dir: DVec3::X },
        Mark::Point { id: "q1".into(), at: DVec3::new(3.0, 3.0, 0.0) },
    ]
}

fn at(x: f32, y: f32) -> Option<String> {
    let m = marks();
    let down = Vec3::new(0.0, 0.0, -1.0);
    datum_at(&m, 20.0, Vec2::new(x, y), top, Vec3::new(x, y, 50.0), down).map(str::to_string)
}

#[test]
fn a_point_or_axis_within_reach_wins_over_the_plane_square_under_it() {
    assert_eq!(at(4.0, 2.0), some("q1"), "the nearer of the point and the axis");
    assert_eq!(at(-15.0, 8.0), some("a1"));
    assert_eq!(at(-15.0, -10.0), some("p1"), "only the square is under it");
}

#[test]
fn past_every_datum_nothing_is_taken() {
    assert_eq!(at(60.0, 60.0), None);
    assert_eq!(datum_at(&[], 20.0, Vec2::ZERO, top, Vec3::Z, Vec3::NEG_Z), None);
}

#[test]
fn an_axis_behind_the_eye_is_not_taken() {
    let m = vec![Mark::Axis { id: "a1".into(), origin: DVec3::ZERO, dir: DVec3::X }];
    assert_eq!(datum_at(&m, 20.0, Vec2::ZERO, |_| None, Vec3::Z, Vec3::NEG_Z), None);
}
