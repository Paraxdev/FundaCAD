use fundacad_core::params::edit::set_param_expr;
use serde_json::json;

use super::*;
use crate::plastic::grip;

const B1: Faces = Faces { id: "body1", owners: &[], spots: &[] };
const B2: Faces = Faces { id: "body2", owners: &[], spots: &[] };

fn doc(features: Value) -> Doc {
    json!({"parameters": {"h": 12}, "features": features}).as_object().unwrap().clone()
}

fn extrude(distance: Value) -> Doc {
    doc(json!([
        {"id": "sk1", "type": "sketch", "plane": "XY", "entities": []},
        {"id": "ex1", "type": "extrude", "sketch": "sk1", "distance": distance, "operation": "new"}
    ]))
}

fn face(owner: &str, normal: Vec3, at: Vec3) -> Face<'_> {
    Face { body: B1, owner: Some(owner), normal, at }
}

fn feature<'a>(d: &'a Doc, id: &str) -> &'a Value {
    d["features"].as_array().unwrap().iter().find(|f| f["id"] == id).unwrap()
}

fn expr<'a>(d: &'a Doc, name: &str) -> &'a str {
    d["paramDefs"][name]["expr"].as_str().unwrap()
}

#[test]
fn an_extrude_height_pins_and_then_drives_the_extrude() {
    let mut d = extrude(json!(12));
    let top = face("ex1", Vec3::Z, Vec3::new(1.0, 1.0, 12.0));
    let bottom = face("ex1", -Vec3::Z, Vec3::new(1.0, 1.0, 0.0));
    let t = distance(&d, &bottom, &top, 12.0).unwrap();
    assert_eq!((t.scale, t.hint.as_str()), (1.0, "distance"));
    assert_eq!(distance(&d, &top, &bottom, 12.0), Some(t.clone()));

    assert_eq!(pin(&mut d, &t).unwrap(), "distance1");
    assert_eq!(expr(&d, "distance1"), "12");
    assert_eq!(expr(&d, "d1"), "distance1");
    assert_eq!(d["paramDefs"]["d1"]["target"], json!({"kind": "feature", "feature": "ex1", "field": "distance"}));

    set_param_expr(&mut d, "distance1", "30").unwrap();
    assert_eq!(feature(&d, "ex1")["distance"], json!(30));

    let g = grip(&d, "ex1", B1, Vec3::Z, Vec3::new(1.0, 1.0, 30.0)).unwrap();
    assert_eq!(g.driver, Driver::Pinned { name: "distance1".into(), scale: 1.0 });
    g.apply(&mut d, 25.0).unwrap();
    assert_eq!((expr(&d, "distance1"), &feature(&d, "ex1")["distance"]), ("25", &json!(25)));
    assert_eq!(Target::of(&d, &g).driven_by(&d).as_deref(), Some("distance1"));
}

#[test]
fn a_symmetric_extrude_pins_its_whole_thickness() {
    let mut d = extrude(json!(12));
    d["features"][1]["symmetric"] = json!(true);
    let top = face("ex1", Vec3::Z, Vec3::new(1.0, 1.0, 12.0));
    let bottom = face("ex1", -Vec3::Z, Vec3::new(1.0, 1.0, -12.0));
    let t = distance(&d, &bottom, &top, 24.0).unwrap();
    assert_eq!(t.scale, 0.5);
    pin(&mut d, &t).unwrap();
    assert_eq!((expr(&d, "distance1"), expr(&d, "d1")), ("24", "distance1 / 2"));
    set_param_expr(&mut d, "distance1", "30").unwrap();
    assert_eq!(feature(&d, "ex1")["distance"], json!(15));
    let g = grip(&d, "ex1", B1, Vec3::Z, Vec3::new(1.0, 1.0, 15.0)).unwrap();
    g.apply(&mut d, 20.0).unwrap();
    assert_eq!(expr(&d, "distance1"), "40");
}

#[test]
fn a_downward_extrude_pins_a_positive_height() {
    let mut d = extrude(json!(-12));
    let cap = face("ex1", -Vec3::Z, Vec3::new(1.0, 1.0, -12.0));
    let start = face("ex1", Vec3::Z, Vec3::new(1.0, 1.0, 0.0));
    let t = distance(&d, &start, &cap, 12.0).unwrap();
    pin(&mut d, &t).unwrap();
    assert_eq!((expr(&d, "distance1"), expr(&d, "d1")), ("12", "-distance1"));
    set_param_expr(&mut d, "distance1", "20").unwrap();
    assert_eq!(feature(&d, "ex1")["distance"], json!(-20));
}

