use fundacad_core::params::edit;
use serde_json::json;

use super::*;
use crate::inspector::{apply_edit, expr, rows, Row};

fn box_doc() -> Doc {
    let mut doc = json!({"features": [{"id": "pad", "type": "box", "length": 35, "width": 13, "height": 9}]})
        .as_object()
        .unwrap()
        .clone();
    edit::add_param(&mut doc, "span", "35", "mm").unwrap();
    doc
}

fn length(doc: &Doc) -> NumRow {
    rows(doc, "pad", &[])
        .into_iter()
        .find_map(|r| match r {
            Row::Number(n) if n.field == "length" => Some(n),
            _ => None,
        })
        .unwrap()
}

fn commit(doc: &mut Doc, text: &str) -> Result<(), String> {
    expr::know(Some(doc));
    let row = length(doc);
    let (value, formula) = row.parse_edit(text)?;
    apply_edit(doc, row.target.as_ref().unwrap(), row.kind, text, value, formula.as_ref()).map(drop)
}

#[test]
fn an_equal_value_still_binds_and_survives_reopening() {
    let mut doc = box_doc();
    commit(&mut doc, "span").unwrap();
    assert_eq!(
        doc["paramDefs"]["d1"],
        json!({
            "unit": "mm", "expr": "span", "value": 35,
            "target": {"kind": "feature", "feature": "pad", "field": "length"}
        })
    );
    let mut reopened: Doc = serde_json::from_str(&serde_json::to_string(&doc).unwrap()).unwrap();
    edit::set_param_expr(&mut reopened, "span", "45").unwrap();
    assert_eq!(reopened["features"][0], json!({"id": "pad", "type": "box", "length": 45, "width": 13, "height": 9}));
    let row = length(&reopened);
    assert_eq!((row.expr.as_deref(), row.value, row.target), (Some("span"), Some(45.), None));
}

#[test]
fn a_named_literal_can_be_rebound_without_duplicating_the_target() {
    let mut doc = box_doc();
    commit(&mut doc, "stock = 1 1/2 in").unwrap();
    assert_eq!(length(&doc).target, Some(Target::Def("stock".into())));
    commit(&mut doc, "blank = span / 2").unwrap();
    assert_eq!(doc["parameters"], json!({"span": 35, "blank": 17.5}));
    edit::set_param_expr(&mut doc, "span", "21").unwrap();
    assert_eq!(doc["features"][0]["length"], json!(10.5));
}

#[test]
fn literals_stay_numbers_and_a_refusal_leaves_the_document_whole() {
    let mut doc = box_doc();
    commit(&mut doc, "2 + 3").unwrap();
    assert_eq!(doc["features"][0]["length"], json!(5));
    commit(&mut doc, "3/4 in").unwrap();
    assert_eq!(doc["features"][0]["length"], json!(0.75 * 25.4));
    assert_eq!(doc["parameters"], json!({"span": 35}));
    let before = doc.clone();
    for invalid in ["missing", "span = 8", "span / 0", "90 deg", "bad = span +", "2bad = 5", "mm = 2", "d3 = 9"] {
        assert!(commit(&mut doc, invalid).is_err(), "{invalid}");
        assert_eq!(doc, before);
    }
}

#[test]
fn a_fillet_profile_binds_in_shown_units_and_updates_in_stored_units() {
    let mut doc = json!({"features": [{"id": "round", "type": "fillet", "radius": 4, "profile": 0}]})
        .as_object()
        .unwrap()
        .clone();
    edit::add_param(&mut doc, "soft", "0.75", "count").unwrap();
    expr::know(Some(&doc));
    let row = rows(&doc, "round", &[])
        .into_iter()
        .find_map(|r| match r {
            Row::Number(n) if n.field == "profile" => Some(n),
            _ => None,
        })
        .unwrap();
    let (value, formula) = row.parse_edit("soft").unwrap();
    apply_edit(&mut doc, row.target.as_ref().unwrap(), row.kind, "soft", value, formula.as_ref()).unwrap();
    assert_eq!(doc["features"][0]["profile"], json!(0.5));
    edit::set_param_expr(&mut doc, "soft", "0.25").unwrap();
    assert_eq!(doc["features"][0]["profile"], json!(-0.5));
}

#[test]
fn reopening_an_inch_formula_and_adding_an_inch_scales_each_term_once() {
    let mut doc = box_doc();
    let known = Known::of(Some(&doc));
    let target = json!({"kind": "feature", "feature": "pad", "field": "length"});
    let (_, formula) = parse_edit(Kind::Length, "span + 1", 25.4, &known).unwrap();
    store_formula(&mut doc, &target, "mm", &formula.unwrap()).unwrap();
    let stored = doc["paramDefs"]["d1"]["expr"].as_str().unwrap();
    assert!(stored.contains("25.4 mm"));
    let (value, formula) = parse_edit(Kind::Length, &format!("{stored} + 1"), 25.4, &known).unwrap();
    assert!((value - 85.8).abs() < 1e-9);
    store_formula(&mut doc, &target, "mm", &formula.unwrap()).unwrap();
    edit::set_param_expr(&mut doc, "span", "42").unwrap();
    assert!((doc["features"][0]["length"].as_f64().unwrap() - 92.8).abs() < 1e-9);
}

