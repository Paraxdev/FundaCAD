use serde_json::{json, Value};

use super::drag_to;
use crate::edgedrag::Treatment;
use crate::selection::PickKind;
use crate::tools::{self, run::Run, Doc, Target};

const EDGES: Target = Target { field: "edges", kind: PickKind::Edge, many: true };

fn doc(blend: Value) -> Doc {
    json!({"features": [{"id": "b1", "type": "box"}, blend, {"id": "x1", "type": "shell"}]})
        .as_object()
        .cloned()
        .expect("object")
}

fn run(d: &Doc) -> Run {
    Run::new(d.clone(), "Fillet".into(), "Add Fillet 1".into(), "f1".into(), Vec::new())
}

fn blend(d: &Doc) -> &Value {
    tools::feature(d, "f1").expect("blend")
}

#[test]
fn a_drag_out_sizes_the_blend_it_opened_on() {
    let mut d = doc(json!({"id": "f1", "type": "fillet", "edges": [], "radius": 2.0}));
    let mut r = run(&d);
    drag_to(&mut r, &mut d, Treatment::Fillet, 3.25).unwrap();
    assert_eq!(blend(&d)["type"], "fillet");
    assert_eq!(blend(&d)["radius"], 3.25);
    assert!(!r.at_origin() && d.get("rollback").is_none());
}

#[test]
fn back_through_the_origin_a_fillet_becomes_a_chamfer_keeping_its_profile_aside() {
    let mut d = doc(json!({"id": "f1", "type": "fillet", "edges": [], "radius": 2.0, "profile": 0.5}));
    let mut r = run(&d);
    drag_to(&mut r, &mut d, Treatment::Fillet, -1.5).unwrap();
    assert_eq!(blend(&d)["type"], "chamfer");
    assert_eq!(blend(&d)["distance"], 1.5);
    assert!(blend(&d).get("radius").is_none() && blend(&d).get("profile").is_none());
    drag_to(&mut r, &mut d, Treatment::Fillet, 2.0).unwrap();
    assert_eq!(blend(&d)["type"], "fillet");
    assert_eq!(blend(&d)["profile"], 0.5);
    assert_eq!(blend(&d)["radius"], 2.0);
}

#[test]
fn a_chamfer_opened_tool_reads_its_own_side_as_chamfer() {
    let mut d = doc(json!({"id": "f1", "type": "chamfer", "edges": [], "distance": 1.0}));
    let mut r = run(&d);
    drag_to(&mut r, &mut d, Treatment::Chamfer, -2.0).unwrap();
    assert_eq!(blend(&d)["type"], "fillet");
    assert_eq!(blend(&d)["radius"], 2.0);
}

#[test]
fn on_the_origin_the_build_stops_before_the_blend_and_leaving_puts_the_marker_back() {
    let mut d = doc(json!({"id": "f1", "type": "fillet", "edges": [], "radius": 2.0}));
    d.insert("rollback".into(), json!(3));
    let mut r = run(&d);
    drag_to(&mut r, &mut d, Treatment::Fillet, 0.0).unwrap();
    assert_eq!(d["rollback"], 1);
    assert_eq!(blend(&d)["radius"], 0.0);
    assert!(r.at_origin());
    drag_to(&mut r, &mut d, Treatment::Fillet, 0.0).unwrap();
    assert_eq!(r.for_save(&d).unwrap()["rollback"], 3, "a second step on the origin keeps the first marker");
    drag_to(&mut r, &mut d, Treatment::Fillet, -1.0).unwrap();
    assert_eq!(d["rollback"], 3);
    assert!(!r.at_origin());
    assert_eq!(blend(&d)["type"], "chamfer");
}

#[test]
fn an_earlier_marker_is_kept_and_none_is_taken_out_again() {
    let mut d = doc(json!({"id": "f1", "type": "fillet", "edges": [], "radius": 2.0}));
    d.insert("rollback".into(), json!(0));
    drag_to(&mut run(&d), &mut d, Treatment::Fillet, 0.0).unwrap();
    assert_eq!(d["rollback"], 0);
    let mut d = doc(json!({"id": "f1", "type": "fillet", "edges": [], "radius": 2.0}));
    let mut r = run(&d);
    drag_to(&mut r, &mut d, Treatment::Fillet, 0.0004).unwrap();
    assert_eq!(d["rollback"], 1);
    r.leave_origin(&mut d);
    assert!(d.get("rollback").is_none());
}

#[test]
fn an_edge_pick_armed_on_the_origin_keeps_the_users_marker_through_a_typed_size() {
    let mut d = doc(json!({"id": "f1", "type": "fillet", "edges": [], "radius": 2.0}));
    d.insert("rollback".into(), json!(3));
    let mut r = run(&d);
    drag_to(&mut r, &mut d, Treatment::Fillet, 0.0).unwrap();
    r.set_arm(&mut d, Some(EDGES));
    assert_eq!(d["rollback"], 1);
    assert_eq!(r.for_save(&d).unwrap()["rollback"], 3, "a save writes the user's marker");
    d.get_mut("features").unwrap()[1]["radius"] = json!(1.5);
    r.leave_origin(&mut d);
    assert_eq!(d["rollback"], 1, "the armed pick still holds the build back");
    r.set_arm(&mut d, None);
    assert_eq!(d["rollback"], 3);
    assert!(r.for_save(&d).is_none());
}

#[test]
fn disarming_while_still_on_the_origin_keeps_the_build_short_of_the_blend() {
    let mut d = doc(json!({"id": "f1", "type": "fillet", "edges": [], "radius": 2.0}));
    let mut r = run(&d);
    drag_to(&mut r, &mut d, Treatment::Fillet, 0.0).unwrap();
    r.set_arm(&mut d, Some(EDGES));
    r.set_arm(&mut d, None);
    assert_eq!(d["rollback"], 1);
    assert!(r.for_save(&d).unwrap().get("rollback").is_none());
    r.leave_origin(&mut d);
    assert!(d.get("rollback").is_none());
}
