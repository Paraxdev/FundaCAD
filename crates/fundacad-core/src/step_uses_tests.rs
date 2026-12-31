use serde_json::{json, Map, Value};

use super::{affected, dependents, uses};

fn doc(features: Value, bodies: Value) -> Map<String, Value> {
    json!({"features": features, "bodyIds": bodies}).as_object().unwrap().clone()
}

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

/// What the last of the features uses.
fn last(extra: Value) -> Vec<String> {
    let mut all = json!([
        {"id": "sk", "type": "sketch", "plane": "XY"},
        {"id": "pl", "type": "datumPlane", "plane": "XZ", "offset": 4},
        {"id": "ax", "type": "datumAxis"},
        {"id": "box1", "type": "box", "length": 11},
        {"id": "asm", "type": "import", "name": "gear"},
        {"id": "box2", "type": "box", "length": 6}
    ]);
    let mut f = extra;
    f["id"] = json!("me");
    all.as_array_mut().unwrap().push(f);
    let bodies = json!({"box1:0": "body1", "asm/2": "body2", "asm/3": "body3", "box2:0#": "body4"});
    uses(&doc(all, bodies)).pop().unwrap()
}

#[test]
fn every_kind_of_reference_is_found() {
    let edge = |body: &str| json!({"kind": "edge", "by": "match", "body": body, "fp": {"mid": [3.0, -2.0, 7.5]}});
    let face = |body: &str| json!({"kind": "face", "by": "nearest", "point": [1, 2, 3], "body": body});
    let sketch =
        |source: Value| json!({"type": "sketch", "plane": "XY", "entities": [{"type": "projected", "source": source}]});
    for (what, f, want) in [
        ("a sketch", json!({"type": "extrude", "sketch": "sk", "operation": "new"}), &["sk"][..]),
        ("a sweep's path", json!({"type": "sweep", "profile": "box2", "path": "sk"}), &["sk", "box2"]),
        ("loft sections", json!({"type": "loft", "sections": [{"sketch": "sk", "region": [1, 2, 0]}]}), &["sk"]),
        ("a plane by name", json!({"type": "split", "plane": "pl"}), &["pl"]),
        ("up to a plane", json!({"type": "extrude", "sketch": "sk", "upToPlane": "pl"}), &["sk", "pl"]),
        ("an axis", json!({"type": "patternCircular", "axis": {"datum": "ax"}, "features": ["box1"]}), &["ax", "box1"]),
        (
            "cut targets",
            json!({"type": "extrude", "sketch": "sk", "targets": ["body1", "body4"]}),
            &["sk", "box1", "box2"],
        ),
        ("a part of an import", json!({"type": "move", "bodies": ["body3"]}), &["asm"]),
        ("picked edges", json!({"type": "fillet", "edges": [edge("body1"), edge("body2")]}), &["box1", "asm"]),
        (
            "a mate",
            json!({"type": "joint", "moving": "body1", "to": {"body": "body4", "axis": face("body4")}}),
            &["box1", "box2"],
        ),
        ("a sketch on a face", json!({"type": "sketch", "plane": "XY", "face": face("body1")}), &["box1"]),
        ("a sketch on a plane", json!({"type": "sketch", "plane": "XY", "planeId": "pl"}), &["pl"]),
        ("a projected edge", sketch(json!({"kind": "edge", "body": "body4", "sel": edge("body4")})), &["box2"]),
        ("a projected curve", sketch(json!({"kind": "sketchCurve", "sketch": "sk", "entity": "box1"})), &["sk"]),
    ] {
        assert_eq!(last(f), ids(want), "{what}");
    }
}

#[test]
fn a_word_that_reads_like_a_step_is_no_reference() {
    for f in [
        json!({"type": "emboss", "text": "box1", "font": "sk", "note": "pl"}),
        json!({"type": "extrude", "curves": ["box1"], "hiddenBodies": ["body1"], "side": "sk"}),
        json!({"type": "sketch", "plane": "XY", "entities": [{"id": "box1", "type": "line"}],
            "constraints": [{"type": "horizontal", "line": "box1"}]}),
        json!({"type": "mechanism", "drive": "sk", "joints": [{"id": "sk"}]}),
    ] {
        assert_eq!(last(f.clone()), Vec::<String>::new(), "{f}");
    }
}

#[test]
fn a_loss_goes_down_the_whole_chain_and_no_further() {
    let d = doc(
        json!([
            {"id": "a", "type": "sketch", "plane": "XY"},
            {"id": "b", "type": "extrude", "sketch": "a"},
            {"id": "c", "type": "box"},
            {"id": "d", "type": "fillet", "edges": [{"kind": "edge", "by": "all", "body": "body1"}]},
            {"id": "e", "type": "patternLinear", "features": ["d"]},
            {"id": "f", "type": "move", "bodies": ["body2"]}
        ]),
        json!({"b:0": "body1", "c:0": "body2"}),
    );
    assert_eq!(dependents(&d, &ids(&["a"])), ids(&["b"]));
    assert_eq!(affected(&d, &ids(&["a"])), ids(&["b", "d", "e"]));
    assert_eq!(affected(&d, &ids(&["a", "b", "d"])), ids(&["e"]), "what goes too is not named");
    assert_eq!(affected(&d, &ids(&["f", "e"])), Vec::<String>::new());
    assert_eq!(affected(&d, &[]), Vec::<String>::new());

    let backward = json!([{"id": "z", "type": "patternLinear", "features": ["y"]},
        {"id": "y", "type": "patternLinear", "features": ["x"]}, {"id": "x", "type": "box"}]);
    assert_eq!(affected(&doc(backward, json!({})), &ids(&["x"])), ids(&["z", "y"]), "whatever the order");
}

#[test]
fn a_long_chain_is_read_once() {
    let step = |i: usize| match i {
        0 => json!({"id": "f0", "type": "box"}),
        i => json!({"id": format!("f{i}"), "type": "patternLinear", "features": [format!("f{}", i - 1)]}),
    };
    let d = doc((0..3000).map(step).collect(), json!({}));
    let began = std::time::Instant::now();
    assert_eq!(affected(&d, &ids(&["f0"])).len(), 2999);
    assert!(began.elapsed().as_secs() < 5, "{:?}", began.elapsed());
}
