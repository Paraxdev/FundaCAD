use fundacad_protocol::JobResult;
use serde_json::{json, Map, Value};

use crate::builder::NoWatch;
use crate::cache::RebuildCache;
use crate::jobs::rebuild_result_cached;

fn doc(x: Value) -> Value {
    let circle = json!([{"id": "c", "type": "circle", "x": x, "y": 0, "radius": 10}]);
    json!({"parameters": {"away": 1e8}, "features": [
        {"id": "sk", "type": "sketch", "plane": "XY", "entities": circle},
        {"id": "ex", "type": "extrude", "sketch": "sk", "distance": 5, "operation": "new"},
        {"id": "box", "type": "box", "length": 10, "width": 10, "height": 10}
    ]})
}

#[test]
fn a_body_without_faces_fails_the_step_that_made_it() {
    let mut cache = RebuildCache::new(None);
    let mut build = |x: Value, known: &Map<String, Value>| {
        let JobResult::Mesh(m) = rebuild_result_cached(&doc(x), 0.1, known, &NoWatch, &mut cache) else {
            panic!("a mesh result")
        };
        m
    };
    let none = Map::new();
    assert_eq!(build(json!(0), &none).fields.get("featureErrors"), None);
    let far =
        "The body came out with no faces, so there is nothing to show. Move the sketch within 1 km of the origin.";
    let failed = json!([{"feature_id": "ex", "message": far}]);
    let first = build(json!("away"), &none);
    assert_eq!(first.fields["featureErrors"], failed);
    let etags: Map<String, Value> = first
        .bodies
        .iter()
        .map(|b| match b {
            fundacad_protocol::WireBody::Full(b) => {
                (b.fields["id"].as_str().unwrap().to_owned(), b.fields["etag"].clone())
            }
            other => panic!("a full body, got {other:?}"),
        })
        .collect();
    let again = build(json!("away"), &etags);
    assert_eq!(again.fields["featureErrors"], failed, "also for a body the window already holds");
}
