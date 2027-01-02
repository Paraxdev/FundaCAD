use fundacad_client::transfer::export::{ExportFormat, FlatSource};
use fundacad_client::transfer::insert::{InsertError, StaleLinks};
use fundacad_client::{Doc, Refused};
use serde_json::{json, Value};

use super::logic::*;
use crate::i18n::t;
use crate::selection::Pick;

fn doc(v: Value) -> Doc {
    v.as_object().cloned().unwrap()
}

#[test]
fn every_sketch_is_a_flat_source_named_by_its_name_or_id() {
    let d = doc(json!({"features": [
        {"id": "f1", "type": "sketch", "name": "Plate"},
        {"id": "f2", "type": "extrude"},
        {"id": "f3", "type": "sketch", "name": ""},
    ]}));
    assert_eq!(
        flat_sources(&d),
        [
            FlatSource::Sketch { sketch: "f1".into(), label: "Plate".into() },
            FlatSource::Sketch { sketch: "f3".into(), label: "f3".into() },
        ]
    );
    assert!(flat_sources(&Doc::new()).is_empty());
}

#[test]
fn the_format_extension_is_added_unless_one_of_its_own_is_there() {
    assert_eq!(with_ext("C:/a/part", ExportFormat::Stl), "C:/a/part.stl");
    assert_eq!(with_ext("C:/a/part.STL", ExportFormat::Stl), "C:/a/part.STL");
    assert_eq!(with_ext("C:/a/part.stp", ExportFormat::Step), "C:/a/part.stp");
    assert_eq!(with_ext("C:/a.b/part.txt", ExportFormat::Svg), "C:/a.b/part.txt.svg");
}

#[test]
fn features_append_at_the_end_and_a_missing_list_is_made() {
    let mut d = doc(json!({"features": [{"id": "f1"}]}));
    append_features(&mut d, &[json!({"id": "f2"}), json!({"id": "f3"})]).unwrap();
    assert_eq!(d["features"], json!([{"id": "f1"}, {"id": "f2"}, {"id": "f3"}]));
    let mut empty = Doc::new();
    append_features(&mut empty, &[json!({"id": "f1"})]).unwrap();
    assert_eq!(empty["features"], json!([{"id": "f1"}]));
    let mut bad = doc(json!({"features": 3}));
    assert!(append_features(&mut bad, &[json!({"id": "f1"})]).is_err());
}

#[test]
fn every_new_step_lands_at_the_rollback_marker_where_it_is_built() {
    let two = || doc(json!({"features": [{"id": "s1", "type": "box"}, {"id": "s2", "type": "box"}], "rollback": 1}));
    let at = |d: &Doc, id: &str| (crate::tools::index_of(d, id), d["rollback"].clone());
    let mut d = two();
    append_features(&mut d, &[json!({"id": "i1"}), json!({"id": "i2"})]).unwrap();
    assert_eq!((at(&d, "i1"), at(&d, "i2")), ((Some(1), json!(3)), (Some(2), json!(3))));
    let mut d = two();
    let sketch = crate::sketch::add_sketch(&mut d, json!("XY")).unwrap();
    assert_eq!(at(&d, &sketch), (Some(1), json!(2)));
    let mut d = two();
    let extrude = crate::sketch::add_extrude(&mut d, "s1", 5.0, &[]).unwrap();
    assert_eq!(at(&d, &extrude), (Some(1), json!(2)));
}

#[test]
fn a_link_path_is_read_from_its_feature() {
    let d = doc(json!({"features": [{"id": "f1", "link": {"path": "C:/b.funda"}}, {"id": "f2"}]}));
    assert_eq!(link_path(&d, "f1").as_deref(), Some("C:/b.funda"));
    assert_eq!(link_path(&d, "f2"), None);
    assert_eq!(link_path(&d, "f9"), None);
}

#[test]
fn stale_links_are_summed_up_and_missing_ones_are_not_refreshed() {
    let s = StaleLinks { changed: vec!["f1".into()], missing: vec!["f2".into()], unknown: vec!["f3".into()] };
    assert_eq!(stale_count(&s), 3);
    assert_eq!(refreshable(&s), ["f1", "f3"]);
    assert_eq!(stale_summary(&s), "Linked files: 1 changed, 1 missing, 1 may have changed.");
    assert_eq!(stale_summary(&StaleLinks::default()), "Linked files are up to date.");
}

#[test]
fn a_cancelled_insert_says_nothing() {
    let cancelled = Refused { message: "cancelled".into(), cancelled: true };
    assert_eq!(insert_error_text(&InsertError::Build(cancelled)), None);
    assert!(insert_error_text(&InsertError::Empty).is_some());
    let failed = Refused { message: "boom".into(), cancelled: false };
    assert_eq!(
        insert_error_text(&InsertError::ReadBack(failed)).as_deref(),
        Some("Its geometry did not read back: boom")
    );
}

#[test]
fn written_paths_are_named_by_file_or_counted() {
    assert_eq!(written_summary(&["C:/out/a.stl".into()]), "Exported a.stl");
    assert_eq!(written_summary(&["C:/out/a.stl".into(), "C:/out/b.stl".into()]), "Exported 2 files to C:/out");
    assert_eq!(written_summary(&[]), "The export wrote nothing.");
}