#[test]
fn a_placed_box_keeps_the_face_measured_from() {
    let mut d = doc(json!([
        {"id": "b", "type": "box", "length": 10, "width": 6, "height": 2},
        {"id": "m", "type": "move", "dx": 5, "dy": 0, "dz": 0, "rx": 0, "ry": 0, "rz": 0}
    ]));
    let right = face("b", Vec3::X, Vec3::new(10.0, 0.0, 0.0));
    let left = face("b", -Vec3::X, Vec3::new(0.0, 0.0, 0.0));
    let t = distance(&d, &right, &left, 10.0).unwrap();
    assert_eq!(pin(&mut d, &t).unwrap(), "length1");
    assert_eq!(expr(&d, "d2"), "10 - 0.5 * length1");

    set_param_expr(&mut d, "length1", "14").unwrap();
    let (length, dx) = (feature(&d, "b")["length"].as_f64().unwrap(), feature(&d, "m")["dx"].as_f64().unwrap());
    assert_eq!((length, dx), (14.0, 3.0));
    assert_eq!(dx + length / 2.0, 10.0);

    let g = grip(&d, "b", B1, -Vec3::X, Vec3::new(-4.0, 0.0, 0.0)).unwrap();
    assert_eq!((g.shift.clone(), g.rate, g.mirror), (None, 1.0, None));
    g.apply(&mut d, 16.0).unwrap();
    assert_eq!(feature(&d, "m")["dx"].as_f64(), Some(2.0));
    assert!(grip(&d, "b", B1, Vec3::X, Vec3::new(10.0, 0.0, 0.0)).is_err());
}

#[test]
fn a_box_without_a_move_pins_its_size_alone() {
    let mut d = doc(json!([{"id": "b", "type": "box", "length": 10, "width": 6, "height": 2}]));
    let right = face("b", Vec3::X, Vec3::new(5.0, 0.0, 0.0));
    let left = face("b", -Vec3::X, Vec3::new(-5.0, 0.0, 0.0));
    let t = distance(&d, &right, &left, 10.0).unwrap();
    assert_eq!((t.scale, t.shift.clone()), (1.0, None));
    assert_eq!(pin(&mut d, &t).unwrap(), "length1");
    assert_eq!(d["features"].as_array().unwrap().len(), 1);
    set_param_expr(&mut d, "length1", "14").unwrap();
    assert_eq!(feature(&d, "b")["length"], json!(14));
}

#[test]
fn faces_no_one_field_sets_apart_do_not_pin() {
    let d = extrude(json!(12));
    let top = face("ex1", Vec3::Z, Vec3::new(1.0, 1.0, 12.0));
    let bottom = face("ex1", -Vec3::Z, Vec3::new(1.0, 1.0, 0.0));
    let other = Face { body: B2, ..bottom };
    assert_eq!(distance(&d, &other, &top, 12.0), None);
    assert_eq!(distance(&d, &bottom, &top, 9.0), None);
    let wall = face("ex1", Vec3::X, Vec3::new(5.0, 1.0, 6.0));
    assert_eq!(distance(&d, &wall, &top, 12.0), None);
    let side = face("ex1", -Vec3::X, Vec3::new(0.0, 1.0, 6.0));
    assert_eq!(distance(&d, &side, &wall, 5.0), None);
}

#[test]
fn a_cylinder_or_hole_diameter_pins() {
    let mut d = doc(json!([
        {"id": "c", "type": "cylinder", "radius": 2, "height": 8},
        {"id": "hl", "type": "hole", "diameter": 3, "depth": 4},
        {"id": "b", "type": "box", "length": 10, "width": 6, "height": 2}
    ]));
    let t = diameter(&d, Some("c"), 4.0).unwrap();
    assert_eq!((t.scale, t.hint.as_str()), (0.5, "diameter"));
    assert_eq!(pin(&mut d, &t).unwrap(), "diameter1");
    assert_eq!(expr(&d, "d1"), "diameter1 / 2");
    set_param_expr(&mut d, "diameter1", "10").unwrap();
    assert_eq!(feature(&d, "c")["radius"], json!(5));

    let t = diameter(&d, Some("hl"), 3.0).unwrap();
    assert_eq!(pin(&mut d, &t).unwrap(), "diameter2");
    set_param_expr(&mut d, "diameter2", "6").unwrap();
    assert_eq!(feature(&d, "hl")["diameter"], json!(6));

    assert_eq!(diameter(&d, Some("c"), 4.0), None);
    assert_eq!(diameter(&d, Some("b"), 4.0), None);
    assert_eq!(diameter(&d, None, 4.0), None);
}

#[test]
fn a_size_a_parameter_drives_is_not_pinned_again() {
    let mut d = extrude(json!("h"));
    let top = face("ex1", Vec3::Z, Vec3::new(1.0, 1.0, 12.0));
    let bottom = face("ex1", -Vec3::Z, Vec3::new(1.0, 1.0, 0.0));
    let t = distance(&d, &bottom, &top, 12.0).unwrap();
    assert_eq!(t.driven_by(&d).as_deref(), Some("h"));
    assert!(pin(&mut d, &t).is_err());
}

