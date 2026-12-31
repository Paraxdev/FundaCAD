//! Lines that cross without sharing their ends enclose an area, also in a sketch that holds other closed shapes.

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch};
use fundacad_geom::kernel;
use fundacad_isolated_test::isolated_test as test;
use serde_json::{json, Value};

/// The volume of `entities` raised by 2 mm.
fn raised(entities: Value) -> f64 {
    let raw = json!({"parameters": {}, "features": [
        {"id": "s", "type": "sketch", "plane": "XY", "entities": entities},
        {"id": "x", "type": "extrude", "sketch": "s", "distance": 2, "operation": "new"},
    ]});
    let doc: CadDocument = serde_json::from_value(raw.clone()).expect("a document");
    let r = builder::rebuild(&doc, &raw, &NoWatch).expect("not cancelled");
    assert!(r.errors.is_empty(), "{:?}", r.errors.iter().map(|e| &e.message).collect::<Vec<_>>());
    r.bodies.iter().map(|b| kernel::volume_precise(&b.shape).abs()).sum()
}

/// Four lines that cross like a number sign, a 10 x 8 mm area between them.
fn number_sign() -> Vec<Value> {
    let line = |x1, y1, x2, y2| json!({"type": "line", "x1": x1, "y1": y1, "x2": x2, "y2": y2});
    vec![line(3, -6, 3, 12), line(13, -7, 13, 11), line(-2, -2, 18, -2), line(-3, 6, 19, 6)]
}

#[test]
fn an_area_between_crossing_lines_is_kept_beside_a_circle() {
    let square = 10.0 * 8.0 * 2.0;
    assert!((raised(json!(number_sign())) - square).abs() < 1e-6);
    let mut both = number_sign();
    both.push(json!({"type": "circle", "radius": 5, "x": 40, "y": 0}));
    let want = square + std::f64::consts::PI * 25.0 * 2.0;
    let got = raised(json!(both));
    assert!((got - want).abs() < 1e-3, "{got}, not {want}");
}

#[test]
fn an_area_between_crossing_lines_is_kept_beside_text() {
    let letter = json!({"type": "text", "id": "t", "text": "F", "height": 10, "x": 40, "y": 0, "angle": 0});
    let mut both = number_sign();
    both.push(letter.clone());
    let (got, alone) = (raised(json!(both)), raised(json!([letter])));
    assert!((got - alone - 160.0).abs() < 1e-3, "{got}, the letter is {alone}");
}

/// A stray line across a closed shape encloses nothing by itself.
#[test]
fn a_stray_line_over_a_closed_shape_adds_nothing() {
    let got = raised(json!([
        {"type": "rectangle", "width": 20, "height": 10, "x": 0, "y": 0, "angle": 0},
        {"type": "line", "x1": -15, "y1": -9, "x2": 15, "y2": 9},
    ]));
    assert!((got - 400.0).abs() < 1e-6, "{got}");
}
