use glam::Vec2;
use serde_json::json;

use super::config::*;

#[test]
fn the_stick_ignores_the_deadzone_and_reaches_full_speed_at_the_edge() {
    assert_eq!(stick(0.1, 0.1, 0.15), Vec2::ZERO);
    assert_eq!(stick(0.0, 0.0, 0.0), Vec2::ZERO);
    let full = stick(1.0, 0.0, 0.15);
    assert!((full.x - 1.0).abs() < 1e-6 && full.y == 0.0);
    let half = stick(0.575, 0.0, 0.15);
    assert!((half.x - 0.25).abs() < 1e-3, "squared response, {half}");
}

#[test]
fn a_diagonal_keeps_its_direction() {
    let d = stick(0.6, 0.6, 0.15);
    assert!((d.x - d.y).abs() < 1e-6 && d.x > 0.0);
}

#[test]
fn the_left_stick_pans_the_right_orbits_and_the_right_trigger_zooms_in() {
    let cfg = Config::default();
    let n = frame([1.0, 0.0, 0.0, 0.0], [0.0, 0.0], 0.5, &cfg);
    assert!((n.pan.x - 0.6).abs() < 1e-6 && n.pan.y == 0.0 && n.turn == Vec2::ZERO && n.zoom == 0.0);
    let n = frame([0.0, -1.0, 0.0, 0.0], [0.0, 0.0], 1.0, &cfg);
    assert!(n.pan.y > 0.0, "stick up is up on screen");
    let n = frame([0.0, 0.0, 1.0, 0.0], [0.0, 0.0], 1.0, &cfg);
    assert!((n.turn.x + 2.4).abs() < 1e-6 && n.turn.y == 0.0);
    let n = frame([0.0, 0.0, 0.0, 1.0], [0.0, 0.0], 1.0, &cfg);
    assert!((n.turn.y + 2.4).abs() < 1e-6, "stick down lowers the eye, as in FundaCAD 1");
    let n = frame([0.0; 4], [0.0, 1.0], 1.0, &cfg);
    assert!((n.zoom + 1.6).abs() < 1e-6, "zoom in is a negative log");
    let n = frame([0.0; 4], [1.0, 1.0], 1.0, &cfg);
    assert_eq!(n.zoom, 0.0);
    assert!(frame([0.0; 4], [0.1, 0.0], 1.0, &cfg).is_zero(), "a resting trigger is in the deadzone");
}

#[test]
fn inverting_flips_only_the_chosen_orbit_axis() {
    let cfg = Config { invert_orbit_x: true, ..Config::default() };
    let plain = frame([0.0, 0.0, 1.0, 1.0], [0.0; 2], 1.0, &Config::default());
    let flipped = frame([0.0, 0.0, 1.0, 1.0], [0.0; 2], 1.0, &cfg);
    assert_eq!(flipped.turn, Vec2::new(-plain.turn.x, plain.turn.y));
}

#[test]
fn a_held_button_runs_once() {
    assert_eq!(taps(&[false, true], &[true, true], &[]), vec![0]);
    assert_eq!(taps(&[], &[false, true], &[]), vec![1]);
    assert!(taps(&[true], &[true], &[]).is_empty());
}

#[test]
fn a_binding_is_a_key_a_command_or_nothing() {
    let key = |k: &str, ctrl, shift| Run::Key { key: k.into(), ctrl, shift };
    assert_eq!(run_of("key:Ctrl+K"), key("k", true, false));
    assert_eq!(run_of("key:Enter"), key("enter", false, false));
    assert_eq!(run_of("key:Shift+Tab"), key("tab", false, true));
    assert_eq!(run_of("undo"), Run::Command("undo"));
    assert_eq!(run_of(""), Run::Nothing);
    assert_eq!(run_of(CURSOR), Run::Nothing);
    assert_eq!(run_of("key:"), Run::Nothing);
}

#[test]
fn a_stored_config_is_repaired_field_by_field() {
    let c = Config::parse(Some(
        &json!({ "deadzone": 3, "panSens": "fast", "buttons": { "2": "fit", "6": "save", "0": 4 } }),
    ));
    assert_eq!(c.deadzone, 0.9);
    assert_eq!(c.pan_sens, Config::default().pan_sens);
    assert_eq!(c.binding(2), "fit");
    assert_eq!(c.binding(0), "key:Enter");
    assert_eq!(c.binding(6), "", "a trigger takes no binding");
    assert_eq!(Config::parse(Some(&c.to_value())), c);
}

#[test]
fn a_3d_mouse_is_not_taken_for_a_pad() {
    assert!(is_three_d_mouse("3Dconnexion SpaceMouse Wireless", None, None));
    assert!(is_three_d_mouse("Space Navigator", None, None));
    assert!(is_three_d_mouse("anything", Some(0x256f), Some(0xc635)));
    assert!(is_three_d_mouse("Logitech", Some(0x046d), Some(0xc626)));
    assert!(!is_three_d_mouse("Logitech Gamepad F310", Some(0x046d), Some(0xc21d)));
    assert!(!is_three_d_mouse("Xbox Wireless Controller", Some(0x045e), Some(0x0b13)));
}

#[test]
fn a_tap_between_frames_still_presses() {
    assert_eq!(taps(&[false, false], &[false, false], &[false, true]), vec![1]);
    assert_eq!(taps(&[true], &[true], &[true]), vec![0]);
    assert_eq!(taps(&[false], &[true], &[false]), vec![0]);
    assert!(taps(&[true], &[true], &[false]).is_empty());
}
