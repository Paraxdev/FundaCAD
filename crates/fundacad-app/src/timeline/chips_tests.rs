use serde_json::json;

use super::{marks, tooltip, Marks, HINT};
use crate::timeline::fixture::doc;
use crate::timeline::{features, ops};
use crate::viewport::FeatureIssue;

fn issue(id: &str, message: &str, warning: bool, note: bool) -> FeatureIssue {
    FeatureIssue { feature_id: id.into(), message: message.into(), warning, note }
}

#[test]
fn a_clean_document_has_only_its_suppression() {
    let d = doc();
    let m = marks(&d, &[]);
    assert_eq!(m.len(), 7);
    assert!(m[..6].iter().all(|m| *m == Marks::default()));
    assert_eq!(m[6], Marks { suppressed: true, ..Marks::default() });
}

#[test]
fn an_error_wins_over_a_warning_of_the_same_step() {
    let d = doc();
    let issues = [
        issue("bore", "the cut misses the body", false, false),
        issue("bore", "faces left plain", true, false),
        issue("round", "the radius runs past the edge by 0.4 mm", true, true),
        issue("lid", "texture left plain", true, false),
    ];
    let m = marks(&d, &issues);
    assert_eq!(m[3], Marks { failed: Some("the cut misses the body".into()), ..Marks::default() });
    assert_eq!(
        m[4],
        Marks { warning: Some("the radius runs past the edge by 0.4 mm".into()), advisory: true, ..Marks::default() }
    );
    assert_eq!(m[5], Marks { warning: Some("texture left plain".into()), ..Marks::default() });
}

#[test]
fn an_import_shows_its_file_and_a_step_its_note() {
    let mut d = doc();
    d["features"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": "imp", "type": "import", "source": "C:\\parts\\clip.step"}));
    d["features"].as_array_mut().unwrap().push(json!({"id": "imp2", "type": "import", "source": "parts/rail.stl"}));
    d["features"].as_array_mut().unwrap().push(json!({"id": "imp3", "type": "import"}));
    ops::set_note(&mut d, "pad", "check the draft").unwrap();
    let m = marks(&d, &[]);
    assert_eq!(m[7].file.as_deref(), Some("clip.step"));
    assert_eq!(m[8].file.as_deref(), Some("rail.stl"));
    assert_eq!(m[9].file, None);
    assert_eq!(m[1], Marks { note: Some("check the draft".into()), ..Marks::default() });
}

#[test]
fn a_condition_of_0_marks_the_step_off() {
    let mut d = doc();
    d["features"][1]["activeWhen"] = json!(0);
    d["features"][3]["activeWhen"] = json!("h");
    d["features"][4]["activeWhen"] = json!(1);
    let off = |d: &serde_json::Map<String, serde_json::Value>| -> Vec<bool> {
        marks(d, &[]).into_iter().map(|m| m.off).collect()
    };
    assert_eq!(off(&d), [false, true, false, false, false, false, false]);
    d["parameters"]["h"] = json!(0.0);
    assert_eq!(off(&d), [false, true, false, true, false, false, false]);
}

#[test]
fn the_tooltip_reads_place_and_type_then_each_mark() {
    let d = doc();
    let all = features(&d);
    let tip = |i: usize, m: &Marks| {
        tooltip(all[i], i, m).strip_suffix(&format!("\n{}", crate::i18n::t(HINT))).map(str::to_owned)
    };
    assert_eq!(tooltip(all[1], 1, &Marks::default()), "2 · Extrude\nclick to select · right-click for more");
    let full = Marks {
        failed: Some("no profile".into()),
        warning: Some("ignored".into()),
        advisory: false,
        suppressed: true,
        off: true,
        file: Some("clip.step".into()),
        note: Some("ask Ana".into()),
        unbuilt: true,
    };
    assert_eq!(
        tip(0, &full).as_deref(),
        Some("1 · Sketch\nOutline\nFile: clip.step\nFailed: no profile\nSuppressed\nSwitched off: its Active when condition is 0\nYour note: ask Ana")
    );
    let advisory = Marks { warning: Some("sealed a void".into()), advisory: true, ..Marks::default() };
    assert_eq!(tip(3, &advisory).as_deref(), Some("4 · Extrude\nNote: sealed a void"));
    let two = Marks { warning: Some("one left out\na hole filled".into()), advisory: true, ..Marks::default() };
    assert_eq!(tip(3, &two).as_deref(), Some("4 · Extrude\nNote: one left out\nNote: a hole filled"));
    let warned = Marks { warning: Some("faces left plain".into()), ..Marks::default() };
    assert_eq!(tip(3, &warned).as_deref(), Some("4 · Extrude\nWarning: faces left plain"));
    let stopped = Marks { unbuilt: true, ..Marks::default() };
    assert_eq!(tip(1, &stopped).as_deref(), Some("2 · Extrude\nNot built, the build was canceled before this step"));
}
