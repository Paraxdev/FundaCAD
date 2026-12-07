use glam::{DVec3, Vec2, Vec3};
use gpui::{point, px};
use serde_json::json;

use super::{marker_at, openable, pair_opens, step_to_open, Under};
use crate::selection::Mods;
use crate::tools::Doc;
use crate::viewport::datums::geom::Mark;

fn some(s: &str) -> Option<String> {
    Some(s.to_string())
}

fn face(owner: Option<&str>, t: f64) -> Option<(Option<String>, f64)> {
    Some((owner.map(str::to_string), t))
}

fn plane(id: &str, t: f64) -> Option<(String, f64)> {
    Some((id.to_string(), t))
}

#[test]
fn a_profile_is_asked_before_everything_else() {
    let u = Under { area: some("sk1"), marker: some("q1"), plane: plane("d1", 1.0), face: face(Some("ex1"), 9.0) };
    assert_eq!(step_to_open(u), some("sk1"));
}

#[test]
fn a_datum_point_or_axis_is_over_the_model() {
    let u = Under { marker: some("q1"), face: face(Some("ex1"), 9.0), ..Default::default() };
    assert_eq!(step_to_open(u), some("q1"));
}

#[test]
fn a_face_opens_the_feature_that_made_it_over_a_plane_behind_it() {
    let u = Under { plane: plane("d1", 20.0), face: face(Some("ex1"), 9.0), ..Default::default() };
    assert_eq!(step_to_open(u), some("ex1"));
}

#[test]
fn a_plane_square_in_front_of_the_model_wins_as_a_single_click_takes_it() {
    let u = Under { plane: plane("d1", 4.0), face: face(Some("ex1"), 9.0), ..Default::default() };
    assert_eq!(step_to_open(u), some("d1"));
}

#[test]
fn a_face_with_no_owner_opens_nothing_not_the_datum_behind_it() {
    let u = Under { plane: plane("d1", 20.0), face: face(None, 9.0), ..Default::default() };
    assert_eq!(step_to_open(u), None);
}

#[test]
fn off_the_model_a_plane_opens_and_an_empty_spot_does_nothing() {
    assert_eq!(step_to_open(Under { plane: plane("d1", 4.0), ..Default::default() }), some("d1"));
    assert_eq!(step_to_open(Under::default()), None);
}

fn doc() -> Doc {
    json!({
        "features": [{"id": "sk1"}, {"id": "ex1"}, {"id": "ex2"}, {"id": "ex3"}],
        "suppressed": ["ex2"],
        "rollback": 3,
    })
    .as_object()
    .unwrap()
    .clone()
}

#[test]
fn only_a_live_step_of_the_document_opens() {
    let d = doc();
    assert!(openable(&d, "sk1") && openable(&d, "ex1"));
    assert!(!openable(&d, "ex2"), "suppressed");
    assert!(!openable(&d, "ex3"), "past the rollback marker");
    assert!(!openable(&d, "XY"), "an Origin plane is no step");
}

#[test]
fn only_the_plain_second_click_of_a_still_pair_opens() {
    let plain = Mods::default();
    let at = point(px(50.), px(50.));
    assert!(pair_opens(Some(point(px(51.), px(50.))), at, 2, plain));
    assert!(!pair_opens(Some(at), at, 1, plain), "a single click");
    assert!(!pair_opens(None, at, 2, plain), "the first press dragged or another handler took it");
    assert!(!pair_opens(Some(point(px(80.), px(50.))), at, 2, plain), "the first click was elsewhere");
    assert!(!pair_opens(Some(at), at, 2, Mods { ctrl: true, shift: false }));
    assert!(!pair_opens(Some(at), at, 2, Mods { ctrl: false, shift: true }));
}

/// Looking down -Z, a world point lands on screen at its x and y, 1 mm a pixel.
fn top(p: Vec3) -> Option<Vec2> {
    Some(Vec2::new(p.x, p.y))
}

fn marks() -> Vec<Mark> {
    vec![
        Mark::Axis { id: "a1".into(), origin: DVec3::new(0.0, 4.0, 0.0), dir: DVec3::X },
        Mark::Point { id: "q1".into(), at: DVec3::new(3.0, 3.0, 0.0) },
    ]
}

fn at(x: f32, y: f32) -> Option<String> {
    marker_at(&marks(), 20.0, Vec2::new(x, y), top).map(str::to_string)
}

#[test]
fn the_nearest_point_or_axis_within_reach_is_taken() {
    assert_eq!(at(4.0, 2.0), some("q1"), "the nearer of the point and the axis");
    assert_eq!(at(-15.0, 8.0), some("a1"));
    assert_eq!(at(-15.0, -10.0), None);
    assert_eq!(marker_at(&[], 20.0, Vec2::ZERO, top), None);
}

#[test]
fn an_axis_half_behind_the_eye_is_taken_on_its_seen_part() {
    let m = vec![Mark::Axis { id: "a1".into(), origin: DVec3::ZERO, dir: DVec3::X }];
    // Only x below 5 is in front of the eye.
    let front = |p: Vec3| (p.x < 5.0).then(|| Vec2::new(p.x, p.y));
    assert_eq!(marker_at(&m, 20.0, Vec2::new(-10.0, 2.0), front), Some("a1"));
    assert_eq!(marker_at(&m, 20.0, Vec2::new(4.0, 2.0), front), Some("a1"));
    assert_eq!(marker_at(&m, 20.0, Vec2::new(12.0, 2.0), front), None, "past where it goes behind");
    assert_eq!(marker_at(&m, 20.0, Vec2::ZERO, |_| None), None, "wholly behind");
}
