use super::*;
use serde_json::json;

#[test]
fn errors_and_skips_become_issues_and_a_mesh_pass_is_a_warning() {
    let result = json!({
        "featureErrors": [
            {"feature_id": "f1", "message": "no profile"},
            {"feature_id": null, "message": "the document"},
            {"feature_id": "tex", "message": "texture left plain", "code": "mesh-pass"},
        ],
        "skippedFeatures": [{"feature_id": "w1", "type": "futureWidget", "message": "unknown feature type"}],
    });
    let issues = of_result(result.as_object().unwrap());
    let short: Vec<(&str, bool)> = issues.iter().map(|i| (i.feature_id.as_str(), i.warning)).collect();
    assert_eq!(short, [("f1", false), ("tex", true), ("w1", true)]);
    assert_eq!(issues[0].message, "no profile");
    assert_eq!(issues[2].message, t("feature.note.unknownType"));
}

#[test]
fn a_failure_replaces_what_its_feature_had() {
    let mut issues = vec![FeatureIssue { feature_id: "f1".into(), message: "old".into(), warning: true, note: true }];
    failed(&mut issues, "f1", "boom");
    assert_eq!(issues, [FeatureIssue { feature_id: "f1".into(), message: "boom".into(), warning: false, note: false }]);
}

#[test]
fn an_advisory_with_a_reason_is_a_note_and_a_failed_feature_has_none() {
    let result = json!({
        "featureErrors": [{"feature_id": "cut", "message": "no profile"}],
        "diagnostics": [
            {"feature_id": "cut", "reason": "sealed a void"},
            {"feature_id": "rim", "reason": "matched loosely", "lossy": true},
            {"feature_id": "rim", "reason": "the fillet runs past by 0.4 mm", "code": "z"},
            {"feature_id": "web", "reason": "first"},
            {"feature_id": "web", "reason": "second"},
            {"feature_id": "two", "reason": "one line left out", "code": "a"},
            {"feature_id": "two", "reason": "a match was loose", "lossy": true},
            {"feature_id": "two", "reason": "a hole filled", "code": "b"},
            {"feature_id": "two", "reason": "a hole filled", "code": "b"},
            {"feature_id": "seal", "reason": "sealed a void"},
            {"feature_id": "seal", "reason": "broke through the top", "code": "c"},
            {"feature_id": "bare"},
            {"reason": "the document"},
        ],
    });
    let issues = of_result(result.as_object().unwrap());
    let note = |id: &str, message: &str| FeatureIssue {
        feature_id: id.into(),
        message: message.into(),
        warning: true,
        note: true,
    };
    assert_eq!(
        issues,
        [
            FeatureIssue { feature_id: "cut".into(), message: "no profile".into(), warning: false, note: false },
            note("rim", "the fillet runs past by 0.4 mm"),
            note("web", "first"),
            note("two", "one line left out\na hole filled"),
            note("seal", "sealed a void\nbroke through the top"),
        ]
    );
    assert!(of_result(json!({}).as_object().unwrap()).is_empty());
}

#[test]
fn a_wall_or_patch_note_is_said_in_every_language() {
    let notes = [
        ("wallFillsHole", "tool.rib.fillsHole", "The wall fills a hole it passes over"),
        ("wallLeavesLineOut", "tool.rib.leavesLineOut", "A line has no floor under it and makes no wall"),
        ("wallLineInside", "tool.rib.lineInside", "A line lies inside the part, there is nothing to fill"),
        (
            "wallStopsShort",
            "tool.rib.stopsShort",
            "Depth ends above the floor under a line, so that line makes no wall",
        ),
        (
            "patchStaysOpen",
            "feature.note.patchStaysOpen",
            "The body is still an open surface, close its other gaps too",
        ),
    ];
    for (code, key, english) in notes {
        let result = json!({ "diagnostics": [{"feature_id": "f3", "reason": "From the engine.", "code": code}] });
        let issues = of_result(result.as_object().unwrap());
        assert_eq!(issues, [FeatureIssue { feature_id: "f3".into(), message: t(key), warning: true, note: true }]);
        let said: std::collections::BTreeSet<String> = ["en", "de", "es", "fr", "ja", "zh-CN"]
            .into_iter()
            .map(|locale| crate::i18n::Catalog::new(locale, None).text(key, &[]))
            .collect();
        assert_eq!(said.len(), 6, "{key}");
        assert!(said.contains(english), "{key}");
    }
}

