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

fn at3(v: &Value) -> [f64; 3] {
    [0, 1, 2].map(|i| v[i].as_f64().unwrap_or(f64::NAN))
}

fn told(r: &Rebuild, id: &str, code: &str) -> bool {
    r.diagnostics.iter().any(|d| d["feature_id"] == id && d["code"] == code)
}

fn on_top_of(body: &str, point: [f64; 3]) -> Value {
    json!({"id": "s", "type": "sketch",
        "plane": {"origin": [0, 0, point[2]], "normal": [0, 0, 1], "xdir": [1, 0, 0]},
        "face": {"kind": "face", "by": "nearest", "point": point, "body": body},
        "entities": [{"type": "circle", "id": "c", "x": point[0], "y": point[1], "radius": 2}]})
}

fn sketch_z(r: &Rebuild) -> f64 {
    r.sketch_planes.get("s").map_or(f64::NAN, |p| at3(&p["origin"])[2])
}

#[test]
fn a_sketch_on_a_face_follows_its_own_body_past_a_neighbour_that_stayed() {
    let doc = |h: f64| {
        [
            cube("a", [20.0, 20.0, h]),
            cube("b", [20.0, 20.0, 30.0]),
            moved("m", "body2", [21.0, 0.0, 0.0]),
            on_top_of("body1", [5.0, 0.0, 15.0]),
        ]
    };
    assert_eq!(sketch_z(&built(&json!({}), &doc(30.0))), 15.0);
    assert_eq!(sketch_z(&built(&json!({}), &doc(10.0))), 5.0);
}

#[test]
fn a_sketch_whose_body_is_gone_stays_and_says_so() {
    let doc = [
        cube("b", [20.0, 20.0, 40.0]),
        moved("m", "body1", [100.0, 0.0, 0.0]),
        cube("a", [20.0, 20.0, 20.0]),
        on_top_of("body2", [5.0, 0.0, 10.0]),
    ];
    let first = built(&json!({}), &doc);
    assert_eq!(sketch_z(&first), 10.0);
    let map = serde_json::to_value(&first.body_ids).unwrap();
    let r = built(&map, &[doc[0].clone(), doc[1].clone(), doc[3].clone()]);
    assert!(sketch_z(&r).is_nan() && told(&r, "s", "referenceNotFound"), "{:?} {:?}", r.sketch_planes, r.diagnostics);
}

#[test]
fn a_removed_body_does_not_hand_its_sketch_to_a_coincident_face() {
    let r = built(
        &json!({}),
        &[
            cube("a", [20.0; 3]),
            cube("b", [20.0; 3]),
            json!({"id":"gone", "type":"removeBody", "bodies":["body2"]}),
            on_top_of("body2", [5.0, 0.0, 10.0]),
        ],
    );
    assert!(told(&r, "s", "referenceNotFound"), "{:?}", r.diagnostics);
}

#[test]
fn a_sketch_follows_its_face_into_the_body_or_part_that_took_it() {
    let cut =
        json!({"id": "cut", "type": "split", "plane": "YZ", "keep": "both", "groupSides": true, "bodies": ["body1"]});
    for x in [-5.0, 5.0] {
        let r = built(&json!({}), &[cube("a", [20.0, 20.0, 10.0]), cut.clone(), on_top_of("body1", [x, 0.0, 15.0])]);
        assert_eq!(sketch_z(&r), 5.0, "{x}");
    }
    let join = json!({"id": "j", "type": "boolean", "operation": "union", "target": "body1", "tools": ["body2"]});
    let r = built(
        &json!({}),
        &[
            cube("a", [20.0, 20.0, 10.0]),
            cube("b", [20.0, 20.0, 10.0]),
            moved("m", "body2", [20.0, 0.0, 0.0]),
            join,
            on_top_of("body2", [20.0, 0.0, 15.0]),
        ],
    );
    assert_eq!(sketch_z(&r), 5.0);
}
