//! What the document's body id map keeps when a build answers late and when an older document is put back.

use fundacad_core::body_ids::{learn, maker, same_but_map, settle_edit};
use serde_json::{json, Map, Value};

fn doc(features: Value, ids: Value) -> Map<String, Value> {
    json!({"features": features, "bodyIds": ids}).as_object().unwrap().clone()
}

fn solid(id: &str) -> Value {
    json!({"id": id, "type": "box"})
}

fn join(id: &str, target: &str) -> Value {
    json!({"id": id, "type": "extrude", "operation": "join", "targets": [target]})
}

#[test]
fn a_late_build_adds_the_records_of_the_steps_still_there() {
    let sent = [solid("f1"), solid("f2"), join("f3", "body1")];
    let known = json!({"f1:0": "body1", "f2:0": "body2", "f3:0": "body1", "imp/n4": "body7"});
    let mut d = doc(json!([solid("f2"), join("f3", "body2"), solid("f4")]), json!({}));
    learn(&mut d, known.as_object().unwrap(), &sent);
    assert_eq!(d["bodyIds"], json!({"f2:0": "body2"}));

    let mut parts = doc(json!([{"id": "imp", "type": "import"}]), json!({}));
    learn(&mut parts, known.as_object().unwrap(), &[json!({"id": "imp", "type": "import"})]);
    assert_eq!(parts["bodyIds"], json!({"imp/n4": "body7"}));
    assert_eq!(maker("imp/n4:2"), Some("imp"));
}

#[test]
fn an_older_document_put_back_takes_what_was_learned_since() {
    let now =
        doc(json!([solid("f1"), solid("f2"), solid("f3")]), json!({"f1:0": "body1", "f2:0": "body2", "f3:0": "body3"}));
    let mut back = doc(json!([solid("f1"), solid("f2")]), json!({}));
    settle_edit(&now, &mut back);
    assert_eq!(back["bodyIds"], json!({"f1:0": "body1", "f2:0": "body2"}));

    let mut deleted = now.clone();
    deleted.insert("features".into(), json!([solid("f2"), solid("f3")]));
    settle_edit(&now, &mut deleted);
    assert_eq!(deleted["bodyIds"], now["bodyIds"]);
}

#[test]
fn a_step_that_joins_other_bodies_now_loses_its_record() {
    let now = doc(json!([solid("f1"), solid("f2")]), json!({"f1:0": "body1", "f2:0": "body2"}));
    let mut joined = now.clone();
    joined.insert("features".into(), json!([solid("f1"), join("f2", "body1")]));
    settle_edit(&now, &mut joined);
    assert_eq!(joined["bodyIds"], json!({"f1:0": "body1"}));

    let mut back = now.clone();
    settle_edit(&joined, &mut back);
    assert_eq!(back, now);
}

#[test]
fn the_map_alone_is_no_difference() {
    let a = doc(json!([solid("f1")]), json!({}));
    let mut b = a.clone();
    b.insert("bodyIds".into(), json!({"f1:0": "body1"}));
    assert!(same_but_map(&a, &b));
    b.remove("bodyIds");
    assert!(same_but_map(&a, &b));
    b.insert("rollback".into(), json!(0));
    assert!(!same_but_map(&a, &b));
}

#[test]
fn a_document_numbered_by_place_takes_no_record_of_the_one_it_replaces() {
    let now = doc(json!([solid("f1"), solid("f2")]), json!({"f1:0": "body1", "f2:0": "body4"}));
    let old = doc(json!([solid("f1"), solid("f2")]), Value::Null);
    let mut back = old.clone();
    settle_edit(&now, &mut back);
    assert_eq!(back, old);
}

#[test]
fn a_document_without_a_map_takes_none_from_a_build_that_was_rolled_back() {
    let all = json!([solid("plate"), join("rib", "body1"), solid("peg")]);
    let mut d = json!({"features": all, "bodyIds": null, "rollback": 1}).as_object().unwrap().clone();
    let known = json!({"plate:0": "body1"});
    learn(&mut d, known.as_object().unwrap(), &[solid("plate")]);
    assert_eq!(d["bodyIds"], Value::Null);

    d.remove("rollback");
    d.insert("suppressed".into(), json!(["peg"]));
    let known = json!({"plate:0": "body1", "rib:0": "body2"});
    learn(&mut d, known.as_object().unwrap(), &[solid("plate"), join("rib", "body1")]);
    assert_eq!(d["bodyIds"], Value::Null);

    d.remove("suppressed");
    let known = json!({"plate:0": "body1", "rib:0": "body2", "peg:0": "body3"});
    learn(&mut d, known.as_object().unwrap(), all.as_array().unwrap());
    assert_eq!(d["bodyIds"], known);
}
