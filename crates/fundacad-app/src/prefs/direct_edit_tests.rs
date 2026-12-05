use serde_json::json;

use super::*;

#[test]
fn face_drag_is_off_and_edge_drag_on_by_default() {
    assert_eq!(DirectEdit::default(), DirectEdit { face_drag: false, edge_drag: true });
    assert_eq!(DirectEdit::parse(None), DirectEdit::default());
    assert!(!face_drag());
    assert!(edge_drag());
}

#[test]
fn stored_flags_read_one_by_one_and_garbage_keeps_the_default() {
    let d = DirectEdit::parse(Some(&json!({"faceDrag": true, "edgeDrag": false})));
    assert_eq!(d, DirectEdit { face_drag: true, edge_drag: false });
    let d = DirectEdit::parse(Some(&json!({"faceDrag": "yes", "edgeDrag": 0})));
    assert_eq!(d, DirectEdit::default());
    assert_eq!(DirectEdit::parse(Some(&json!("nope"))), DirectEdit::default());
}

#[test]
fn writing_keeps_other_fields_and_reads_back() {
    let d = DirectEdit { face_drag: true, edge_drag: false };
    let v = d.merged(Some(json!({"other": 1})));
    assert_eq!(v, json!({"other": 1, "faceDrag": true, "edgeDrag": false}));
    assert_eq!(DirectEdit::parse(Some(&v)), d);
}

#[test]
fn the_view_follows_what_is_put() {
    DirectEdit { face_drag: true, edge_drag: false }.put();
    assert!(face_drag() && !edge_drag());
    DirectEdit::default().put();
    assert!(!face_drag() && edge_drag());
}
