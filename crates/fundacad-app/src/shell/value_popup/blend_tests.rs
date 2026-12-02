use serde_json::json;

use super::super::tools::{chip_face, chip_press, more_chips, pick_prompt, spec, value_prompt, ChipSpec, Label};
use super::*;
use crate::selection::PickKind;
use crate::tools::Target;

#[test]
fn a_fillet_shows_r_with_the_profile_and_continuity_switches_and_a_chamfer_d_alone() {
    let (fields, chip) = spec("fillet").unwrap();
    assert_eq!((fields[0].field, fields[0].label), ("radius", Label::Letter("R")));
    assert_eq!(chip, Some(ChipSpec::Profile));
    assert_eq!(more_chips("fillet"), [ChipSpec::Continuity]);
    let (fields, chip) = spec("chamfer").unwrap();
    assert_eq!((fields[0].field, fields[0].label, chip), ("distance", Label::Letter("D"), None));
    assert!(more_chips("chamfer").is_empty());
}

#[test]
fn the_profile_chip_reads_round_and_the_signed_value_off_it_and_takes_its_own_presses() {
    let f = json!({"type": "fillet", "radius": 2});
    assert_eq!(chip_face(ChipSpec::Profile, &f), ("Round".to_string(), false));
    assert_eq!(chip_face(ChipSpec::Profile, &json!({"profile": 0.5})), ("+0.500".to_string(), true));
    assert_eq!(chip_press(ChipSpec::Profile, &f), None);
}

#[test]
fn the_continuity_toggle_walks_g1_g2_and_g3_lit_off_g1() {
    let f = json!({"type": "fillet"});
    assert_eq!(chip_face(ChipSpec::Continuity, &f), ("G1".to_string(), false));
    assert_eq!(chip_press(ChipSpec::Continuity, &f), Some(("continuity", json!("G2"))));
    assert_eq!(chip_press(ChipSpec::Continuity, &json!({"continuity": "G2"})).unwrap().1, json!("G3"));
    assert_eq!(chip_press(ChipSpec::Continuity, &json!({"continuity": "G3"})).unwrap().1, json!(null));
    assert_eq!(chip_face(ChipSpec::Continuity, &json!({"continuity": "G3"})), ("G3".to_string(), true));
}

#[test]
fn the_prompt_is_fc1s_line_with_the_count_the_field_and_an_off_round_profile() {
    let f = json!({"type": "fillet", "radius": 2, "edges": [1, 2, 3, 4]});
    assert_eq!(value_prompt(&f).unwrap(), "Fillet, 4 edges · drag or type a radius · Tab · Enter · Esc");
    let c = json!({"type": "chamfer", "distance": 2, "edges": [1]});
    assert_eq!(value_prompt(&c).unwrap(), "Chamfer, 1 edge · drag or type a distance · Tab · Enter · Esc");
    let p = json!({"type": "fillet", "radius": 2, "edges": [1, 2], "profile": -0.5});
    assert_eq!(
        value_prompt(&p).unwrap(),
        "Fillet, 2 edges · drag or type a radius · profile -0.500 · Tab · Enter · Esc"
    );
    let arm = Target { field: "edges", kind: PickKind::Edge, many: true };
    assert_eq!(pick_prompt(&json!({"type": "chamfer"}), &arm).unwrap(), "Click an edge · Esc");
    assert_eq!(prompt_profile(&json!({"type": "chamfer", "profile": 0.5})), None);
}

#[test]
fn a_scrub_moves_the_profile_across_its_range_in_260_pixels_shift_four_times_finer() {
    assert_eq!(fraction_from(0.0), 0.5);
    assert!((profile_from(1.0) - 0.95).abs() < 1e-9 && (profile_from(0.0) + 0.99).abs() < 1e-9);
    assert!((profile_from(fraction_from(-0.4)) + 0.4).abs() < 1e-9);
    assert!((scrub_fraction(0.5, 130.0, false) - 1.0).abs() < 1e-9);
    assert!((scrub_fraction(0.5, 130.0, true) - 0.625).abs() < 1e-9);
    assert_eq!(scrub_fraction(0.9, -1000.0, false), 0.0);
}

#[test]
fn a_profile_inside_the_detent_snaps_to_the_round_written_as_none() {
    assert_eq!(profile_value(0.01), Value::Null);
    assert_eq!(profile_value(-0.5), json!(-0.5));
    assert_eq!(profile_value(3.0), json!(0.95));
    assert_eq!(snap_profile(f64::NAN), 0.0);
    assert_eq!(describe_profile(0.0), "circular");
    assert_eq!(describe_profile(0.95), "nearly sharp");
    assert_eq!(describe_profile(-0.5), "flatter");
}

#[test]
fn the_wheel_steps_the_profile_finer_with_shift_and_lands_on_zero_crossing_it() {
    assert!((wheel_step(0.0, true, false) - 0.05).abs() < 1e-9);
    assert!((wheel_step(0.0, false, true) + 0.01).abs() < 1e-9);
    assert_eq!(wheel_step(0.03, false, false), 0.0, "a step across zero lands on the round");
    assert_eq!(wheel_step(-0.01, true, true), 0.0);
    assert!((wheel_step(0.5, true, false) - 0.55).abs() < 1e-9);
}

#[test]
fn the_slider_reads_three_decimals_with_the_round_at_its_middle_and_the_limits_at_its_ends() {
    assert_eq!(profile_on_track(0.5), 0.0);
    assert_eq!(profile_on_track(0.0), PROFILE_MIN);
    assert_eq!(profile_on_track(1.0), PROFILE_MAX);
    assert_eq!(profile_on_track(0.75), 0.475);
    assert_eq!(profile_on_track(0.505), 0.0, "inside the detent");
}

#[test]
fn a_typed_profile_takes_a_sign_and_is_held_to_the_range_and_text_is_refused() {
    assert_eq!(typed_profile("+0.5"), Ok(0.5));
    assert_eq!(typed_profile(" -0.25 "), Ok(-0.25));
    assert_eq!(typed_profile("3"), Ok(PROFILE_MAX));
    assert_eq!(typed_profile("0.01"), Ok(0.0));
    assert!(typed_profile("abc").is_err());
    assert!(typed_profile("").is_err());
}

#[test]
fn the_profile_reads_signed_and_held_to_the_range() {
    assert_eq!(format_profile(0.0), "0");
    assert_eq!(format_profile(0.5), "+0.500");
    assert_eq!(format_profile(-2.0), "-0.990");
}

#[test]
fn the_section_runs_from_the_top_face_round_to_the_side_face_bulging_with_the_profile() {
    let mid = |p: f64| section_points(p)[11];
    let pts = section_points(0.0);
    assert_eq!((pts[0], pts[pts.len() - 1]), ((1.0, 4.0), (20.0, 23.0)));
    assert_eq!((pts[1], pts[21]), ((4.0, 4.0), (20.0, 20.0)));
    // The fuller the profile, the nearer the middle sits to the sharp corner at (20, 4).
    let corner = |(x, y): (f32, f32)| (x - 20.0).hypot(y - 4.0);
    assert!(corner(mid(0.9)) < corner(mid(0.0)) && corner(mid(0.0)) < corner(mid(-0.9)));
    assert!((corner(mid(0.0)) - 16.0 * (std::f32::consts::SQRT_2 - 1.0)).abs() < 0.05, "a quarter circle");
}
