use serde_json::json;

use super::*;

fn v(sf: Option<f64>) -> Verdict {
    verdict(sf, None, SAFE_MARGIN, false)
}

#[test]
fn about_factor_rounds_down_a_margin_and_up_an_overload() {
    assert_eq!(about_factor(2.37, true), "2.3");
    assert_eq!(about_factor(2.31, false), "2.4");
    assert_eq!(about_factor(99., true), "99");
    assert_eq!(about_factor(0.3, true), "0.3");
    assert_eq!(about_factor(150., true), "more than 100");
    assert_eq!(about_factor(f64::INFINITY, true), "more than 100");
    assert_eq!(about_factor(0., true), "0");
}

#[test]
fn a_factor_of_one_and_a_half_or_more_holds() {
    let r = v(Some(3.27));
    assert_eq!(r.level, Level::Holds);
    assert_eq!(r.headline, "Holds, about 3.2x safe.");
    assert_eq!(r.detail, None);
}

#[test]
fn a_factor_under_the_margin_is_marginal() {
    let r = v(Some(1.2));
    assert_eq!(r.level, Level::Marginal);
    assert_eq!(r.headline, "Holds, but only about 1.2x safe, keep about 1.5x.");
}

#[test]
fn a_factor_under_one_fails_in_percent_then_as_a_factor() {
    let r = v(Some(0.8));
    assert_eq!(r.level, Level::Fails);
    assert_eq!(r.headline, "Likely to fail.");
    assert_eq!(r.detail.as_deref(), Some("The load is about 25% more than it can take."));
    let r = v(Some(0.2));
    assert_eq!(r.detail.as_deref(), Some("The load is about 5x what it can take."));
    let r = v(Some(0.001));
    assert_eq!(r.detail.as_deref(), Some("The load is more than 100x what it can take."));
}

#[test]
fn no_safety_factor_is_no_stress() {
    assert_eq!(v(None).level, Level::None);
    assert_eq!(v(Some(f64::NAN)).headline, "Nothing is stressed, check the loads.");
}

#[test]
fn a_peak_at_a_corner_is_a_rough_reading() {
    let r = verdict(Some(0.9), Some(PeakPlace::Corner), SAFE_MARGIN, false);
    assert_eq!(r.headline, "Likely to fail at a sharp inside corner, by a rough reading.");
    let r = verdict(Some(4.), Some(PeakPlace::Support), SAFE_MARGIN, true);
    assert_eq!(r.headline, "Holds by a rough reading, about 4x safe.");
    assert_eq!(
        r.detail.as_deref(),
        Some("Weakest at the marked edge of a support. The number there is rough, so read the color a little away from it.")
    );
}

#[test]
fn the_peak_place_is_read_off_the_warnings() {
    let w = |s: &str| vec![s.to_string()];
    assert_eq!(peak_place(&w("the peak stress is at a sharp inside corner, near (1, 2, 3)")), Some(PeakPlace::Corner));
    assert_eq!(peak_place(&w("the peak stress is where a fixed support ends, so")), Some(PeakPlace::Support));
    assert_eq!(peak_place(&w("something else")), None);
}

#[test]
fn the_bend_note_reads_the_largest_deflection() {
    assert_eq!(deflection_note(Some(0.1234), Unit::Mm, None).as_deref(), Some("Bends at most 0.123 mm."));
    assert_eq!(
        deflection_note(Some(2.), Unit::Mm, Some(1.)).as_deref(),
        Some("Bends at most 2 mm, drawn at true size.")
    );
    assert_eq!(
        deflection_note(Some(2.), Unit::Mm, Some(37.4)).as_deref(),
        Some("Bends at most 2 mm, drawn 37x larger.")
    );
    assert_eq!(deflection_note(None, Unit::Mm, None), None);
}

#[test]
fn a_result_reads_as_key_rows_and_details() {
    let r = json!({
        "body": "body1", "name": "Bracket",
        "material": {"name": "PLA", "E": 3500, "nu": 0.36, "yield": 50, "density": 1.24},
        "mesh": {"nodes": 900, "elements": 3000, "size": 2.5},
        "maxVonMises": {"value": 62.5, "at": [70, 0, 57.5], "face": 3},
        "maxDisplacement": {"value": 0.25, "at": [70, 0, 60], "vector": [0, 0, -0.25]},
        "safetyFactor": 0.8,
        "applied": [0, 0, -30], "weight": [0, 0, -0.5], "reaction": [0, 0, 30.5],
        "reactions": [[0, 0, 20], [0, 0, 10.5]],
        "warnings": ["the peak stress is at a sharp inside corner, near x"],
        "errors": [{"message": "fillet too big", "feature_id": "f3"}]
    });
    let view = format_result(r.as_object().unwrap(), Unit::Mm, &[SupportKind::Fixed, SupportKind::Pinned]);
    assert_eq!(
        view.rows,
        [
            ("Safety factor".to_string(), "0.8".to_string()),
            ("Peak stress".into(), "62.5 MPa".into()),
            ("Max deflection".into(), "0.25 mm".into()),
        ]
    );
    assert!(view.yields);
    assert_eq!(view.peak_place, Some(PeakPlace::Corner));
    let details: Vec<&str> = view.details.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(
        details,
        [
            "Material",
            "Peak at",
            "Deflection at",
            "Yield",
            "Weight",
            "Applied",
            "Reaction",
            "Support 1, fixed",
            "Support 2, pinned",
            "Mesh"
        ]
    );
    assert_eq!(view.details[1].1, "70, 0, 57.5 mm");
    assert_eq!(view.details[9].1, "3000 elements, 2.5 mm");
    assert_eq!(view.warnings.last().map(String::as_str), Some("f3: fillet too big"));
}

