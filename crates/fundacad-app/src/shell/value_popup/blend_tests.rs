use serde_json::json;

use super::super::tools::{chip_face, chip_press, more_chips, pick_prompt, spec, value_prompt, ChipSpec, Label};
use super::*;
use crate::selection::PickKind;
use crate::tools::Target;

#[test]
fn a_fillet_names_its_radius_with_the_profile_and_continuity_switches_and_a_chamfer_its_distance_alone() {
    let (fields, chip) = spec("fillet").unwrap();
    assert_eq!((fields[0].field, fields[0].label), ("radius", Label::Key("field.radius")));
    assert_eq!(chip, Some(ChipSpec::Profile));
    assert_eq!(more_chips("fillet"), [ChipSpec::Continuity]);
    let (fields, chip) = spec("chamfer").unwrap();
    assert_eq!((fields[0].field, fields[0].label, chip), ("distance", Label::Key("field.distance"), None));
    assert!(more_chips("chamfer").is_empty());
}

#[test]
fn the_profile_chip_reads_round_and_its_0_to_1_value_off_it_and_takes_its_own_presses() {
    let f = json!({"type": "fillet", "radius": 2});
    assert_eq!(chip_face(ChipSpec::Profile, &f), ("Round".to_string(), false));
    assert_eq!(chip_face(ChipSpec::Profile, &json!({"profile": -0.5})), ("0.25".to_string(), true));
    assert_eq!(chip_face(ChipSpec::Profile, &json!({"profile": -1.0})), ("0".to_string(), true));
    assert_eq!(chip_face(ChipSpec::Profile, &json!({"profile": 1.0})), ("1".to_string(), true));
    assert_eq!(chip_press(ChipSpec::Profile, &f), None);
}

#[test]
fn the_continuity_chip_reads_its_level_lit_off_g1_and_takes_its_own_presses() {
    let f = json!({"type": "fillet"});
    assert_eq!(chip_face(ChipSpec::Continuity, &f), ("G1".to_string(), false));
    assert_eq!(chip_face(ChipSpec::Continuity, &json!({"continuity": "G3"})), ("G3".to_string(), true));
    assert_eq!(chip_press(ChipSpec::Continuity, &f), None);
}

#[test]
fn the_prompt_is_fc1s_line_with_the_count_the_field_and_an_off_round_profile() {
    let f = json!({"type": "fillet", "radius": 2, "edges": [1, 2, 3, 4]});
    assert_eq!(value_prompt(&f, false).unwrap(), "Fillet, 4 edges · drag or type a radius · Tab · Enter · Esc");
    let c = json!({"type": "chamfer", "distance": 2, "edges": [1]});
    assert_eq!(value_prompt(&c, false).unwrap(), "Chamfer, 1 edge · drag or type a distance · Tab · Enter · Esc");
    let p = json!({"type": "fillet", "radius": 2, "edges": [1, 2], "profile": -0.5});
    assert_eq!(
        value_prompt(&p, false).unwrap(),
        "Fillet, 2 edges · drag or type a radius · profile 0.25 · Tab · Enter · Esc"
    );
    let arm = Target { field: "edges", kind: PickKind::Edge, many: true };
    assert_eq!(pick_prompt(&json!({"type": "chamfer"}), &arm).unwrap(), "Click an edge · Esc");
    assert_eq!(prompt_profile(&json!({"type": "chamfer", "profile": 0.5})), None);
}

#[test]
fn touch_prompt_for_both_blends_guides_picking_then_sizing() {
    let arm = Target { field: "edges", kind: PickKind::Edge, many: true };
    gpui::note_pointer(gpui::PointerKind::Pen);
    let prompts = ["fillet", "chamfer"].map(|kind| {
        let f = json!({"type": kind});
        (pick_prompt(&f, &arm), value_prompt(&f, false))
    });
    gpui::note_pointer(gpui::PointerKind::Mouse);
    for (pick, size) in prompts {
        assert_eq!(pick.as_deref(), Some("Tap an edge"));
        assert_eq!(size.as_deref(), Some("Drag the handle · Tap the value to edit"));
    }
}

#[test]
fn a_scrub_moves_the_profile_across_its_range_in_260_pixels_shift_four_times_finer() {
    assert_eq!(fraction_from(0.0), 0.5);
    assert_eq!(fraction_from(-1.0), 0.0);
    assert_eq!(fraction_from(1.0), 1.0);
    assert_eq!(fraction_from(0.4), 0.7);
    assert!((profile_from(1.0) - 1.0).abs() < 1e-9 && (profile_from(0.0) + 1.0).abs() < 1e-9);
    assert!(profile_from(0.5).abs() < 1e-9);
    assert!((profile_from(fraction_from(-0.4)) + 0.4).abs() < 1e-9);
    assert!((scrub_fraction(0.5, 130.0, false) - 1.0).abs() < 1e-9);
    assert!((scrub_fraction(0.5, 130.0, true) - 0.625).abs() < 1e-9);
    assert_eq!(scrub_fraction(0.9, -1000.0, false), 0.0);
}

