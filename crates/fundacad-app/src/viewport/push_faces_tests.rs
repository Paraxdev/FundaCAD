use serde_json::{json, Value};

use super::*;

fn face(body: &str, face: u32, point: [f32; 3], normal: [f32; 3]) -> Pick {
    Pick::Face { body: body.into(), face, point, normal }
}

fn sel(point: [f64; 3], body: &str) -> Value {
    json!({"kind": "face", "by": "nearest", "point": point, "body": body})
}

// A face slanted off every axis, its unit normal (0.6, 0, 0.8), pulled 2.5 mm out.
const N: [f32; 3] = [0.6, 0.0, 0.8];

fn push(face: Value) -> Value {
    json!({"id": "p7", "type": "press-pull", "face": face, "body": "b2", "distance": 2.5, "mode": "auto"})
}

#[test]
fn a_ctrl_click_adds_faces_of_the_same_body_to_the_one_distance() {
    let first = sel([12.4, -3.1, 7.2], "b2");
    let one = with_face(&push(first.clone()), &face("b2", 5, [20.5, 4.25, -1.5], [0.0, -1.0, 0.0])).unwrap();
    let second = sel([20.5, 4.25, -1.5], "b2");
    assert_eq!(one, push(json!([first, second])));
    let many = with_face(&one, &face("b2", 9, [-6.0, 8.5, 3.75], [-0.8, 0.0, 0.6])).unwrap();
    assert_eq!(many, push(json!([first, second, sel([-6.0, 8.5, 3.75], "b2")])));
}

#[test]
fn a_face_on_another_body_or_one_already_pushed_is_not_added() {
    let f = push(sel([12.4, -3.1, 7.2], "b2"));
    assert_eq!(with_face(&f, &face("b3", 5, [20.5, 4.25, -1.5], [0.0, -1.0, 0.0])), None);
    assert_eq!(with_face(&f, &Pick::Body { body: "b2".into() }), None);
    // The stored face stands 2.5 mm along its normal in the preview, here clicked 4 mm across it.
    let moved = [12.4 + 1.5 + 3.2, -3.1 + 2.0, 7.2 + 2.0 - 2.4];
    assert_eq!(with_face(&f, &face("b2", 1, moved, N)), None);
    // Just off that plane is another face, as is the stored face's plane where it began.
    let beside = [moved[0] + 0.6 * 0.002, moved[1], moved[2] + 0.8 * 0.002];
    assert!(with_face(&f, &face("b2", 1, beside, N)).is_some());
    assert!(with_face(&f, &face("b2", 4, [12.4 + 3.2, -1.1, 7.2 - 2.4], N)).is_some());
}

#[test]
fn at_depth_zero_a_click_on_the_stored_face_is_not_added_twice() {
    let mut f = push(sel([12.4, -3.1, 7.2], "b2"));
    f["distance"] = json!(0.0);
    assert_eq!(with_face(&f, &face("b2", 1, [12.4 + 3.2, -1.1, 7.2 - 2.4], N)), None);
}

// As pressPullTool.ts addFace and dropRound: the shaft's radial resize becomes one push along each face's normal.
#[test]
fn a_ctrl_click_while_a_round_face_is_pushed_adds_the_face() {
    let shaft = sel([7.25, 3.5, 4.0], "b3");
    let f = json!({"id": "pp2", "type": "press-pull", "face": shaft, "body": "b3", "distance": -0.75, "mode": "auto"});
    assert!(super::super::radial_drag::eligible(&f).is_some());
    let cap = face("b3", 4, [6.5, 4.25, 10.0], [0.0, 0.0, 1.0]);
    let mut two = f.clone();
    two["face"] = json!([shaft, sel([6.5, 4.25, 10.0], "b3")]);
    assert_eq!(ctrl_push(&f, Some(&cap)), Some(Some(two.clone())));
    assert_eq!(super::super::radial_drag::eligible(&two), None);
    let third = face("b3", 9, [-2.5, 8.75, 1.5], [-0.6, 0.0, -0.8]);
    let mut three = two.clone();
    three["face"].as_array_mut().unwrap().push(sel([-2.5, 8.75, 1.5], "b3"));
    assert_eq!(ctrl_push(&two, Some(&third)), Some(Some(three)));
}

#[test]
fn a_ctrl_click_is_taken_by_any_press_pull_and_adds_only_a_face_of_its_body() {
    let f = push(sel([12.4, -3.1, 7.2], "b2"));
    assert_eq!(ctrl_push(&f, None), Some(None));
    assert_eq!(ctrl_push(&f, Some(&face("b5", 3, [20.5, 4.25, -1.5], [0.0, -1.0, 0.0]))), Some(None));
    let mut extrude = f.clone();
    extrude["type"] = json!("extrude");
    assert_eq!(ctrl_push(&extrude, Some(&face("b2", 5, [20.5, 4.25, -1.5], [0.0, -1.0, 0.0]))), None);
}