#[test]
fn no_safety_factor_reads_as_no_stress() {
    let r = json!({"safetyFactor": null, "maxVonMises": {"value": 0}});
    let view = format_result(r.as_object().unwrap(), Unit::Mm, &[]);
    assert_eq!(view.rows[0].1, "none, no stress");
    assert!(!view.yields);
}

#[test]
fn a_refusal_names_rows_as_the_panel_does() {
    assert_eq!(
        panel_message("support 1 (supports[0].faces[1]) picks a face of body2"),
        "Support 1 picks a face of body2"
    );
    assert_eq!(panel_message("load 2 (loads[1]) has no faces"), "Load 2 has no faces");
    assert_eq!(
        panel_message("the radius of supports[0].spots[1] of support 1 (supports[0]) must be above 0"),
        "The radius of spot 2 of Support 1 must be above 0"
    );
    assert_eq!(panel_message("download 3 (loads[2]) stays"), "Download 3 (loads[2]) stays");
}

#[test]
fn warnings_read_in_plain_words() {
    assert_eq!(
        plain_warning("the peak stress is where a fixed face ends, stress at a sharp inside corner"),
        "The peak is where a fixed face ends. Stress there grows as the mesh gets finer, so read the color a little away from it."
    );
    assert_eq!(
        plain_warning("3 of the fixed faces got no elements, they are narrower"),
        "3 of the fixed faces are too narrow for the mesh and hold nothing. Set a smaller Mesh size under More options."
    );
    assert_eq!(
        plain_warning("spot 1 of load 1 (loads[0]) (radius 0.5 mm) is smaller than the elements"),
        "Spot 1 of Load 1 is tiny next to the mesh, so the stress right at it is rough. Set a smaller Mesh size under More options."
    );
    assert_eq!(
        plain_warning("load 2 (loads[1]) is only on fixed faces"),
        "Load 2 is only on fixed faces, so it does nothing to the part."
    );
    assert!(plain_warning("printed parts are weaker across their layers than these").starts_with("A printed part"));
    assert_eq!(
        plain_warning(
            "the peak stress moved by 12% with the last refinement, so it may not have settled yet, allowing more elements reads it more closely"
        ),
        "The peak moved by 12% with the last pass, so it may not have settled yet."
    );
    assert_eq!(plain_warning("something new happened"), "Something new happened.");
}

#[test]
fn a_warning_leaves_no_english_word_in_another_language() {
    crate::i18n::speak("de");
    assert_eq!(
        plain_warning("2 of the held faces got no elements, they are narrower than the element size and hold nothing"),
        "2 der gehaltenen Flächen sind zu schmal für das Netz und halten nichts. Stellen Sie unter „Weitere Optionen“ eine kleinere Netzgröße ein."
    );
    assert!(plain_warning("the peak stress is where a slider face ends, stress at").contains("eine gleitende Fläche"));
    assert!(plain_warning(
        "spot 2 of support 1 (supports[0]) (radius 0.500 mm) is smaller than the elements (2.000 mm)"
    )
    .starts_with("Stelle 2 von Halterung 1 ist winzig"));
}

#[test]
fn the_weak_spot_pin_says_how_safe_or_how_far_over() {
    assert_eq!(weak_spot_label(None), "Weakest");
    assert_eq!(weak_spot_label(Some(f64::INFINITY)), "Weakest");
    assert_eq!(weak_spot_label(Some(3.47)), "Weakest, 3.4x safe");
    assert_eq!(weak_spot_label(Some(0.8)), "Weakest, 25% over");
    assert_eq!(weak_spot_label(Some(0.25)), "Weakest, 4x over");
}

#[test]
fn a_probe_reads_stress_in_mpa_and_deflection_in_the_unit() {
    assert_eq!(probe_label(12.3456, None, Unit::Mm), "12.35 MPa");
    assert_eq!(probe_label(0.5, Some(0.25), Unit::Mm), "0.5 MPa, 0.25 mm");
}

#[test]
fn the_verdict_points_at_the_marked_spot_while_its_pin_shows() {
    let marked = verdict(Some(3.), None, SAFE_MARGIN, true);
    assert_eq!(marked.detail.as_deref(), Some("Weakest at the marked spot."));
    assert_eq!(verdict(Some(3.), None, SAFE_MARGIN, false).detail, None);
}

#[test]
fn a_full_width_stop_ends_a_sentence() {
    assert_eq!(sentence("面を選んでください。"), "面を選んでください。");
    assert_eq!(sentence("请选择面！"), "请选择面！");
    assert_eq!(sentence("pick a face"), "Pick a face.");
}