#[test]
fn a_patch_note_counts_the_edges_it_misses_on_its_own_step() {
    let miss = |id: &str, at: i32| json!({"feature_id": id, "reason": format!("at {at}"), "code": "patchMisses"});
    let result = json!({ "diagnostics": [miss("p", 1), miss("p", 2), miss("q", 3)] });
    let notes: Vec<String> = of_result(result.as_object().unwrap()).into_iter().map(|i| i.message).collect();
    assert_eq!(notes, [1, 2].map(|n| tr!("feature.note.patchMisses", n = 3 - n)));
    assert!(notes[0].contains("2 edges") && notes[1].contains("1 edge "), "{notes:?}");
}

#[test]
fn a_blend_that_runs_past_a_face_is_said_with_the_size_that_fits() {
    let past = "runs past a face beside the edge through (1, 2, 3) on Body 1, so it cuts that corner off instead of \
                resting on both faces.";
    let said = |reason: String| {
        let result = json!({ "diagnostics": [{"feature_id": "f", "reason": reason, "code": "blendOverrun"}] });
        of_result(result.as_object().unwrap()).remove(0).message
    };
    let reason = "the rounds meet in a crease at 2 corners of Body 1, by (1, 2, 3).";
    let result = json!({ "diagnostics": [{"feature_id": "f", "reason": reason, "code": "blendCrease"}] });
    let crease = of_result(result.as_object().unwrap()).remove(0).message;
    assert_eq!(crease, "The rounds meet in a crease at 2 corners");
    let fillet = "The fillet runs past a face next to its edge and cuts that corner off";
    assert_eq!(said(format!("at 6mm the fillet {past}")), format!("{fillet}."));
    let fits = said(format!("at 6mm the fillet {past} A fillet that rests on both fits up to 4.99mm."));
    assert_eq!(fits, format!("{fillet}. Up to 4.99 mm it fits."));
    let pair = said(format!(
        "at 6mm the chamfer {past} A chamfer that rests on both fits up to 3.99mm with distance 2 at 9.97mm."
    ));
    assert_eq!(
        pair,
        "The chamfer runs past a face next to its edge and cuts that corner off. Up to 3.99 mm, distance 2 9.97 mm, it \
         fits."
    );
}

#[gpui::test]
fn notes_are_worded_again_when_the_language_changes(app: &mut gpui::TestAppContext) {
    use gpui::AppContext as _;
    let result = json!({
        "skippedFeatures": [{"feature_id": "w1", "type": "futureWidget", "message": "unknown feature type"}],
        "diagnostics": [{"feature_id": "tx", "code": "fontMissing", "reason": "the font \"Nope\" is not here"}],
    });
    let v = app.new(|_| crate::viewport::Viewport::new());
    app.update(|cx| {
        v.update(cx, |v, cx| {
            v.issues_built(result.as_object().unwrap(), None, cx);
            v.issue_failed("s1", "Shell: thickness must not be 0 (got 0)");
            v.show_failure("Shell: thickness must not be 0 (got 0)");
            let said = |v: &crate::viewport::Viewport| {
                let mut all: Vec<String> = v.issues.iter().map(|i| i.message.clone()).collect();
                all.extend(v.message.clone());
                all
            };
            let english = said(v);
            crate::i18n::speak("de");
            v.reword_issues(cx);
            let german = said(v);
            assert_eq!(german.len(), 4);
            assert!(german.iter().zip(&english).all(|(a, b)| a != b), "{german:?}");
            assert_eq!(german[2], t("tool.refused.wallZero"));
            assert_eq!(german[3], german[2]);
        })
    });
}

#[test]
fn an_option_of_a_newer_build_is_named_in_the_apps_words() {
    let result = json!({"diagnostics": [{"feature_id": "f1", "code": "unknownOption", "lossy": false,
        "reason": "this FundaCAD does not know the value \"G4\" of \"continuity\" and builds with G1 instead"}]});
    let issues = of_result(result.as_object().unwrap());
    assert_eq!(issues[0].message, tr!("feature.note.unknownOption", value = "G4"));
}
