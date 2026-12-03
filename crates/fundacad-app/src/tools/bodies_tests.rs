use super::bodies;
use crate::selection::{Pick, Selection};

fn face(id: &str, face: u32) -> Pick {
    Pick::Face { body: id.into(), face, point: [3.5, -8.0, 12.25], normal: [0.0, -0.6, 0.8] }
}

fn body(id: &str) -> Pick {
    Pick::Body { body: id.into() }
}

fn of(picks: Vec<Pick>) -> Vec<String> {
    bodies(&Selection { picks })
}

#[test]
fn no_picks_name_no_body() {
    assert_eq!(of(vec![]), Vec::<String>::new());
    assert_eq!(of(vec![Pick::Plane { id: "XZ".into() }]), Vec::<String>::new());
}

#[test]
fn one_pick_names_its_body() {
    assert_eq!(of(vec![face("b4", 2)]), vec!["b4"]);
}

#[test]
fn faces_and_the_body_itself_name_it_once_in_first_pick_order() {
    let picks = vec![face("b7", 3), body("b2"), face("b7", 1), body("b7"), face("b2", 5), body("b11")];
    assert_eq!(of(picks), vec!["b7", "b2", "b11"]);
}
