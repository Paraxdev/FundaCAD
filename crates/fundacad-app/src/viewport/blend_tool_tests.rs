use serde_json::{json, Value};

use super::*;
use crate::tools::run::Run;

fn edge_at(x: f64) -> Value {
    json!({"kind": "edge", "by": "nearest", "point": [x, 0, 10], "body": "f1"})
}

fn blend_run(edges: Vec<Value>) -> (Run, tools::Doc) {
    let before = json!({"features": [{"id": "f1", "type": "box"}]}).as_object().unwrap().clone();
    let mut now = before.clone();
    tools::insert(&mut now, json!({"id": "f2", "type": "fillet", "radius": 2, "edges": edges})).unwrap();
    (Run::new(before, "Fillet / Chamfer".into(), "Add Fillet 1".into(), "f2".into(), vec![EDGES]), now)
}

#[test]
fn removing_an_edge_keeps_the_others_and_leaves_the_pick_alone() {
    let (mut r, mut d) = blend_run(vec![edge_at(1.), edge_at(2.), edge_at(3.)]);
    drop_edge(&mut r, &mut d, 1).unwrap();
    assert_eq!(tools::entries(&d, "f2", "edges"), [edge_at(1.), edge_at(3.)]);
    assert_eq!(r.arm, None);
    drop_edge(&mut r, &mut d, 7).unwrap();
    assert_eq!(tools::entries(&d, "f2", "edges").len(), 2);
}

#[test]
fn removing_the_last_edge_arms_the_edge_pick_and_ok_waits_for_one() {
    let (mut r, mut d) = blend_run(vec![edge_at(1.)]);
    drop_edge(&mut r, &mut d, 0).unwrap();
    assert!(tools::entries(&d, "f2", "edges").is_empty());
    assert_eq!(r.arm, Some(EDGES));
    assert!(r.missing(&d).is_some());
    assert!(r.finish(&mut d, true).is_err());
}

#[test]
fn a_flip_and_back_finds_the_fillets_options_again_and_names_the_new_step_for_the_treatment() {
    let (mut r, mut d) = blend_run(vec![edge_at(1.)]);
    tools::set_target(&mut d, "f2", "profile", json!(0.5), false, false).unwrap();
    flip_run(&mut r, &mut d).unwrap();
    let f = tools::feature(&d, "f2").unwrap();
    assert_eq!((f["type"].as_str(), f["distance"].as_f64(), f.get("profile")), (Some("chamfer"), Some(2.), None));
    assert!(r.label.contains("Chamfer"), "{}", r.label);
    flip_run(&mut r, &mut d).unwrap();
    let f = tools::feature(&d, "f2").unwrap();
    assert_eq!(
        (f["type"].as_str(), f["radius"].as_f64(), f["profile"].as_f64()),
        (Some("fillet"), Some(2.), Some(0.5))
    );
    assert!(r.label.contains("Fillet"), "{}", r.label);
    assert!(r.finish(&mut d, true).unwrap().is_some());
}

#[test]
fn a_flip_of_a_saved_blend_keeps_the_edit_label() {
    let (_, mut d) = blend_run(vec![edge_at(1.)]);
    let mut r = Run::new(d.clone(), "Edges of Fillet 1".into(), "edges of Fillet 1".into(), "f2".into(), vec![]);
    flip_run(&mut r, &mut d).unwrap();
    assert_eq!(r.label, "edges of Fillet 1");
    assert_eq!(tools::feature(&d, "f2").unwrap()["type"], "chamfer");
}
