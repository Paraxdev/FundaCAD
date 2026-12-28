use serde_json::json;

use super::{know, Known};
use crate::inspector::{parse, parse_with, Kind};

#[test]
fn every_kind_of_field_reads_arithmetic_functions_and_parameters() {
    let doc = json!({
        "parameters": { "wall": 2.0, "turn": 30.0, "n": 3.0 },
        "paramDefs": { "wall": { "unit": "mm" }, "turn": { "unit": "deg" }, "n": { "unit": "" } },
    });
    let known = Known::of(doc.as_object());
    let read = |kind, t: &str, bare| parse_with(kind, t, bare, &known);
    for (kind, typed, bare, want) in [
        (Kind::Length, "1/4 in", 1., 6.35),
        (Kind::Length, "wall*2+1", 1., 5.),
        (Kind::Length, "1/4+1/4", 25.4, 12.7),
        (Kind::Length, "sqrt(9)", 1., 3.),
        (Kind::Length, "max(wall;5)", 1., 5.),
        (Kind::Angle, "turn/2", 1., 15.),
        (Kind::Angle, "asin(1)", 1., 90.),
        (Kind::Angle, "90-10", 1., 80.),
        (Kind::Count, "n*2", 1., 6.),
    ] {
        let got = read(kind, typed, bare).unwrap_or_else(|e| panic!("{typed}: {e}"));
        assert!((got - want).abs() < 1e-9, "{typed} is {got}");
    }
    for (kind, typed) in [
        (Kind::Angle, "wall+1"),
        (Kind::Count, "wall*2"),
        (Kind::Length, "turn+1"),
        (Kind::Length, "1/0"),
        (Kind::Length, "2+"),
        (Kind::Length, "nope*2"),
    ] {
        assert!(read(kind, typed, 1.).is_err(), "{typed}");
    }
}

#[test]
fn the_parameters_known_are_the_last_documents() {
    know(json!({ "parameters": { "wall": 2.0 } }).as_object());
    assert_eq!(parse(Kind::Length, "wall*3"), Ok(6.));
    know(None);
    assert!(parse(Kind::Length, "wall*3").is_err());
}

#[test]
fn a_formula_written_again_in_mm_keeps_its_signs() {
    let doc = json!({ "parameters": { "w": 50.8 }, "paramDefs": { "w": { "unit": "mm" } } });
    let known = Known::of(doc.as_object());
    let kept = super::in_mm("(-w)^2 / w + 1", 25.4, &known).unwrap();
    let got = parse_with(Kind::Length, &kept, 1., &known).unwrap();
    assert!((got - 76.2).abs() < 1e-9, "{kept} is {got}");
}