#[test]
fn unix_time_turns_into_a_calendar_stamp() {
    let s = stamp_from_unix(1_792_150_927, 0);
    assert_eq!((s.year, s.month, s.day, s.hour, s.minute, s.second), (2026, 10, 16, 11, 42, 7));
    let s = stamp_from_unix(0, -60);
    assert_eq!((s.year, s.month, s.day, s.hour), (1969, 12, 31, 23));
    let s = stamp_from_unix(951_782_400, 0);
    assert_eq!((s.year, s.month, s.day), (2000, 2, 29));
}

#[test]
fn an_ambiguous_point_blocks_the_typed_number() {
    assert!(typed_number("1.500", ',').is_err());
    assert_eq!(typed_number(" 1,5 ", ','), Ok(Some(1.5)));
    assert_eq!(typed_number("1.500", '.'), Ok(Some(1.5)));
    assert_eq!(typed_number("abc", ','), Ok(None));
    assert_eq!(typed_number("", '.'), Ok(None));
}

#[test]
fn a_flat_face_is_a_flat_source_in_the_plane_a_sketch_on_it_takes() {
    let pick = Pick::Face { body: "b7".into(), face: 5, point: [12.5, -3.25, 40.0], normal: [0.6, 0.0, 0.8] };
    let Some(FlatSource::Face { face, plane, label }) = face_source(&pick, true, Some("Plate")) else {
        panic!("a flat face gives a face source")
    };
    assert_eq!(face, json!({"kind": "face", "by": "nearest", "point": [12.5, -3.25, 40.0], "body": "b7"}));
    let xdir = plane["xdir"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect::<Vec<_>>();
    let origin = plane["origin"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect::<Vec<_>>();
    for (got, want) in origin.iter().zip([23.7, 0.0, 31.6]) {
        assert!((got - want).abs() < 1e-4, "origin is the world origin projected onto the face: {origin:?}");
    }
    assert!((plane["normal"][0].as_f64().unwrap() - 0.6).abs() < 1e-6);
    assert!((plane["normal"][2].as_f64().unwrap() - 0.8).abs() < 1e-6);
    assert!((xdir[0] * 0.6 + xdir[2] * 0.8).abs() < 1e-9, "xdir lies in the face: {xdir:?}");
    assert!(label.contains("Plate"));

    let unnamed = face_source(&pick, true, None).unwrap();
    assert_eq!(unnamed.label(), t("export.flat.partFace"));
}

#[test]
fn a_curved_face_or_a_body_is_no_flat_source() {
    let pick =
        Pick::Face { body: "b7".into(), face: 2, point: [4.0, 9.0, -1.5], normal: [0.0, 0.70710677, 0.70710677] };
    assert_eq!(face_source(&pick, false, Some("Shaft")), None);
    assert_eq!(face_source(&Pick::Body { body: "b7".into() }, true, Some("Shaft")), None);
}

#[test]
fn a_preset_source_comes_before_the_sketches() {
    let sketches = vec![
        FlatSource::Sketch { sketch: "f1".into(), label: "Plate".into() },
        FlatSource::Sketch { sketch: "f3".into(), label: "Lid".into() },
    ];
    let face = FlatSource::Face { face: json!({"kind": "face"}), plane: json!({}), label: "Box face".into() };
    assert_eq!(
        with_preset(sketches.clone(), Some(face.clone())),
        vec![face.clone(), sketches[0].clone(), sketches[1].clone()]
    );
    assert_eq!(with_preset(sketches.clone(), None), sketches);
    assert_eq!(with_preset(Vec::new(), Some(face.clone())), vec![face]);
    assert_eq!(with_preset(Vec::new(), None), Vec::new());
    assert_eq!(
        with_preset(sketches.clone(), Some(sketches[1].clone())),
        vec![sketches[1].clone(), sketches[0].clone()]
    );
}

#[test]
fn an_import_stage_shows_its_label_and_percent_only_when_measured() {
    assert_eq!(import_stage("Reading STEP", 0), Some(("Reading STEP".to_owned(), Some(0))));
    assert_eq!(import_stage("Healing", 37), Some(("Healing".to_owned(), Some(37))));
    assert_eq!(import_stage("Healing", 100), Some(("Healing".to_owned(), Some(100))));
    assert_eq!(import_stage("Healing", 140), Some(("Healing".to_owned(), Some(100))));
    assert_eq!(import_stage("Meshing", -1), Some(("Meshing".to_owned(), None)));
    assert_eq!(import_stage("", 37), None);
}

#[test]
fn a_cancelled_import_is_undone_only_while_it_is_the_newest_change() {
    assert_eq!(import_cancel(1, Some(7), 7), ImportCancel::Undo(1));
    assert_eq!(import_cancel(3, Some(12), 12), ImportCancel::Undo(3));
    assert_eq!(import_cancel(1, Some(7), 8), ImportCancel::RebuildOnly);
    assert_eq!(import_cancel(2, None, 7), ImportCancel::RebuildOnly);
    assert_eq!(import_cancel(0, Some(7), 7), ImportCancel::RebuildOnly);
}
