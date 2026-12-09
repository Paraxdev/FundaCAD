use glam::DVec3;
use serde_json::json;

use super::{rebases, settle, shown, sized, typed, Typed};
use crate::viewport::gizmo::Handle;

#[test]
fn move_runs_along_the_arrow_last_grabbed_and_refuses_without_one() {
    let f = json!({"type": "move", "dx": 5, "dy": 2});
    assert_eq!(shown(&f, None, DVec3::ZERO, [1.0; 3], Some(Handle::Arrow(1)), None)[0], 2.0);
    let out = typed(&f, None, DVec3::ZERO, Some(Handle::Arrow(1)), None, Typed::Move, 12.0).unwrap();
    assert_eq!((out["dx"].as_f64(), out["dy"].as_f64()), (Some(5.0), Some(12.0)));
    assert!(typed(&f, None, DVec3::ZERO, None, None, Typed::Move, 3.0).is_err());
    assert!(typed(&f, None, DVec3::ZERO, Some(Handle::Cube(0)), None, Typed::Move, 3.0).is_err());
}

#[test]
fn angle_turns_about_the_last_ring_and_keeps_the_pivot_in_place() {
    let f = json!({"type": "move"});
    let pivot = DVec3::new(10.0, 0.0, 0.0);
    let out = typed(&f, None, pivot, Some(Handle::Ring(2)), None, Typed::Turn, 90.0).unwrap();
    assert_eq!(out["rz"].as_f64(), Some(90.0));
    assert_eq!(shown(&out, None, pivot, [1.0; 3], Some(Handle::Ring(2)), None)[1], 90.0);
    let (_, travel) = crate::viewport::gizmo::decompose(&out, pivot);
    assert!(travel.length() < 1e-3);
    assert!(typed(&f, None, pivot, Some(Handle::Arrow(0)), None, Typed::Turn, 30.0).is_err());
}

#[test]
fn scale_stretches_along_the_last_cube_and_refuses_without_one() {
    assert_eq!(sized([1.0, 2.0, 1.0], Some(Handle::Cube(2)), 3.0), Ok([1.0, 2.0, 3.0]));
    assert_eq!(sized([1.0; 3], Some(Handle::Cube(0)), 0.0), Ok([0.01, 1.0, 1.0]));
    assert_eq!(sized([1.0; 3], None, 1.5), Err("Click a cube for the scale to stretch along".into()));
    assert!(sized([1.0; 3], Some(Handle::Arrow(0)), 1.5).is_err());
    assert_eq!(shown(&json!({}), None, DVec3::ZERO, [1.0, 2.0, 4.0], Some(Handle::Cube(2)), None)[2], 4.0);
}

#[test]
fn after_an_enter_move_and_angle_count_from_it() {
    let pivot = DVec3::new(10.0, 0.0, 0.0);
    let base = json!({"type": "move", "dx": 5, "rz": 90});
    let (b, at) = (Some(&base), Some(Handle::Arrow(0)));
    assert_eq!(shown(&base, b, pivot, [1.0; 3], at, None)[0], 0.0);
    let out = typed(&base, b, pivot, at, None, Typed::Move, 3.0).unwrap();
    assert_eq!(out["dx"].as_f64(), Some(8.0));
    assert_eq!(shown(&out, b, pivot, [1.0; 3], at, None)[0], 3.0);
    let ring = Some(Handle::Ring(2));
    assert_eq!(shown(&base, b, pivot, [1.0; 3], ring, None)[1], 0.0);
    let turned = typed(&base, b, pivot, ring, None, Typed::Turn, 30.0).unwrap();
    assert_eq!(turned["rz"].as_f64(), Some(120.0));
    assert_eq!(shown(&turned, b, pivot, [1.0; 3], ring, None)[1], 30.0);
    let (_, before) = crate::viewport::gizmo::decompose(&base, pivot);
    let (_, after) = crate::viewport::gizmo::decompose(&turned, pivot);
    assert!(before.distance(after) < 1e-3);
}

#[test]
fn esc_after_an_enter_keeps_that_enter_but_a_snapshot_left_by_an_ended_run_is_never_restored() {
    let doc = || json!({"features": [{"type": "move", "dx": 5}]}).as_object().cloned();
    let mut entered = doc();
    assert_eq!(settle(true, true, &mut entered), (true, None));
    assert_eq!(settle(false, true, &mut entered), (true, doc()));
    assert_eq!(entered, None);
    assert_eq!(settle(false, true, &mut entered), (false, None));
    let mut stale = doc();
    assert_eq!(settle(false, false, &mut stale), (false, None));
    assert_eq!(stale, None);
}

#[test]
fn a_drag_let_go_starts_the_counts_again_only_when_it_left_the_bodies_moved() {
    let pressed = crate::tools::Doc::new();
    let mut moved = pressed.clone();
    moved.insert("moved".into(), json!(true));
    assert!(rebases(Handle::Arrow(0), Some(&pressed), Some(&moved)));
    assert!(rebases(Handle::Ring(1), Some(&pressed), Some(&moved)));
    assert!(rebases(Handle::Cube(2), Some(&pressed), Some(&moved)));
    assert!(!rebases(Handle::Arrow(0), Some(&pressed), Some(&pressed.clone())));
    assert!(!rebases(Handle::Origin, Some(&pressed), Some(&moved)));
    assert!(!rebases(Handle::Arrow(0), None, Some(&moved)));
}
