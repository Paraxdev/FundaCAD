use serde_json::{json, Map, Value};

use super::{apply, parse_value, Document, Target};

fn funda() -> Map<String, Value> {
    json!({
        "version": 10,
        "parameters": {"w": 10, "h": 20, "d1": 6},
        "paramDefs": {
            "w": {"expr": "10", "value": 10, "unit": "mm"},
            "h": {"expr": "w * 2", "value": 20, "unit": "mm"},
            "d1": {"expr": "6", "value": 6, "unit": "mm",
                   "target": {"kind": "feature", "feature": "pad", "field": "distance"}},
        },
        "features": [
            {"id": "base", "type": "sketch", "name": "Outline"},
            {"id": "pad", "type": "extrude", "name": "", "distance": 6, "taper": 2.5},
            {"id": "bore", "type": "boolean", "operation": "subtract"},
            {"id": "top", "type": "extrude", "distance": "h"},
            {"id": "gone", "type": "fillet", "radius": 1},
        ],
        "suppressed": ["gone"],
        "rollback": 4,
        "sketchVisibility": {"base": true},
        "bodyIds": {"pad:0": "body1", "bore:0": "body2"},
        "bodyNames": {"body1": "Plate"},
    })
    .as_object()
    .unwrap()
    .clone()
}

#[test]
fn a_funda_document_reads_as_the_shells_history() {
    let d = Document::from_funda("plate".into(), &funda());
    let names: Vec<_> = d.features.iter().map(|f| (f.glyph, f.name.to_string())).collect();
    assert_eq!(
        names,
        [
            ("sketch", "Outline".to_string()),
            ("extrude", "Extrude".to_string()),
            ("booleanSubtract", "Subtract".to_string()),
            ("extrude", "Extrude".to_string()),
            ("fillet", "Fillet".to_string()),
        ]
    );
    assert_eq!(d.marker, 4);
    assert!(d.features[4].suppressed && !d.features[3].suppressed);
    assert!(!d.dirty);
}

#[test]
fn a_feature_shows_its_numbers_with_their_binding() {
    let d = Document::from_funda("plate".into(), &funda());
    let pad = &d.features[1].params;
    assert_eq!((pad[0].label.to_string(), pad[0].value, pad[0].unit), ("Distance".to_string(), 6., "mm"));
    assert_eq!(pad[0].target, Some(Target::Def("d1".into())), "a literal driver is edited through its parameter");
    assert_eq!((pad[1].label.to_string(), pad[1].value, pad[1].unit), ("Taper".to_string(), 2.5, "°"));
    assert_eq!(pad[1].target, Some(Target::Field { feature: "pad".into(), key: "taper".into() }));
    let top = &d.features[3].params[0];
    assert_eq!((top.value, top.expr.as_deref()), (20., Some("h")));
    assert!(top.target.is_none());
}

#[test]
fn the_named_parameters_come_from_the_document() {
    let d = Document::from_funda("plate".into(), &funda());
    let named: Vec<_> = d.named.iter().map(|p| (p.label.to_string(), p.value, p.expr.as_deref())).collect();
    assert_eq!(named, [("w".to_string(), 10., None), ("h".to_string(), 20., Some("w * 2"))]);
}

#[test]
fn a_document_without_a_marker_plays_to_the_end() {
    let mut f = funda();
    f.remove("rollback");
    assert_eq!(Document::from_funda("p".into(), &f).marker, 5);
    f.insert("rollback".into(), json!(2));
    assert_eq!(Document::from_funda("p".into(), &f).marker, 2);
    f.insert("rollback".into(), Value::Null);
    assert_eq!(Document::from_funda("p".into(), &f).marker, 5);
}

#[test]
fn typed_text_is_a_number_or_nothing() {
    assert_eq!(parse_value(" 12.5 "), Some(12.5));
    assert_eq!(parse_value("8mm"), Some(8.));
    assert_eq!(parse_value("45 °"), Some(45.));
    assert_eq!(parse_value("-3"), Some(-3.));
    assert_eq!(parse_value(""), None);
    assert_eq!(parse_value("w * 2"), None);
    assert_eq!(parse_value("inf"), None);
    assert_eq!(parse_value("NaN"), None);
}

#[test]
fn an_edit_reaches_the_field_or_the_parameter_that_drives_it() {
    let mut f = funda();
    apply(&mut f, &Target::Field { feature: "pad".into(), key: "taper".into() }, 5.).unwrap();
    assert_eq!(f["features"][1]["taper"], json!(5));
    apply(&mut f, &Target::Def("w".into()), 12.5).unwrap();
    assert_eq!(f["parameters"]["w"], json!(12.5));
    assert_eq!(f["parameters"]["h"], json!(25));
    apply(&mut f, &Target::Def("d1".into()), 9.).unwrap();
    assert_eq!(f["features"][1]["distance"], json!(9), "the bound field follows its parameter");
    assert!(apply(&mut f, &Target::Field { feature: "nope".into(), key: "x".into() }, 1.).is_err());
    assert!(apply(&mut f, &Target::Def("w".into()), f64::NAN).is_err());
    let read = Document::from_funda("p".into(), &f);
    assert_eq!(read.features[1].params[0].value, 9.);
}

#[test]
fn the_marker_stays_within_the_history() {
    let mut d = Document::sample();
    let n = d.features.len();
    assert!(d.can_step_back() && !d.can_step_forward());
    d.set_marker(n + 5);
    assert_eq!(d.marker, n);
    d.set_marker(0);
    assert!(!d.can_step_back() && d.can_step_forward());
    let empty = Document::named("bracket".into());
    assert!(!empty.can_step_back() && !empty.can_step_forward());
}

#[test]
fn a_fillet_profile_reads_in_history_as_the_inspector_shows_it() {
    let doc = json!({
        "version": 10,
        "features": [{"id": "f1", "type": "fillet", "radius": 2, "edges": [1], "profile": -0.5}],
    });
    let d = Document::from_funda("plate".into(), doc.as_object().unwrap());
    let shown: Vec<_> = d.features[0].params.iter().map(|p| (p.label.to_string(), p.value)).collect();
    assert_eq!(shown, [("Radius".to_string(), 2.), ("Profile".to_string(), 0.25)]);
}
