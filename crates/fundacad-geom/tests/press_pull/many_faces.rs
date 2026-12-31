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
