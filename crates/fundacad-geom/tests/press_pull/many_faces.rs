//! A press-pull of several faces works them one by one, on a body that may merge into another on the way, and
//! a face that fails takes the whole step back.

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::kernel::{self, Kind};
use fundacad_isolated_test::isolated_test as test;
use serde_json::{json, Value};

fn build(features: Value) -> Rebuild {
    let raw = json!({"parameters": {}, "features": features});
    let doc: CadDocument = serde_json::from_value(raw.clone()).expect("a document");
    builder::rebuild(&doc, &raw, &NoWatch).expect("not cancelled")
}

fn near(body: &str, point: [f64; 3]) -> Value {
    json!({"kind": "face", "by": "nearest", "point": point, "body": body})
}

fn cubes(press: Value) -> Value {
    json!([
        {"id": "a", "type": "box", "length": 10, "width": 10, "height": 10},
        {"id": "b", "type": "box", "length": 10, "width": 10, "height": 10, "operation": "new"},
        {"id": "place", "type": "move", "bodies": ["body2"], "dx": 15},
        press,
    ])
}

/// The first face reaches the other cube 5 mm away and merges into it, the second is the one top the two then share.
#[test]
fn a_join_goes_on_after_its_first_face_merged_two_bodies() {
    let r = build(cubes(json!({"id": "pp", "type": "press-pull", "body": "body2", "distance": 7, "mode": "join",
        "face": [near("body2", [10.0, 0.0, 0.0]), near("body2", [15.0, 0.0, 5.0])]})));
    assert!(r.errors.is_empty(), "{:?}", r.errors.iter().map(|e| &e.message).collect::<Vec<_>>());
    assert_eq!(r.bodies.len(), 1);
    let s = &r.bodies[0].shape;
    assert_eq!(kernel::count(s, Kind::Solid), 1);
    let got = kernel::volume_precise(s).abs();
    assert!((got - 2500.0 - 25.0 * 10.0 * 7.0).abs() < 1e-3, "{got}");
    assert!((kernel::bbox(s).unwrap()[5] - 12.0).abs() < 1e-3);
}

/// The top could rise by 5, the 3 mm hole cannot shrink by 5.
#[test]
fn a_face_that_fails_takes_the_faces_before_it_back() {
    let r = build(json!([
        {"id": "b", "type": "box", "length": 20, "width": 20, "height": 20},
        {"id": "h", "type": "hole", "diameter": 6, "extent": "through", "face": near("body1", [0.0, 0.0, 10.0]),
         "points": [[0, 0, 10]]},
        {"id": "pp", "type": "press-pull", "body": "body1", "distance": 5,
         "face": [near("body1", [8.0, 8.0, 10.0]), near("body1", [3.0, 0.0, 0.0])]},
    ]));
    assert_eq!(r.errors.len(), 1, "{:?}", r.errors.iter().map(|e| &e.message).collect::<Vec<_>>());
    assert_eq!(r.errors[0].feature_id.as_deref(), Some("pp"));
    let s = &r.bodies[0].shape;
    let (got, want) = (kernel::volume_precise(s).abs(), 8000.0 - std::f64::consts::PI * 9.0 * 20.0);
    assert!((got - want).abs() < 1e-3, "{got}, not {want}");
    assert!((kernel::bbox(s).unwrap()[5] - 10.0).abs() < 1e-3);
}
