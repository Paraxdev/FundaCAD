use fundacad_client::transfer::export::{ExportFormat::*, Faceting, FORMATS};
use serde_json::json;

use super::super::export::shown_colors;
use super::*;

fn start(selected: &[&str]) -> ExportStart {
    let selected = selected.iter().map(|s| s.to_string()).collect();
    ExportStart { scope: BodyScope::All, selected, base: "Lid".into() }
}

#[test]
fn every_format_has_one_tile() {
    let tiles: Vec<_> = PRINT.iter().chain(&CAD).chain(&VIEW).chain(&FLAT).map(|t| t.format).collect();
    assert_eq!(tiles, FORMATS.iter().map(|f| f.format).collect::<Vec<_>>());
}

#[test]
fn a_format_asks_only_what_it_uses() {
    let rows = |f, scope: BodyScope, selected: &[&str], bodies| asks(f, &scope, &start(selected), bodies);
    for f in [Stl, ThreeMf, ThreeMfProject, Glb, Obj] {
        assert_eq!(rows(f, BodyScope::All, &[], 1), [Ask::Quality], "{f:?}");
        assert_eq!(rows(f, BodyScope::All, &[], 2), [Ask::Quality, Ask::Files], "{f:?}");
    }
    assert_eq!(rows(Step, BodyScope::All, &[], 1), []);
    assert_eq!(rows(Step, BodyScope::Separate, &[], 3), [Ask::Files]);
    assert_eq!(rows(Step, BodyScope::Selected, &["body1", "body3"], 3), [Ask::Bodies, Ask::Files]);
    assert_eq!(rows(Step, BodyScope::Body("body2".into()), &["body2"], 3), [Ask::Bodies], "one body is one file");
    assert_eq!(rows(Step, BodyScope::Body("body2".into()), &["body2"], 1), []);
    for f in [Dxf, Svg] {
        assert_eq!(rows(f, BodyScope::All, &["body1", "body2"], 3), [Ask::Source], "{f:?}");
    }
}

#[test]
fn the_fold_holds_what_the_format_takes() {
    assert_eq!(more(Stl), [More::Unit, More::Encoding, More::Facets]);
    assert_eq!((more(ThreeMf), more(Obj)), (vec![More::Unit, More::Facets], vec![More::Unit, More::Facets]));
    assert_eq!((more(ThreeMfProject), more(Glb)), (vec![More::Facets], vec![More::Facets]));
    assert_eq!(more(Step), []);
    assert_eq!((more(Dxf), more(Svg)), (vec![More::Tolerance], vec![More::Tolerance]));
}

#[test]
fn the_folded_line_sums_up_its_values() {
    let of = |format| ExportSettings { format, ..Default::default() };
    assert_eq!(
        FORMATS.map(|f| more_summary(&of(f.format))),
        ["mm, binary", "mm", "0.02 mm / 15°", "", "0.02 mm / 15°", "mm", "0.01 mm", "0.01 mm"]
    );
    let mut s = ExportSettings { unit: "in", binary: false, tolerance: 0.25, ..of(Stl) };
    s.pick_refinement(Refinement::Low);
    assert_eq!(more_summary(&s), "in, ASCII", "a preset is the Quality row's to say");
    s.faceting = Faceting { surface_deviation: 0.35, normal_deviation: 12.5, max_edge_length: 0.0 };
    s.refinement = Refinement::Custom;
    assert_eq!(more_summary(&s), "in, ASCII, 0.35 mm / 12.5°");
    assert_eq!(more_summary(&ExportSettings { format: Svg, ..s }), "0.25 mm");
}

#[test]
fn the_fold_opens_on_a_value_the_format_uses_and_only_then() {
    let d = ExportSettings::default;
    let changed = |s: ExportSettings| FORMATS.map(|f| more_changed(&ExportSettings { format: f.format, ..s.clone() }));
    let (y, n) = (true, false);
    assert_eq!(changed(d()), [n; 8]);
    assert_eq!(changed(ExportSettings { unit: "cm", ..d() }), [y, y, n, n, n, y, n, n]);
    assert_eq!(changed(ExportSettings { binary: false, ..d() }), [y, n, n, n, n, n, n, n]);
    assert_eq!(changed(ExportSettings { refinement: Refinement::Custom, ..d() }), [y, y, y, n, y, y, n, n]);
    assert_eq!(changed(ExportSettings { refinement: Refinement::High, ..d() }), [n; 8]);
    assert_eq!(changed(ExportSettings { tolerance: 0.02, ..d() }), [n, n, n, n, n, n, y, y]);
}

