use serde_json::{json, Value};

use super::{drag_to, leave_origin};
use crate::edgedrag::Treatment;
use crate::tools::{self, run::Run, Doc};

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
    let mut held = None;
    drag_to(&mut r, &mut d, Treatment::Fillet, 3.25, &mut held).unwrap();
    assert_eq!(blend(&d)["type"], "fillet");
    assert_eq!(blend(&d)["radius"], 3.25);
    assert!(held.is_none() && d.get("rollback").is_none());
}

#[test]
fn back_through_the_origin_a_fillet_becomes_a_chamfer_keeping_its_profile_aside() {
    let mut d = doc(json!({"id": "f1", "type": "fillet", "edges": [], "radius": 2.0, "profile": 0.5}));
    let mut r = run(&d);
    let mut held = None;
    drag_to(&mut r, &mut d, Treatment::Fillet, -1.5, &mut held).unwrap();
    assert_eq!(blend(&d)["type"], "chamfer");
    assert_eq!(blend(&d)["distance"], 1.5);
    assert!(blend(&d).get("radius").is_none() && blend(&d).get("profile").is_none());
    drag_to(&mut r, &mut d, Treatment::Fillet, 2.0, &mut held).unwrap();
    assert_eq!(blend(&d)["type"], "fillet");
    assert_eq!(blend(&d)["profile"], 0.5);
    assert_eq!(blend(&d)["radius"], 2.0);
}

#[test]
fn a_chamfer_opened_tool_reads_its_own_side_as_chamfer() {
    let mut d = doc(json!({"id": "f1", "type": "chamfer", "edges": [], "distance": 1.0}));
    let mut r = run(&d);
    let mut held = None;
    drag_to(&mut r, &mut d, Treatment::Chamfer, -2.0, &mut held).unwrap();
    assert_eq!(blend(&d)["type"], "fillet");
    assert_eq!(blend(&d)["radius"], 2.0);
}

#[test]
fn on_the_origin_the_build_stops_before_the_blend_and_leaving_puts_the_marker_back() {
    let mut d = doc(json!({"id": "f1", "type": "fillet", "edges": [], "radius": 2.0}));
    d.insert("rollback".into(), json!(3));
    let mut r = run(&d);
    let mut held = None;
    drag_to(&mut r, &mut d, Treatment::Fillet, 0.0, &mut held).unwrap();
    assert_eq!(d["rollback"], 1);
    assert_eq!(blend(&d)["radius"], 0.0);
    assert_eq!(held, Some(Some(json!(3))));
    drag_to(&mut r, &mut d, Treatment::Fillet, 0.0, &mut held).unwrap();
    assert_eq!(held, Some(Some(json!(3))), "a second step on the origin keeps the first marker");
    drag_to(&mut r, &mut d, Treatment::Fillet, -1.0, &mut held).unwrap();
    assert_eq!(d["rollback"], 3);
    assert!(held.is_none());
    assert_eq!(blend(&d)["type"], "chamfer");
}

#[test]
fn an_earlier_marker_is_kept_and_none_is_taken_out_again() {
    let mut d = doc(json!({"id": "f1", "type": "fillet", "edges": [], "radius": 2.0}));
    d.insert("rollback".into(), json!(0));
    let mut held = None;
    drag_to(&mut run(&d), &mut d, Treatment::Fillet, 0.0, &mut held).unwrap();
    assert_eq!(d["rollback"], 0);
    let mut d = doc(json!({"id": "f1", "type": "fillet", "edges": [], "radius": 2.0}));
    let mut held = None;
    drag_to(&mut run(&d), &mut d, Treatment::Fillet, 0.0004, &mut held).unwrap();
    assert_eq!(d["rollback"], 1);
    leave_origin(&mut d, &mut held);
    assert!(d.get("rollback").is_none());
}
