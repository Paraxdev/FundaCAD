use serde_json::json;

use super::*;
use crate::tools::{started, tool};

fn doc(sketches: &[&str]) -> Doc {
    let mut list = vec![json!({"id": "b1", "type": "box"})];
    list.extend(sketches.iter().map(|id| {
        json!({"id": id, "type": "sketch", "plane": "XZ",
            "entities": [{"type": "line", "id": "l1", "x1": 3, "y1": -2, "x2": 9, "y2": 25}]})
    }));
    json!({ "features": list }).as_object().unwrap().clone()
}

fn from(d: &Doc, picks: Vec<Pick>) -> Value {
    let mut f = started(tool("pattern-path").unwrap(), d, &Selection { picks }).unwrap().1.feature;
    f.as_object_mut().unwrap().remove("id");
    f
}

fn edge(n: u32) -> Pick {
    Pick::Edge { body: "body2".into(), edge: n, mid: [n as f32, 2.5, -4.0], dir: None }
}

#[test]
fn it_follows_what_is_picked_and_repeats_only_picked_bodies() {
    let two = doc(&["s1", "s2"]);
    let bare = json!({"type": "patternPath", "count": 4});
    assert_eq!(from(&two, vec![]), bare, "two lines in view, the path is picked");
    assert!(unset(&bare));
    assert_eq!(from(&doc(&[]), vec![]), bare);
    assert_eq!(from(&doc(&["s1"]), vec![]), json!({"type": "patternPath", "count": 4, "path": "s1"}));

    let body = || Pick::Body { body: "body1".into() };
    let sketch = Pick::Sketch { feature: "s2".into() };
    assert_eq!(
        from(&two, vec![body(), sketch.clone()]),
        json!({"type": "patternPath", "count": 4, "bodies": ["body1"], "path": "s2"})
    );
    let f = from(&doc(&["s1"]), vec![edge(1), body(), edge(2)]);
    assert_eq!((&f["bodies"], f.get("path")), (&json!(["body1"]), None), "the edges' own body is not repeated");
    assert_eq!(f["edges"].as_array().map(Vec::len), Some(2));
    assert!(!unset(&f));
}

#[test]
fn a_path_named_meanwhile_ends_the_pick_and_an_edge_takes_its_place() {
    let mut d = doc(&["s1", "s2"]);
    d["features"].as_array_mut().unwrap().push(json!({"id": "p", "type": "patternPath", "count": 4}));
    let mut run = Run::new(d.clone(), "Path Pattern".into(), "Add".into(), "p".into(), Vec::new());
    run.set_arm(&mut d, Some(ALONG));
    run.settle(&mut d);
    assert_eq!(run.arm, Some(ALONG), "nothing named yet");
    assert!(run.finish(&mut d.clone(), true).is_err(), "a pattern without a path is not kept");

    feature_mut(&mut d, "p").unwrap().insert("path".into(), json!("s1"));
    run.settle(&mut d);
    assert_eq!(run.arm, None);

    run.set_arm(&mut d, Some(ALONG));
    feature_mut(&mut d, "p").unwrap().insert("count".into(), json!(7));
    run.settle(&mut d);
    assert_eq!(run.arm, Some(ALONG), "the count is not a path");
    feature_mut(&mut d, "p").unwrap().insert("path".into(), json!("s2"));
    run.settle(&mut d);
    assert_eq!(run.arm, None, "another path is");

    run.set_arm(&mut d, Some(ALONG));
    run.pick(&mut d, crate::tools::entry(&edge(3)).unwrap(), None).unwrap();
    build::after_pick(&mut d, "p", "edges", &edge(3));
    let f = feature(&d, "p").unwrap();
    assert_eq!((f.get("path"), f["edges"].as_array().map(Vec::len)), (None, Some(1)));
    run.settle(&mut d);
    assert_eq!(run.arm, Some(ALONG), "an edge may be joined by more");
    follow(&mut run, &mut d, "s2").unwrap();
    let f = feature(&d, "p").unwrap();
    assert_eq!((&f["path"], f.get("edges"), run.arm), (&json!("s2"), None, None));
}
