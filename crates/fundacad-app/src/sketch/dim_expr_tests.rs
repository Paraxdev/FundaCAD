use super::*;
use serde_json::json;

fn sketch(entities: Value) -> Doc {
    json!({
        "parameters": {"width": 24},
        "paramDefs": {"width": {"expr": "24", "unit": "mm", "value": 24}},
        "features": [{"id": "s7", "type": "sketch", "plane": "XY", "entities": entities}]
    })
    .as_object()
    .unwrap()
    .clone()
}

#[test]
fn a_diameter_expression_creates_a_driving_constraint_and_a_number_can_replace_it() {
    let mut doc = sketch(json!([{"id": "c3", "type": "circle", "x": -7, "y": 17, "radius": 4}]));
    set(&mut doc, "s7", "entities.c3.diameter", "hole = width / 2", Unit::Mm).unwrap();
    let f = &doc["features"][0];
    assert_eq!(f["entities"][0]["radius"].as_f64(), Some(6.));
    assert_eq!(f["constraints"][0]["type"], "diameter");
    assert_eq!(f["constraints"][0]["circle"], "c3");
    let id = f["constraints"][0]["id"].as_str().unwrap();
    let key = format!("constraints.{id}.value");
    assert_eq!(binding(&doc, "s7", &key), Some(("hole", "width / 2")));
    let saved = doc.clone();
    assert!(set(&mut doc, "s7", &key, "hole * 2", Unit::Mm).is_err());
    assert_eq!(doc, saved);
    set(&mut doc, "s7", &key, "1/2", Unit::In).unwrap();
    assert_eq!(binding(&doc, "s7", &key), Some(("hole", "12.7")));
    let radius = doc["features"][0]["entities"][0]["radius"].as_f64().unwrap();
    assert!((radius - 6.35).abs() < 1e-8);
}

#[test]
fn a_rigid_shape_binds_its_field_and_a_derived_slot_length_keeps_its_numeric_edit() {
    let mut doc = sketch(json!([
        {"id": "p4", "type": "polygon", "x": -5, "y": 9, "radius": 4, "sides": 6, "angle": 27},
        {"id": "s3", "type": "slot", "x1": 8, "y1": 2, "x2": 14, "y2": 10, "width": 4}
    ]));
    set(&mut doc, "s7", "entities.p4.radius", "width / 3", Unit::Mm).unwrap();
    assert_eq!(binding(&doc, "s7", "entities.p4.radius"), Some(("d1", "width / 3")));
    let saved = doc.clone();
    assert!(set(&mut doc, "s7", "entities.s3.length", "width / 4", Unit::Mm).is_err());
    assert_eq!(doc, saved);
    set(&mut doc, "s7", "entities.s3.length", "5", Unit::Mm).unwrap();
    let slot = &doc["features"][0]["entities"][1];
    assert_eq!((slot["x2"].as_f64(), slot["y2"].as_f64()), (Some(11.), Some(6.)));
}

#[test]
fn a_new_line_dimension_cannot_inherit_a_deleted_diameter_formula() {
    let mut doc = sketch(json!([
        {"id": "c3", "type": "circle", "x": -7, "y": 17, "radius": 4},
        {"id": "l2", "type": "line", "x1": 0, "y1": 0, "x2": 7, "y2": 0}
    ]));
    set(&mut doc, "s7", "entities.c3.diameter", "hole = width / 2", Unit::Mm).unwrap();
    edit::add_param(&mut doc, "rim", "hole + 3", "mm").unwrap();
    let mut editor = Editor::open(&doc, "s7").unwrap();
    let id = editor.constraints[0]["id"].clone();
    editor.delete_constraint(0).unwrap();
    editor.write(&mut doc).unwrap();
    assert!(doc["paramDefs"]["hole"].get("target").is_none());

    editor.dimension("l2").unwrap();
    editor.write(&mut doc).unwrap();
    assert_eq!(editor.constraints[0]["id"], id);
    let key = format!("constraints.{}.value", id.as_str().unwrap());
    assert_eq!(binding(&doc, "s7", &key), None);
    edit::set_param_expr(&mut doc, "width", "38").unwrap();
    assert_eq!(doc["parameters"]["rim"], json!(22));
    assert_eq!(doc["features"][0]["constraints"][0]["value"].as_f64(), Some(7.));
}

#[test]
fn deleting_a_rigid_shape_detaches_only_its_own_parameter() {
    let mut doc = sketch(json!([{"id": "p4", "type": "polygon", "x": 1, "y": 2, "radius": 4, "sides": 6}]));
    set(&mut doc, "s7", "entities.p4.radius", "radial = width / 3", Unit::Mm).unwrap();
    let mut other = doc["paramDefs"]["radial"].clone();
    other["target"]["sketch"] = json!("s8");
    let mut stale = doc["paramDefs"]["radial"].clone();
    stale["target"]["entity"] = json!("gone");
    doc.get_mut("paramDefs").unwrap()["other"] = other.clone();
    doc.get_mut("paramDefs").unwrap()["stale"] = stale.clone();
    crate::sketch::write(&mut doc, "s7", &[], &[]).unwrap();
    assert!(doc["paramDefs"]["radial"].get("target").is_none());
    assert_eq!(doc["paramDefs"]["other"], other);
    assert_eq!(doc["paramDefs"]["stale"], stale);
}
