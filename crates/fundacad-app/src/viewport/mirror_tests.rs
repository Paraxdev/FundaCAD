use serde_json::{json, Value};

use super::{enter_step, plane_label, plane_name, plane_set, plane_value, Step};
use crate::tools::Doc;

fn doc(features: Value) -> Doc {
    json!({"features": features}).as_object().cloned().unwrap()
}

#[test]
fn enter_moves_to_the_empty_list_then_applies() {
    assert_eq!(enter_step(0, false), Step::Objects);
    assert_eq!(enter_step(0, true), Step::Objects);
    assert_eq!(enter_step(2, false), Step::Plane);
    assert_eq!(enter_step(1, true), Step::Apply);
}

#[test]
fn the_starters_xy_is_no_plane_until_one_is_picked() {
    let bare = json!({"type": "mirror", "plane": "XY"});
    assert!(!plane_set(&bare, &[]));
    assert!(!plane_set(&bare, &["bodies"]));
    assert!(plane_set(&bare, &["plane"]));
    assert!(plane_set(&json!({"type": "mirror", "plane": {"name": "YZ"}}), &[]));
    assert!(plane_set(&json!({"type": "mirror", "plane": "f4"}), &[]));
    assert_eq!(plane_name(&json!({"plane": {"name": "f4"}})), Some("f4"));
    assert_eq!(plane_name(&json!({})), None);
}

#[test]
fn a_plane_button_names_its_plane_once_bodies_are_listed() {
    assert_eq!(plane_value(&json!({"type": "mirror"}), "XZ"), json!("XZ"));
    assert_eq!(plane_value(&json!({"type": "mirror", "bodies": []}), "XZ"), json!("XZ"));
    assert_eq!(plane_value(&json!({"type": "mirror", "bodies": ["f1"]}), "XZ"), json!({"name": "XZ"}));
}

#[test]
fn a_plane_reads_as_fundacad_1_labels_it() {
    let d = doc(json!([
        {"id": "f1", "type": "box"},
        {"id": "f2", "type": "datumPlane", "name": "Mirror plane", "face": {"kind": "face"}, "offset": 0},
    ]));
    assert_eq!(plane_label(&d, "YZ"), "YZ plane");
    assert_eq!(plane_label(&d, "f2"), "Flat face");
    assert_eq!(plane_label(&d, "f9"), "f9");
}
