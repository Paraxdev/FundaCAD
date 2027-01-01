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
fn a_second_document_keeps_nothing_of_the_first_ones_track() {
    let built = [plate(false, "a")];
    let mut follower = Follower::default();
    follower.follow(&mut doc_with(json!({"body1#0": "red"})), &[], &built, None, false);
    let follow = FaceFollow { follower, opened: 1, ..Default::default() };
    let second = doc_with(json!({"body1#0": "blue"}));
    let worn = follow.worn(Some(&second), &built, 2);
    assert_eq!(worn.get("body1"), Some(&vec![(0, "blue".to_string())]));
    assert!(follow.worn(None, &built, 2).is_empty());
}

#[test]
fn the_drawn_faces_follow_the_track_of_this_document() {
    let mut doc = doc_with(json!({"body1#0": "red"}));
    let mut follower = Follower::default();
    follower.follow(&mut doc, &[], &[plate(false, "a")], None, false);
    let follow = FaceFollow { follower, opened: 3, builds: 2, ..Default::default() };
    let worn = follow.worn(Some(&doc), &[plate(true, "b")], 3);
    assert_eq!(worn.get("body1"), Some(&vec![(1, "red".to_string())]));
}
