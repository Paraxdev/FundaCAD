use serde_json::json;

use super::{beside, changes, chip_face, chip_press, pick_prompt, spec, value_prompt, ChipSpec};
use crate::inspector::Row;
use crate::selection::PickKind;
use crate::tools::Target;

fn names(ty: &str) -> Option<Vec<&'static str>> {
    spec(ty).map(|(f, _)| f.iter().map(|f| f.field).collect())
}

#[test]
fn move_split_and_the_datum_plane_show_fc1s_fields() {
    let moved = Some(vec!["gizmo.move", "gizmo.turn", "gizmo.size"]);
    assert_eq!(names("move"), moved);
    assert_eq!(names("duplicate"), moved);
    assert_eq!(spec("move").unwrap().1, Some(ChipSpec::Copy));
    assert_eq!(names("split"), Some(vec!["offset"]));
    assert_eq!(names("datumPlane"), Some(vec!["offset", "tiltX", "tiltY", "spin"]));
}

#[test]
fn copy_lights_on_a_duplicate_and_a_press_flips_it() {
    let f = json!({"type": "move"});
    assert!(!chip_face(ChipSpec::Copy, &f).1);
    assert_eq!(chip_press(ChipSpec::Copy, &f), Some(("copy", json!(true))));
    let d = json!({"type": "duplicate"});
    assert!(chip_face(ChipSpec::Copy, &d).1);
    assert_eq!(chip_press(ChipSpec::Copy, &d), Some(("copy", json!(false))));
}

#[test]
fn a_pattern_says_how_far_apart_in_the_unit_picked() {
    let f = json!({"type": "patternLinear", "count": 3, "spacing": 50.8, "axis": "X"});
    let path = json!({"type": "patternPath", "count": 3, "spacing": 50.8, "spread": "distance"});
    assert!(value_prompt(&f, false).unwrap().contains(" 50.8 mm apart"));
    crate::settings::write("unit", &"in");
    assert!(value_prompt(&f, false).unwrap().contains(" 2 in apart"));
    assert!(!value_prompt(&path, false).unwrap().contains("mm"));
}

#[test]
fn the_prompts_are_fc1s() {
    let arm = Target { field: "plane", kind: PickKind::Face, many: false };
    let datum = json!({"type": "datumPlane", "offset": 0});
    assert_eq!(
        pick_prompt(&datum, &arm).as_deref(),
        Some("Select a plane or face for the datum plane · a round face gives its tangent plane")
    );
    let offset = json!({"type": "datumPlane", "offset": 10});
    assert_eq!(pick_prompt(&offset, &arm).as_deref(), Some("Select a plane or face to offset from"));
    assert!(value_prompt(&datum, false).unwrap().starts_with("Drag the arrow to offset, a ring to tilt or spin"));
    let line = value_prompt(&json!({"type": "move"}), false).unwrap();
    assert!(line.starts_with("Arrows slide") && line.contains("cubes resize"));
    assert!(!value_prompt(&json!({"type": "duplicate"}), false).unwrap().contains("cube"));
    assert_eq!(
        value_prompt(&json!({"type": "split"}), false).as_deref(),
        Some("Drag or type a distance · click to commit · Esc")
    );
}

#[test]
fn a_ribs_switches_walk_its_sides_and_flip_it() {
    let mut f = json!({"type": "rib", "thickness": 2});
    let (fields, first) = spec("rib").unwrap();
    assert_eq!((fields.len(), first, super::more_chips("rib")), (1, Some(ChipSpec::WallSide), &[ChipSpec::Flip][..]));
    let mut seen = vec![chip_face(ChipSpec::WallSide, &f)];
    for _ in 0..3 {
        let (key, v) = chip_press(ChipSpec::WallSide, &f).unwrap();
        f[key] = v;
        seen.push(chip_face(ChipSpec::WallSide, &f));
    }
    let said: Vec<_> = seen.iter().map(|(w, lit)| (w.as_str(), *lit)).collect();
    assert_eq!(said, [("Centered", false), ("Inside", true), ("Outside", true), ("Centered", false)]);
    for on in [true, false] {
        let (key, v) = chip_press(ChipSpec::Flip, &f).unwrap();
        assert_eq!((key, &v), ("flip", &json!(on)));
        f[key] = v;
        assert_eq!(chip_face(ChipSpec::Flip, &f).1, on);
    }
}

#[test]
fn the_settings_card_shows_what_the_popup_leaves_out() {
    let left = |f: serde_json::Value| {
        let ty = f["type"].as_str().unwrap().to_string();
        let mut doc = crate::files::new_document();
        doc.insert("features".into(), json!([f]));
        let mut rows = crate::inspector::rows(&doc, "f1", &[]);
        rows.retain(|r| beside(&ty, r));
        rows
    };
    let has = |rows: &[Row], field: &str| {
        rows.iter().any(|r| match r {
            Row::Number(n) => n.field == field,
            Row::Toggle { field: f, .. } | Row::Text { field: f, .. } => *f == field,
            Row::Choice(c) => c.field == field,
            _ => false,
        })
    };
    let extrude = left(json!({"id": "f1", "type": "extrude", "distance": 5.0, "operation": "new"}));
    assert!(has(&extrude, "operation") && changes(&extrude), "{extrude:?}");
    assert!(!has(&extrude, "distance") && !has(&extrude, "taper") && !has(&extrude, "symmetric"), "{extrude:?}");
    let fillet = left(json!({"id": "f1", "type": "fillet", "radius": 2.0}));
    assert!(has(&fillet, "sizeType") && has(&fillet, "tangentEdges"), "{fillet:?}");
    assert!(!has(&fillet, "radius") && !has(&fillet, "continuity") && !has(&fillet, "profile"), "{fillet:?}");
    let rib = left(json!({"id": "f1", "type": "rib", "thickness": 2.0}));
    assert!(!has(&rib, "flip") && !has(&rib, "thickness"), "{rib:?}");
    assert!(!changes(&[Row::Readout("12 mm".into()), Row::Repeats { names: "Box".into() }]));
}
