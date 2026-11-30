use glam::Vec2;

use super::boxed;
use crate::viewport::area::{drag_box, Mode};

fn shapes() -> Vec<(String, Vec<Vec2>)> {
    vec![
        ("l1".into(), vec![Vec2::new(10.0, 10.0), Vec2::new(20.0, 10.0)]),
        ("l2".into(), vec![Vec2::new(10.0, 50.0), Vec2::new(90.0, 50.0)]),
        ("p1".into(), vec![Vec2::new(30.0, 30.0)]),
        ("far".into(), vec![Vec2::new(200.0, 200.0), Vec2::new(210.0, 200.0)]),
    ]
}

#[test]
fn a_rightward_box_takes_only_shapes_wholly_inside() {
    let (r, mode) = drag_box(Vec2::new(0.0, 0.0), Vec2::new(60.0, 60.0));
    assert_eq!(mode, Mode::Window);
    assert_eq!(boxed(&shapes(), &r, mode, &[]), ["l1", "p1"]);
}

#[test]
fn a_leftward_box_takes_every_shape_it_touches() {
    let (r, mode) = drag_box(Vec2::new(60.0, 60.0), Vec2::new(0.0, 0.0));
    assert_eq!(mode, Mode::Crossing);
    assert_eq!(boxed(&shapes(), &r, mode, &[]), ["l1", "l2", "p1"]);
}

#[test]
fn an_additive_box_keeps_the_selection_from_the_press_and_adds_each_shape_once() {
    let (r, mode) = drag_box(Vec2::new(0.0, 0.0), Vec2::new(60.0, 60.0));
    let base = vec!["far".to_string(), "l1".to_string()];
    assert_eq!(boxed(&shapes(), &r, mode, &base), ["far", "l1", "p1"]);
    let nan = vec![("x".to_string(), vec![Vec2::NAN, Vec2::new(5.0, 5.0)])];
    assert!(boxed(&nan, &r, mode, &[]).is_empty(), "a point behind the eye is never inside");
}