#[test]
fn a_field_bound_to_a_model_parameter_rebinds_it() {
    let mut d = extrude(json!(12));
    d.insert(
        "paramDefs".into(),
        json!({"d1": {"expr": "12", "value": 12, "unit": "mm",
                      "target": {"kind": "feature", "feature": "ex1", "field": "distance"}}}),
    );
    let top = face("ex1", Vec3::Z, Vec3::new(1.0, 1.0, 12.0));
    let bottom = face("ex1", -Vec3::Z, Vec3::new(1.0, 1.0, 0.0));
    let t = distance(&d, &bottom, &top, 12.0).unwrap();
    assert_eq!(t.driver, Driver::Param("d1".into()));
    assert_eq!(t.driven_by(&d), None);
    pin(&mut d, &t).unwrap();
    assert_eq!(expr(&d, "d1"), "distance1");
    assert!(d["paramDefs"].get("d2").is_none());
}

#[test]
fn pinned_expressions_read_back() {
    for scale in [1.0, -1.0, 0.5, -0.5] {
        assert_eq!(read(&super::expr("w", scale)), Some(("w", scale)));
    }
    assert_eq!(read("w * 2"), None);
    assert_eq!(read("w / 3"), None);
    assert_eq!(read("12"), None);
}

fn placed(move_expr: &str, length_expr: &str) -> Doc {
    let mut d = doc(json!([
        {"id": "b", "type": "box", "length": "L", "width": 6, "height": 2},
        {"id": "m", "type": "move", "dx": 5, "dy": 0, "dz": 0, "rx": 0, "ry": 0, "rz": 0}
    ]));
    d.insert(
        "paramDefs".into(),
        json!({
            "w": {"expr": "5", "value": 5, "unit": "mm"},
            "L": {"expr": length_expr, "value": 10, "unit": "mm"},
            "d4": {"expr": move_expr, "value": 5, "unit": "mm",
                   "target": {"kind": "feature", "feature": "m", "field": "dx"}}
        }),
    );
    d.insert("parameters".into(), json!({"w": 5, "L": 10}));
    d
}

#[test]
fn a_move_bound_to_a_literal_still_shifts_with_the_size() {
    let d = placed("5", "10");
    let g = grip(&d, "b", B1, -Vec3::X, Vec3::ZERO).unwrap();
    assert_eq!(g.driver, Driver::Param("L".into()));
    assert_eq!(g.shift.map(|s| (s.driver, s.per_value)), Some((Driver::Param("d4".into()), -0.5)));
}

#[test]
fn a_move_that_follows_the_size_unevenly_refuses() {
    let d = placed("L * L / 20", "10");
    assert!(grip(&d, "b", B1, -Vec3::X, Vec3::ZERO).unwrap_err().contains("cannot keep"));
}

#[test]
fn a_parameter_that_is_an_expression_drags_the_one_it_rests_on() {
    let mut d = placed("5", "2 * w");
    let g = grip(&d, "b", B1, -Vec3::X, Vec3::ZERO).unwrap();
    assert_eq!(g.driver, Driver::Free { name: "w".into(), target: "L".into(), choices: Vec::new() });
    g.apply(&mut d, 14.0).unwrap();
    assert_eq!((expr(&d, "w"), expr(&d, "L")), ("7", "2 * w"));
    let mut d = extrude(json!(12));
    d.insert(
        "paramDefs".into(),
        json!({"w": {"expr": "6", "value": 6, "unit": "mm"},
               "d1": {"expr": "2 * w", "value": 12, "unit": "mm",
                      "target": {"kind": "feature", "feature": "ex1", "field": "distance"}}}),
    );
    let t = Target { driver: field("ex1"), scale: 1.0, shift: None, hint: "distance".into() };
    assert_eq!(t.driven_by(&d).as_deref(), Some("w"));
}

fn field(feature: &str) -> Driver {
    Driver::Field { feature: feature.into(), field: "distance".into() }
}

#[test]
fn a_dragged_downward_extrude_pins_a_positive_value() {
    let mut d = extrude(json!(-12));
    let g = grip(&d, "ex1", B1, -Vec3::Z, Vec3::new(1.0, 1.0, -12.0)).unwrap();
    let t = Target::of(&d, &g);
    assert_eq!(t.scale, -1.0);
    pin(&mut d, &t).unwrap();
    assert_eq!((expr(&d, "distance1"), expr(&d, "d1")), ("12", "-distance1"));
}

#[test]
fn an_issue_the_document_already_had_does_not_stop_a_pin() {
    let mut d = extrude(json!(12));
    d.insert("paramDefs".into(), json!({"broken": {"expr": "nope + 1", "value": 1, "unit": "mm"}}));
    let top = face("ex1", Vec3::Z, Vec3::new(1.0, 1.0, 12.0));
    let bottom = face("ex1", -Vec3::Z, Vec3::new(1.0, 1.0, 0.0));
    let t = distance(&d, &bottom, &top, 12.0).unwrap();
    assert_eq!(pin(&mut d, &t).unwrap(), "distance1");
}
