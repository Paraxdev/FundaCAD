use std::sync::Arc;

use glam::Vec3;
use serde_json::json;

use super::*;
use crate::viewport::scene::tests::block;

fn tall() -> Vec<SceneBody> {
    vec![SceneBody::new(Arc::new(block(Vec3::ZERO, Vec3::new(10.0, 10.0, 5.0), "ex1")))]
}

fn at(d: f64) -> Value {
    json!({"id": "ex1", "distance": d})
}

#[test]
fn the_far_cap_follows_the_depth_before_the_build_lands() {
    let mut r = Reach::new(&at(5.0), Vec3::new(5.0, 5.0, 0.0), Vec3::Z);
    r.retarget(&tall(), 1e-3);
    assert_eq!(r.stretch(), Some((0, Vec3::ZERO)));
    r.step(&at(8.0), Some(3));
    assert_eq!(r.stretch(), Some((0, Vec3::Z * 3.0)));
    r.step(&at(9.0), Some(4));
    assert!(r.shown(3));
    r.retarget(&tall(), 1e-3);
    assert!(r.lost, "this test mesh has no cap at 8");
    assert_eq!(r.stretch(), None);
    assert!(!r.shown(4));
}

#[test]
fn a_cut_floor_facing_back_is_found() {
    let mut r = Reach::new(&json!({"id": "ex1", "distance": -5.0}), Vec3::new(5.0, 5.0, 5.0), Vec3::Z);
    r.retarget(&tall(), 1e-3);
    assert!(!r.lost);
    r.step(&json!({"id": "ex1", "distance": -4.0}), Some(1));
    assert_eq!(r.stretch(), Some((0, Vec3::Z)));
}

#[test]
fn a_refused_depth_leaves_the_cap_where_it_was() {
    let mut r = Reach::new(&at(5.0), Vec3::new(5.0, 5.0, 0.0), Vec3::Z);
    r.retarget(&tall(), 1e-3);
    r.step(&at(7.0), Some(1));
    r.step(&at(40.0), None);
    assert_eq!(r.stretch(), Some((0, Vec3::Z * 2.0)));
}

#[test]
fn a_pull_through_the_base_stops_the_cap_on_it() {
    let mut r = Reach::new(&at(5.0), Vec3::new(5.0, 5.0, 0.0), Vec3::Z);
    r.retarget(&tall(), 1e-3);
    r.step(&at(-3.0), Some(1));
    assert_eq!(r.stretch(), Some((0, Vec3::Z * -5.0)));
}

#[test]
fn a_stopped_build_ends_the_preview_unless_a_newer_one_follows() {
    let mut r = Reach::new(&at(5.0), Vec3::ZERO, Vec3::Z);
    r.step(&at(6.0), Some(7));
    r.step(&at(7.0), Some(8));
    assert!(r.stopped(7), "superseded by 8");
    assert!(!r.stopped(8));
}

#[test]
fn another_features_body_is_not_stretched() {
    let mut r = Reach::new(&json!({"id": "ex2", "distance": 5.0}), Vec3::ZERO, Vec3::Z);
    r.retarget(&tall(), 1e-3);
    assert!(r.lost);
}

#[test]
fn a_failed_last_write_ends_the_preview_on_the_last_good_mesh() {
    let mut r = Reach::new(&at(5.0), Vec3::ZERO, Vec3::Z);
    assert!(!r.waiting());
    r.step(&at(6.0), Some(7));
    r.step(&at(7.0), Some(8));
    assert!(r.failed(7), "a later write is still on its way");
    assert!(!r.failed(8));
}
