//! Text drawn with a few letters of the variable Roboto (OFL-roboto.txt), whose letters are overlapping parts.

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch};
use fundacad_geom::kernel::{self, Kind};
use fundacad_geom::text::fonts::{self, Library};
use fundacad_isolated_test::isolated_test as test;
use serde_json::json;

fn use_fonts(files: &[&[u8]]) {
    let mut db = fontdb::Database::new();
    for f in files {
        db.load_font_data(f.to_vec());
    }
    assert!(fonts::use_library(Library::build(db)), "the fonts were read before");
}

fn build(text: &str, style: &str, more: serde_json::Value) -> builder::Rebuild {
    let mut entities =
        vec![json!({"type": "text", "text": text, "height": 12, "style": style, "x": 9, "y": -4, "angle": 17})];
    entities.extend(more.as_array().cloned().unwrap_or_default());
    let raw = json!({"parameters": {}, "features": [
        {"id": "s1", "type": "sketch", "plane": "XZ", "entities": entities},
        {"id": "e1", "type": "extrude", "sketch": "s1", "distance": 2, "operation": "new"},
    ]});
    let doc: CadDocument = serde_json::from_value(raw.clone()).expect("a document");
    builder::rebuild(&doc, &raw, &NoWatch).expect("not cancelled")
}

#[test]
fn every_letter_of_a_variable_font_is_one_solid_with_its_own_holes() {
    use_fonts(&[include_bytes!("roboto-vf-subset.ttf")]);
    for style in ["regular", "bold", "italic", "bolditalic"] {
        for (letter, solids, holes) in [
            ("B", 1, 2),
            ("R", 1, 1),
            ("8", 1, 2),
            ("g", 1, 1),
            ("i", 2, 0),
            ("o", 1, 1),
            ("&", 1, 2),
            ("e", 1, 1),
            ("@", 1, 1),
        ] {
            let r = build(letter, style, json!([]));
            assert!(r.errors.is_empty(), "{style} {letter}: {:?}", r.errors.first().map(|e| &e.message));
            let shapes: Vec<_> = r.bodies.iter().map(|b| &b.shape).collect();
            let count = |k| shapes.iter().map(|s| kernel::count(s, k)).sum::<usize>();
            assert_eq!(count(Kind::Solid), solids, "{style} {letter}: solids");
            // A prism through h holes has a wire more on each of its two caps per hole.
            assert_eq!(count(Kind::Wire) - count(Kind::Face), 2 * holes, "{style} {letter}: holes");
        }
    }
}

#[test]
fn text_without_any_font_says_so() {
    use_fonts(&[]);
    let r = build("Rib", "regular", json!([]));
    let said = format!("{:?}", r.errors.iter().map(|e| &e.message).collect::<Vec<_>>());
    assert!(said.contains("no font was found on this device"), "{said}");
    assert!(r.bodies.is_empty());

    let r = build("Rib", "regular", json!([{"type": "circle", "radius": 3, "x": 2, "y": 1}]));
    assert!(r.errors.is_empty(), "the circle still builds: {:?}", r.errors.first().map(|e| &e.message));
    assert_eq!(r.bodies.len(), 1);
    assert!(format!("{:?}", r.diagnostics).contains("no font was found on this device"), "{:?}", r.diagnostics);
}