#[test]
fn a_profile_inside_a_detent_snaps_to_it_the_round_written_as_none() {
    assert_eq!(profile_value(-0.005), Value::Null);
    assert_eq!(profile_value(0.015), Value::Null);
    assert_eq!(profile_value(-0.5), json!(-0.5));
    assert_eq!(profile_value(-0.995), json!(-1.0));
    assert_eq!(profile_value(0.995), json!(1.0));
    assert_eq!(profile_value(3.0), json!(1.0));
    assert_eq!(profile_value(-3.0), json!(-1.0));
    assert_eq!(profile_value(-0.123456), json!(-0.12));
    assert_eq!(profile_value(0.333), json!(0.34));
    assert_eq!(snap_profile(f64::NAN), 0.0);
    assert_eq!(describe_profile(0.0), "round");
    assert_eq!(describe_profile(-1.0), "chamfer");
    assert_eq!(describe_profile(1.0), "sharp");
    assert_eq!(describe_profile(-0.95), "nearly a chamfer");
    assert_eq!(describe_profile(-0.5), "flatter");
    assert_eq!(describe_profile(0.5), "sharper");
    assert_eq!(describe_profile(0.95), "nearly sharp");
}

#[test]
fn the_wheel_steps_the_shown_profile_finer_with_shift_held_to_the_range() {
    assert!((wheel_step(-0.5, true, false) + 0.4).abs() < 1e-9);
    assert!((wheel_step(-0.5, false, true) + 0.52).abs() < 1e-9);
    assert!((wheel_step(0.0, true, false) - 0.1).abs() < 1e-9);
    assert_eq!(wheel_step(-0.98, false, false), -1.0);
    assert_eq!(wheel_step(0.98, true, false), 1.0);
    assert_eq!(wheel_step(-0.3333, true, true), -0.32);
}

#[test]
fn the_slider_reads_two_decimals_from_the_chamfer_through_the_round_to_sharp() {
    assert_eq!(profile_on_track(1.0), PROFILE_MAX);
    assert_eq!(profile_on_track(0.0), PROFILE_MIN);
    assert_eq!(profile_on_track(0.5), 0.0);
    assert!((profile_on_track(0.75) - 0.5).abs() < 1e-9);
    assert!((profile_on_track(0.333) + 0.34).abs() < 1e-9);
    assert_eq!(profile_on_track(0.52), 0.0, "caught on the round");
    assert!((profile_on_track(0.54) - 0.08).abs() < 1e-9);
    assert_eq!(profile_on_track(0.999), PROFILE_MAX, "inside the detent");
}

#[test]
fn a_typed_profile_runs_0_to_1_and_the_rest_is_refused() {
    assert_eq!(typed_profile("0.5"), Ok(0.0));
    assert_eq!(typed_profile(" 0.25 "), Ok(-0.5));
    assert_eq!(typed_profile("0"), Ok(-1.0));
    assert_eq!(typed_profile("1"), Ok(1.0));
    assert_eq!(typed_profile("0.49"), Ok(-0.02));
    assert!(typed_profile("3").is_err());
    assert!(typed_profile("-0.2").is_err());
    assert!(typed_profile("abc").is_err());
    assert!(typed_profile("").is_err());
}

#[test]
fn the_profile_reads_0_to_1_on_two_decimals_at_most() {
    assert_eq!(format_profile(0.0), "0.5");
    assert_eq!(format_profile(-1.0), "0");
    assert_eq!(format_profile(1.0), "1");
    assert_eq!(format_profile(-0.5), "0.25");
    assert_eq!(format_profile(-0.333), "0.33");
    assert_eq!(format_profile(-2.0), "0");
    assert_eq!(format_profile(0.5), "0.75");
    assert_eq!(format_profile(3.0), "1");
}

#[test]
fn the_whole_range_sweeps_without_a_gap_or_a_stop() {
    let mut last = -1.0;
    for i in 0..=1000 {
        let t = i as f64 / 1000.0;
        let p = profile_on_track(t);
        assert!(p >= last - 1e-12 && (PROFILE_MIN..=PROFILE_MAX).contains(&p), "{t}: {p}");
        assert!((fraction_from(p) - t).abs() <= 0.031, "{t}: {p}");
        last = p;
    }
    assert_eq!(last, PROFILE_MAX);
}

#[test]
fn the_presets_run_chamfer_to_sharp_the_round_at_the_middle() {
    let shown: Vec<String> = PANEL.iter().map(|(_, p)| format_profile(*p)).collect();
    assert_eq!(shown, ["0", "0.13", "0.3", "0.5", "1"]);
}

#[test]
fn the_section_runs_from_the_top_face_round_to_the_side_face_bulging_with_the_profile() {
    let mid = |p: f64| section_points(p)[11];
    let pts = section_points(0.0);
    assert_eq!((pts[0], pts[pts.len() - 1]), ((1.0, 4.0), (20.0, 23.0)));
    assert_eq!((pts[1], pts[21]), ((4.0, 4.0), (20.0, 20.0)));
    // The rounder the profile, the nearer the middle sits to the sharp corner at (20, 4), the chamfer on the chord.
    let corner = |(x, y): (f32, f32)| (x - 20.0).hypot(y - 4.0);
    assert!(corner(mid(0.0)) < corner(mid(-0.5)) && corner(mid(-0.5)) < corner(mid(-1.0)));
    assert!(corner(mid(1.0)) < corner(mid(0.5)) && corner(mid(0.5)) < corner(mid(0.0)));
    assert!((corner(mid(-1.0)) - 8.0 * std::f32::consts::SQRT_2).abs() < 0.05, "the chord");
    assert!((corner(mid(0.0)) - 16.0 * (std::f32::consts::SQRT_2 - 1.0)).abs() < 0.05, "a quarter circle");
}

#[test]
fn only_the_chamfer_end_leaves_continuity_out() {
    assert!(is_flat(&json!({"type": "fillet", "profile": -1})));
    assert!(!is_flat(&json!({"type": "fillet", "profile": -0.99})));
    assert!(!is_flat(&json!({"type": "fillet"})));
}
