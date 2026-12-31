use serde_json::{json, Value};

use super::*;

fn lost_at(at: [f64; 3], edge: bool) -> Lost {
    Lost { feature: "f3".into(), at, edge }
}

fn doc(step: Value) -> tools::Doc {
    json!({"features": [{"id": "f1", "type": "box"}, step]}).as_object().unwrap().clone()
}

#[test]
fn only_a_reference_the_build_could_not_place_is_offered() {
    let result = json!({"diagnostics": [
        {"feature_id": "f3", "kind": "edge", "code": "ambiguousReference", "at": [7.25, -4.0, 13.5]},
        {"feature_id": "s1", "kind": "face", "code": "referenceNotFound", "at": [1.0, 2.0, 3.0]},
        {"feature_id": "h1", "kind": "face", "resolved": 0, "at": [4.0, 2.0, -3.0]},
        {"feature_id": "h2", "kind": "face", "resolved": 1, "at": [4.0, 2.0, -3.0]},
        {"feature_id": "s2", "kind": "face", "code": "planeTilted", "at": [1.0, 2.0, 3.0]},
        {"feature_id": "f4", "kind": "face", "code": "referenceNotFound"},
        {"feature_id": "f5", "kind": "face", "code": "blendOverrun", "at": [1.0, 2.0, 3.0]},
    ]});
    let found = lost(result.as_object().unwrap());
    assert_eq!(
        found,
        [
            lost_at([7.25, -4.0, 13.5], true),
            Lost { feature: "s1".into(), at: [1.0, 2.0, 3.0], edge: false },
            Lost { feature: "h1".into(), at: [4.0, 2.0, -3.0], edge: false },
        ]
    );
}

#[test]
fn the_selector_is_found_by_its_point_however_deep_it_sits() {
    let at = [7.25, -4.0, 13.5];
    let near = json!([7.250_000_4, -4.0, 13.5]);
    let edge = json!({"kind": "edge", "by": "match", "body": "body1", "fp": {"mid": near}});
    let face = json!({"kind": "face", "by": "tracked", "body": "body1", "point": near, "normal": [0, 0, 1]});
    let plane = doc(json!({"id": "f3", "type": "datumPlane",
        "through": {"kind": "points", "points": [{"edge": edge, "end": "start"}, {"edge": 3}]}}));
    assert!(held(&plane, &lost_at(at, true)));
    assert!(!held(&plane, &lost_at(at, false)), "an edge is no face");
    assert!(!held(&plane, &lost_at([7.26, -4.0, 13.5], true)));
    assert!(held(&doc(json!({"id": "f3", "type": "hole", "face": face})), &lost_at(at, false)));
    assert!(!held(&doc(json!({"id": "f9", "type": "hole", "face": face})), &lost_at(at, false)));
}

#[test]
fn a_tracked_face_stays_tracked_on_a_flat_face_only() {
    let pick = Pick::Face { body: "body2".into(), face: 4, point: [3.0, -8.5, 21.25], normal: [0.0, -0.6, 0.8] };
    let tracked = json!({"kind": "face", "by": "tracked", "point": [0, 0, 0], "normal": [0, 0, 1]});
    let new = replacement(&tracked, &pick, true).unwrap();
    assert_eq!((&new["by"], &new["body"]), (&json!("tracked"), &json!("body2")));
    assert!((new["normal"][2].as_f64().unwrap() - 0.8).abs() < 1e-6);
    let near = json!({"kind": "face", "by": "nearest", "point": [0, 0, 0]});
    for (old, flat) in [(&tracked, false), (&near, true)] {
        assert_eq!(replacement(old, &pick, flat), pick.selector());
    }
}
