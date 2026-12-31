use serde_json::json;

use super::*;
use crate::tools::{started, tool};

fn doc(split: Value) -> Doc {
    json!({"features": [{"id": "f1", "type": "box"}, split]}).as_object().unwrap().clone()
}

fn run(before: Doc) -> Run {
    Run::new(before, String::new(), String::new(), "f2".into(), Vec::new())
}

#[test]
fn each_pick_is_stored_by_what_it_is_and_an_edge_is_none() {
    let face = Pick::Face { body: "body2".into(), face: 3, point: [4.0, -2.5, 7.0], normal: [0.0, 0.6, 0.8] };
    let stored = entry(&face).unwrap();
    assert_eq!((&stored["face"]["body"], kind(&stored)), (&json!("body2"), Some(PickKind::Face)));
    assert_eq!(entry(&Pick::Body { body: "body2".into() }), Some(json!({"body": "body2"})));
    for (pick, stored) in [
        (Pick::Plane { id: "f7".into() }, json!({"plane": "f7"})),
        (Pick::Sketch { feature: "s1".into() }, json!({"sketch": "s1"})),
    ] {
        assert_eq!(entry(&pick), Some(stored.clone()));
        assert_eq!(drawn(&stored), Some(pick));
    }
    assert_eq!(entry(&Pick::Edge { body: "body1".into(), edge: 0, mid: [0.0; 3], dir: None }), None);
}

#[test]
fn the_first_cutter_replaces_the_plane_a_new_split_starts_on() {
    let split = json!({"id": "f2", "type": "split", "plane": "XY", "keep": "both", "cutters": [{"sketch": "s1"}]});
    let mut before = doc(split.clone());
    before["features"].as_array_mut().unwrap().pop();
    let held = |r: &Run, f: Value| {
        let mut d = doc(f);
        first_picked(r, &mut d);
        d["features"][1].get("plane").cloned()
    };
    assert_eq!(held(&run(before.clone()), split.clone()), None);
    let mut picked = run(before.clone());
    picked.picked.push("plane");
    assert_eq!(held(&picked, split.clone()), Some(json!("XY")), "the user clicked it");
    assert_eq!(held(&run(doc(split.clone())), split.clone()), Some(json!("XY")), "an opened step keeps its plane");
    let mut two = split;
    two["cutters"] = json!([{"sketch": "s1"}, {"plane": "f7"}]);
    assert_eq!(held(&run(before), two), Some(json!("XY")), "set again after the first one");
}

#[test]
fn a_sketch_picked_first_cuts_along_its_lines() {
    let d = doc(json!({"id": "s1", "type": "sketch", "entities": []}));
    let picks = vec![Pick::Body { body: "body1".into() }, Pick::Sketch { feature: "s1".into() }];
    let sel = crate::selection::Selection { picks };
    let f = started(tool("split").unwrap(), &d, &sel).unwrap().1.feature;
    assert_eq!((f.get("plane"), &f["cutters"], &f["bodies"]), (None, &json!([{"sketch": "s1"}]), &json!(["body1"])));
    assert_eq!(crate::tools::offer("split", &sel), None);
}
