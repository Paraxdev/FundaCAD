//! A reference that names a body means that body, whatever its neighbours look like.

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::kernel;
use fundacad_isolated_test::isolated_test as test;
use serde_json::{json, Value};

fn built(ids: &Value, features: &[Value]) -> Rebuild {
    let raw = json!({"version": 10, "parameters": {}, "bodyIds": ids, "features": features});
    let doc: CadDocument = serde_json::from_value(raw.clone()).expect("a document");
    let r = builder::rebuild(&doc, &raw, &NoWatch).expect("not cancelled");
    assert!(r.errors.is_empty(), "{:?}", r.errors.iter().map(|e| &e.message).collect::<Vec<_>>());
    r
}

fn cube(id: &str, size: [f64; 3]) -> Value {
    json!({"id": id, "type": "box", "length": size[0], "width": size[1], "height": size[2], "operation": "new"})
}

fn moved(id: &str, body: &str, by: [f64; 3]) -> Value {
    json!({"id": id, "type": "move", "bodies": [body], "dx": by[0], "dy": by[1], "dz": by[2]})
}

fn centre(r: &Rebuild, body: &str) -> [f64; 3] {
    let b = r.bodies.iter().find(|b| b.id == body).unwrap_or_else(|| panic!("no {body}"));
    kernel::center_of_mass(&b.shape).expect("a solid").into()
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6)
}

#[test]
fn split_and_duplicate_keep_each_part_with_its_source_after_reordering_or_suppression() {
    let cut = |bodies: Value| json!({"id": "s", "type": "split", "plane": "XY", "keep": "both", "groupSides": true, "bodies": bodies});
    let copy = |bodies: Value| json!({"id": "s", "type": "duplicate", "bodies": bodies, "dz": 50});
    let steps = [cube("a", [20.0; 3]), cube("b", [20.0; 3]), moved("m", "body2", [100.0, 0.0, 0.0])];
    let makers: [&dyn Fn(Value) -> Value; 2] = [&cut, &copy];
    for make in makers {
        let with = |bodies: Value| [&steps[..], &[make(bodies)]].concat();
        let old = json!({"a:0":"body1", "b:0":"body2", "s:0":"body3", "s:1":"body4"});
        let first = built(&old, &with(json!(["body1", "body2"])));
        let map = serde_json::to_value(&first.body_ids).unwrap();
        let (one, two) = (centre(&first, "body3"), centre(&first, "body4"));
        assert!(one[0].abs() < 1.0 && two[0] > 99.0, "{one:?} {two:?}");

        let turned = built(&map, &with(json!(["body2", "body1"])));
        assert!(near(centre(&turned, "body3"), one) && near(centre(&turned, "body4"), two), "the other order");

        let mut removed = with(json!(["body2", "body1"]));
        removed.push(json!({"id":"after", "type":"removeBody", "bodies":["body3"]}));
        let after = built(&map, &removed);
        assert!(near(centre(&after, "body4"), two));

        let mut suppressed = with(json!(["body1", "body2"]));
        suppressed.push(moved("after", "body3", [0.0, 60.0, 0.0]));
        let without = built(&map, &suppressed[1..]);
        assert!(near(centre(&without, "body4"), two), "the first box suppressed");
        assert!(without.bodies.iter().all(|b| b.id != "body3"), "nothing stands in for the missing half");
    }
}