#[test]
fn both_body_rows_reach_every_scope() {
    use BodyScope::*;
    let (one, two) = (start(&["body2"]), start(&["body2", "body5"]));
    assert_eq!(with_selected(&All, &two, true), Selected);
    assert_eq!(with_selected(&Separate, &two, true), SelectedSeparate);
    assert_eq!(with_selected(&SelectedSeparate, &two, false), Separate);
    assert_eq!(with_selected(&Selected, &two, false), All);
    assert_eq!(with_selected(&Separate, &one, true), Body("body2".into()));
    assert_eq!(with_selected(&Body("body2".into()), &one, false), All);
    assert_eq!((with_files(&All, true), with_files(&Separate, false)), (Separate, All));
    assert_eq!((with_files(&Selected, true), with_files(&SelectedSeparate, false)), (SelectedSeparate, Selected));
    assert_eq!(with_files(&Body("body2".into()), true), Body("body2".into()));
}

#[test]
fn several_files_and_every_obj_go_into_one_zip() {
    let each = [BodyScope::Separate, BodyScope::SelectedSeparate];
    let one = [BodyScope::All, BodyScope::Selected, BodyScope::Body("body2".into())];
    for f in FORMATS.map(|f| f.format) {
        let flat = matches!(f, Dxf | Svg);
        assert!(each.iter().all(|s| zips(f, s) != flat), "{f:?}");
        assert!(one.iter().all(|s| zips(f, s) == (f == Obj)), "{f:?}");
    }
}

#[test]
fn the_quality_line_says_how_far_off_the_shape_is() {
    let mut s = ExportSettings::default();
    s.pick_refinement(Refinement::High);
    assert_eq!(quality_note(&s), "Up to 0.005 mm off the true shape");
    s.set_faceting(0.0, |f| &mut f.surface_deviation);
    assert_eq!(quality_note(&s), "Your own values, up to 0.0001 mm off the true shape", "as the engine gets it");
}

#[test]
fn the_info_line_names_the_unit_the_file_is_written_in() {
    let line = |format, unit| info(&ExportSettings { format, unit, ..Default::default() });
    for f in FORMATS.iter().map(|f| f.format) {
        let unit = match f {
            Stl | ThreeMf | Obj => "in",
            Glb => "m",
            _ => "mm",
        };
        assert!(line(f, "in").ends_with(&format!("(unit used: {unit})")), "{f:?}: {}", line(f, "in"));
    }
}

#[test]
fn the_colors_sent_are_the_ones_the_view_shows() {
    let mats: Vec<_> =
        (0..9).map(|i| json!({"id": format!("m{i}"), "color": format!("#{:02x}0000", i * 30)})).collect();
    let assign: serde_json::Map<_, _> = (0..9).map(|i| (format!("body{i}"), json!(format!("m{i}")))).collect();
    let doc = json!({"materials": mats, "bodyMaterial": assign}).as_object().cloned().unwrap();
    let ids: Vec<String> = (0..9).map(|i| format!("body{i}")).collect();
    let every: Vec<&str> = ids.iter().map(String::as_str).collect();
    let of = |format, scope: BodyScope, selected: &[&str]| {
        let (palette, bodies) = shown_colors(format, Some(&doc), &scope, &start(selected), &every);
        (palette.as_array().unwrap().iter().map(|p| p["color"].clone()).collect::<Vec<_>>(), bodies)
    };
    assert_eq!(of(Glb, BodyScope::All, &[]).0.len(), 9);
    assert_eq!(of(ThreeMfProject, BodyScope::Separate, &[]).0.len(), 8, "Orca takes eight filaments");
    let one = (vec![json!("#5A0000")], json!({"body3": 0}));
    assert_eq!(of(Glb, BodyScope::Body("body3".into()), &["body3"]), one);
    assert_eq!(of(ThreeMfProject, BodyScope::Selected, &["body3"]), one, "only what is exported takes a filament");
}
