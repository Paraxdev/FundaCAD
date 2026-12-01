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
fn the_profile_chip_reads_round_and_steps_through_fc1s_presets_back_to_no_profile() {
    let mut f = json!({"type": "fillet", "radius": 2});
    assert_eq!(chip_face(ChipSpec::Profile, &f), ("Round".to_string(), false));
    let mut seen = Vec::new();
    for _ in 0..5 {
        let (field, v) = chip_press(ChipSpec::Profile, &f);
        assert_eq!(field, "profile");
        seen.push(v.clone());
        f["profile"] = v;
    }
    assert_eq!(seen, [json!(0.5), json!(0.9), json!(-0.9), json!(-0.5), json!(null)]);
    assert_eq!(chip_face(ChipSpec::Profile, &json!({"profile": 0.5})), ("+0.500".to_string(), true));
    assert_eq!(chip_press(ChipSpec::Profile, &json!({"profile": 0.37})).1, json!(null));
}

#[test]
fn the_continuity_toggle_walks_g1_g2_and_g3_lit_off_g1() {
    let f = json!({"type": "fillet"});
    assert_eq!(chip_face(ChipSpec::Continuity, &f), ("G1".to_string(), false));
    assert_eq!(chip_press(ChipSpec::Continuity, &f), ("continuity", json!("G2")));
    assert_eq!(chip_press(ChipSpec::Continuity, &json!({"continuity": "G2"})).1, json!("G3"));
    assert_eq!(chip_press(ChipSpec::Continuity, &json!({"continuity": "G3"})).1, json!(null));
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