#[test]
fn explicit_units_and_squared_lengths_survive_an_inch_edit() {
    let doc = box_doc();
    let known = Known::of(Some(&doc));
    let text = "sqrt(span ^ 2 + 1) + 2 cm + cos(60 deg)";
    let (value, formula) = parse_edit(Kind::Length, text, 25.4, &known).unwrap();
    let stored = formula.unwrap().expr;
    assert!(stored.contains("20 mm"));
    assert!(stored.contains("60 deg"));
    let (again, _) = parse_edit(Kind::Length, &stored, 25.4, &known).unwrap();
    assert!((value - again).abs() < 1e-9);
}

#[test]
fn draft_and_taper_bindings_reject_both_sides_of_their_limits() {
    for (ty, key, limit) in [("draft", "angle", 60_i32), ("press-pull", "taper", 88)] {
        let mut doc =
            json!({"features": [{"id": "p7", "type": ty, "angle": 3, "taper": 3}]}).as_object().unwrap().clone();
        let target = Target::Field { feature: "p7".into(), key: key.into() };
        for degrees in [limit + 1, -limit - 1, limit, -limit] {
            let before = doc.clone();
            let formula = Formula { name: Some("turn".into()), expr: degrees.to_string() };
            let result = bind_field(&mut doc, &target, Kind::Angle, &formula);
            if degrees.abs() > limit {
                assert!(result.is_err());
                assert_eq!(doc, before);
            } else {
                result.unwrap();
                assert_eq!(doc["features"][0][key], json!(degrees));
            }
        }
        let saved = doc.clone();
        let target = Target::Def("turn".into());
        assert!(super::super::set_number(&mut doc, &target, f64::from(limit + 1)).is_err());
        assert_eq!(doc, saved);
    }
}

#[test]
fn a_length_in_the_display_unit_scales_only_the_bare_length() {
    let mut doc = box_doc();
    let known = Known::of(Some(&doc));
    let (value, formula) = parse_edit(Kind::Length, "span * 2 + 1", 25.4, &known).unwrap();
    assert_eq!(value, 95.4);
    let target = json!({"kind": "feature", "feature": "pad", "field": "length"});
    store_formula(&mut doc, &target, "mm", &formula.unwrap()).unwrap();
    edit::set_param_expr(&mut doc, "span", "42").unwrap();
    assert_eq!(doc["features"][0]["length"], json!(109.4));
}

#[test]
fn a_condition_takes_a_number_or_a_formula_and_goes_with_its_parameter() {
    let mut doc = box_doc();
    let bare = doc.clone();
    let set = |doc: &mut Doc, text: &str| {
        expr::know(Some(doc));
        let edit = parse_condition(text)?;
        set_condition(doc, "pad", edit.as_ref())
    };
    set(&mut doc, "span > 35").unwrap();
    assert_eq!(doc["features"][0]["activeWhen"], json!(0));
    assert_eq!(condition(&doc, "pad").as_deref(), Some("span > 35"));
    edit::set_param_expr(&mut doc, "span", "36").unwrap();
    assert_eq!(doc["features"][0]["activeWhen"], json!(1), "the condition follows its formula");
    let held = doc.clone();
    for wrong in ["missing", "span - 35", "span +"] {
        assert!(set(&mut doc, wrong).is_err(), "{wrong}");
        assert_eq!(doc, held);
    }
    set(&mut doc, "0").unwrap();
    assert_eq!((condition(&doc, "pad").as_deref(), &doc["parameters"]), (Some("0"), &json!({"span": 36})));
    edit::set_param_expr(&mut doc, "span", "35").unwrap();
    set(&mut doc, "").unwrap();
    assert_eq!((condition(&doc, "pad"), doc["features"].clone()), (None, bare["features"].clone()));
}

#[test]
fn a_condition_another_formula_reads_leaves_its_parameter() {
    let mut doc = box_doc();
    expr::know(Some(&doc));
    set_condition(&mut doc, "pad", parse_condition("big = span > 30").unwrap().as_ref()).unwrap();
    edit::add_param(&mut doc, "next", "big * 2", "count").unwrap();
    set_condition(&mut doc, "pad", None).unwrap();
    assert!(doc["features"][0].get("activeWhen").is_none());
    assert_eq!(doc["parameters"], json!({"span": 35, "big": 1, "next": 2}));
    edit::set_param_expr(&mut doc, "span", "31").unwrap();
    assert!(doc["features"][0].get("activeWhen").is_none(), "it no longer writes into the step");
}

#[test]
fn a_formula_in_a_row_of_a_curve_point_keeps_the_point_bound() {
    let mut doc = box_doc();
    let points = json!([{"id": "p1", "x": 0, "y": 0, "z": 0}, {"id": "p2", "x": 8, "y": 3, "z": 1}]);
    doc["features"].as_array_mut().unwrap().push(json!({"id": "c1", "type": "curve", "points": points}));
    expr::know(Some(&doc));
    let found = rows(&doc, "c1", &[]).into_iter().find_map(|r| match r {
        Row::Number(n) if n.field == "points.p2.z" => Some(n),
        _ => None,
    });
    let row = found.unwrap();
    let (value, formula) = row.parse_edit("span * 2").unwrap();
    apply_edit(&mut doc, row.target.as_ref().unwrap(), row.kind, "span * 2", value, formula.as_ref()).unwrap();
    assert_eq!(doc["features"][1]["points"][1]["z"], json!(70));
    edit::set_param_expr(&mut doc, "span", "21").unwrap();
    assert_eq!(doc["features"][1]["points"][1], json!({"id": "p2", "x": 8, "y": 3, "z": 42}));
}
