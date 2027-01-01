use super::*;
use serde_json::json;

/// Two unit squares side by side in z = 0, face 0 the left one, or the right one when `swapped`.
fn plate(swapped: bool, etag: &str) -> Arc<Body> {
    let (a, b) = if swapped { (1.0, 0.0) } else { (0.0, 1.0) };
    let mut positions = vec![];
    for x in [a, b] {
        positions.extend_from_slice(&[x, 0.0, 0.0, x + 1.0, 0.0, 0.0, x + 1.0, 1.0, 0.0, x, 1.0, 0.0]);
    }
    let mut fields = Map::new();
    fields.insert("faceCount".into(), json!(2));
    Arc::new(Body {
        id: "body1".into(),
        etag: etag.into(),
        positions,
        indices: vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7],
        face_ids: vec![0, 0, 1, 1],
        fields,
        ..Default::default()
    })
}

fn doc_with(materials: Value) -> Doc {
    let mut d = Doc::new();
    d.insert(FACE_KEY.into(), materials);
    d
}

#[test]
fn write_puts_the_saved_form_and_drops_empty_keys() {
    let built = [plate(false, "a")];
    let mut doc = doc_with(json!({"body1#0": "red"}));
    let f = followed(&doc, &built, None).expect("face keys");
    write(&mut doc, &f);
    assert!(doc[PRINTS_KEY]["body1#0"].is_object(), "{doc:?}");
    let moved = [plate(true, "b")];
    let next = followed(&doc, &moved, Some(&f.track)).expect("face keys");
    assert_eq!(next.materials, json!({"body1#1": "red"}).as_object().unwrap().clone());
    write(&mut doc, &next);
    assert_eq!(doc[FACE_KEY], json!({"body1#1": "red"}));
    let empty = followed(&doc_with(json!({})), &moved, None).expect("an empty map");
    write(&mut doc, &empty);
    assert!(!doc.contains_key(FACE_KEY) && !doc.contains_key(PRINTS_KEY));
}

#[test]
fn a_second_document_keeps_nothing_of_the_first_ones_track() {
    let built = [plate(false, "a")];
    let first = doc_with(json!({"body1#0": "red"}));
    let f = followed(&first, &built, None).expect("face keys");
    let follow = FaceFollow { track: Some(f.track), opened: 1, ..Default::default() };
    let second = doc_with(json!({"body1#0": "blue"}));
    let worn = follow.worn(Some(&second), &built, 2);
    assert_eq!(worn.get("body1"), Some(&vec![(0, "blue".to_string())]));
    assert!(follow.worn(None, &built, 2).is_empty());
}

#[test]
fn the_drawn_faces_follow_the_track_of_this_document() {
    let mut doc = doc_with(json!({"body1#0": "red"}));
    let f = followed(&doc, &[plate(false, "a")], None).expect("face keys");
    write(&mut doc, &f);
    let follow = FaceFollow { track: Some(f.track), opened: 3, builds: 2, ..Default::default() };
    let worn = follow.worn(Some(&doc), &[plate(true, "b")], 3);
    assert_eq!(worn.get("body1"), Some(&vec![(1, "red".to_string())]));
}

#[test]
fn a_part_takes_the_look_of_the_body_it_came_out_of_only_when_it_is_new() {
    let parts = [("body2", "body1"), ("body3", "body2"), ("body4", "body1")].map(|(a, b)| (a.to_owned(), b.to_owned()));
    let mut doc = Doc::new();
    doc.insert(ASSIGN_KEY.into(), json!({"body1": "oak"}));
    doc.insert(COLORS_KEY.into(), json!({"body1": "#ff0000", "body3": "#0000ff"}));
    dress_parts(&mut doc, &parts, &HashSet::from(["body1".into(), "body4".into()]));
    assert_eq!(doc[ASSIGN_KEY], json!({"body1": "oak", "body2": "oak", "body3": "oak"}));
    assert_eq!(doc[COLORS_KEY], json!({"body1": "#ff0000", "body2": "#ff0000", "body3": "#0000ff"}));
}
