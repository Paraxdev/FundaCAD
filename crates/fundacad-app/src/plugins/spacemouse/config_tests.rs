use glam::Vec2;
use serde_json::json;

use super::config::*;

fn camera() -> Config {
    Config { mode: Mode::Camera, cross_axis_percent: 0.0, ..Config::default() }
}

#[test]
fn the_deadzone_drops_jitter() {
    let m = Motion { tx: 20.0, rz: -30.0, ..Default::default() };
    let out = filter_motion(&m, &Config { cross_axis_percent: 0.0, ..Config::default() });
    assert_eq!(out, Motion { rz: -30.0, ..Default::default() });
}

#[test]
fn the_cross_axis_filter_keeps_the_strongest_axis_only() {
    let m = Motion { rx: 400.0, ty: 60.0, tz: 120.0, ..Default::default() };
    let out = filter_motion(&m, &Config::default());
    assert_eq!(out, Motion { rx: 400.0, tz: 120.0, ..Default::default() });
    assert_eq!(suppressed(&m, &Config::default()), vec![Axis::Ty]);
}

#[test]
fn a_garbled_cross_axis_cannot_silence_the_puck() {
    let cfg = Config::parse(Some(&json!({ "crossAxisPercent": 400 })));
    assert_eq!(cfg.cross_axis_percent, 90.0);
    let m = Motion { tx: 300.0, ty: 290.0, ..Default::default() };
    assert_eq!(filter_motion(&m, &cfg).tx, 300.0);
}

#[test]
fn every_action_keeps_a_binding_when_the_stored_one_is_partial() {
    let cfg =
        Config::parse(Some(&json!({ "bind": { "zoom": { "src": "rx", "invert": true }, "panX": { "src": "zz" } } })));
    assert_eq!(cfg.binding(Action::Zoom), Binding { src: Axis::Rx, invert: true });
    assert_eq!(cfg.binding(Action::PanX), Binding { src: Axis::Tx, invert: false });
    assert_eq!(cfg.binding(Action::OrbitAz), Binding { src: Axis::Rz, invert: true });
}

#[test]
fn settings_round_trip_in_fundacad_1s_keys() {
    let mut cfg = Config { mode: Mode::Camera, pan_percent: 150.0, deadzone: 40.0, ..Config::default() };
    cfg.set_binding(Action::Zoom, Binding { src: Axis::Tz, invert: true });
    let v = cfg.to_value();
    assert_eq!(v["mode"], "camera");
    assert_eq!(v["bind"]["zoom"], json!({ "src": "tz", "invert": true }));
    assert_eq!(Config::parse(Some(&v)), cfg);
}

#[test]
fn camera_mode_maps_each_axis_to_its_motion() {
    let cfg = camera();
    let n = frame(&Motion { tx: 100.0, ..Default::default() }, 0.0, 10.0, &cfg);
    assert!(n.pan.x > 0.0 && n.pan.y == 0.0 && n.zoom == 0.0 && n.turn == Vec2::ZERO);
    let n = frame(&Motion { tz: 100.0, ..Default::default() }, 0.0, 10.0, &cfg);
    assert!(n.pan.y < 0.0 && n.pan.x == 0.0, "FundaCAD 1's screen y runs down");
    let n = frame(&Motion { ty: 100.0, ..Default::default() }, 0.0, 10.0, &cfg);
    assert!(n.zoom < 0.0, "a positive push zooms in");
    let n = frame(&Motion { rz: 100.0, ..Default::default() }, 0.0, 10.0, &cfg);
    assert!(n.turn.x < 0.0, "the twist is inverted by default");
    let n = frame(&Motion { rx: 100.0, ..Default::default() }, 0.0, 10.0, &cfg);
    assert!(n.turn.y < 0.0, "a positive polar tumble lowers the eye");
}

#[test]
fn object_mode_flips_pan_and_orbit_but_not_zoom() {
    let m = Motion { tx: 200.0, ty: 200.0, rx: 200.0, ..Default::default() };
    let cam = frame(&m, 0.0, 10.0, &camera());
    let obj = frame(&m, 0.0, 10.0, &Config { mode: Mode::Object, ..camera() });
    assert_eq!(obj.pan, -cam.pan);
    assert_eq!(obj.turn, -cam.turn);
    assert_eq!(obj.zoom, cam.zoom);
}

#[test]
fn motion_scales_with_the_frame_and_the_sensitivity() {
    let m = Motion { tx: 100.0, ..Default::default() };
    let one = frame(&m, 0.0, 10.0, &camera());
    let two = frame(&m, 0.0, 20.0, &camera());
    assert!((two.pan.x - 2.0 * one.pan.x).abs() < 1e-9);
    let half = frame(&m, 0.0, 10.0, &Config { pan_percent: 50.0, ..camera() });
    assert!((half.pan.x - 0.5 * one.pan.x).abs() < 1e-9);
    let stall = frame(&m, 0.0, 1000.0, &camera());
    assert!((stall.pan.x - 5.0 * one.pan.x).abs() < 1e-9, "a stalled frame counts as 50 ms");
}

#[test]
fn a_silent_device_stops_the_view() {
    let m = Motion { tx: 300.0, ..Default::default() };
    assert!(frame(&m, STALE_MS + 1.0, 16.0, &camera()).is_zero());
    assert!(!frame(&m, STALE_MS - 1.0, 16.0, &camera()).is_zero());
}

#[test]
fn a_rebound_axis_drives_the_action() {
    let mut cfg = camera();
    cfg.set_binding(Action::Zoom, Binding { src: Axis::Tz, invert: false });
    cfg.set_binding(Action::PanY, Binding { src: Axis::Ty, invert: true });
    let n = frame(&Motion { tz: 100.0, ..Default::default() }, 0.0, 10.0, &cfg);
    assert!(n.zoom < 0.0 && n.pan.y == 0.0);
    let n = frame(&Motion { ty: 100.0, ..Default::default() }, 0.0, 10.0, &cfg);
    assert!(n.pan.y > 0.0 && n.zoom == 0.0);
}

#[test]
fn a_stored_invert_is_read_for_truth_and_keeps_its_source() {
    let cfg = Config::parse(Some(
        &json!({ "bind": { "zoom": { "src": "rx", "invert": 1 }, "panY": { "src": "ry", "invert": "" } } }),
    ));
    assert_eq!(cfg.binding(Action::Zoom), Binding { src: Axis::Rx, invert: true });
    assert_eq!(cfg.binding(Action::PanY), Binding { src: Axis::Ry, invert: false });
}

#[test]
fn the_first_button_fits_and_the_second_turns_to_iso_on_their_press_only() {
    assert_eq!(press(0, 1), Some(Press::Fit));
    assert_eq!(press(0, 2), Some(Press::Iso));
    assert_eq!(press(1, 1), None);
    assert_eq!(press(1, 3), Some(Press::Iso));
    assert_eq!(press(3, 0), None);
}
