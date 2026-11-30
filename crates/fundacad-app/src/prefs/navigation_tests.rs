use serde_json::json;

use super::*;

#[test]
fn stored_navigation_reads_field_by_field() {
    assert_eq!(Nav::parse(None), Nav::default());
    let n = Nav::parse(Some(
        &json!({"smoothTime": 0.05, "wheelDevice": "mouse", "touchpadScroll": "pan", "orbitPivot": "selection"}),
    ));
    assert_eq!(
        n,
        Nav {
            smooth_time: 0.05,
            wheel: Wheel::Mouse,
            two_finger: TwoFinger::Pan,
            pivot: PivotPref::Selection,
            inertia: false
        }
    );
    let junk = Nav::parse(Some(
        &json!({"smoothTime": "slow", "wheelDevice": "trackball", "touchpadScroll": 3, "orbitPivot": "moon"}),
    ));
    assert_eq!(junk, Nav::default());
    assert_eq!(Nav::parse(Some(&json!({"smoothTime": 9}))).smooth_time, 0.5);
    assert_eq!(Nav::parse(Some(&json!("nope"))), Nav::default());
}

#[test]
fn the_old_scroll_pans_flag_means_a_touchpad_that_pans() {
    let n = Nav::parse(Some(&json!({"scrollPans": true})));
    assert_eq!((n.wheel, n.two_finger), (Wheel::Touchpad, TwoFinger::Pan));
    let n = Nav::parse(Some(&json!({"scrollPans": true, "wheelDevice": "mouse"})));
    assert_eq!((n.wheel, n.two_finger), (Wheel::Mouse, TwoFinger::Orbit));
}

#[test]
fn writing_keeps_the_fields_fundacad_2_does_not_use() {
    let n = Nav {
        smooth_time: 0.1234,
        wheel: Wheel::Touchpad,
        two_finger: TwoFinger::Orbit,
        pivot: PivotPref::Origin,
        inertia: false,
    };
    let v = n.merged(Some(json!({"orbitPivot": "selection", "inertia": true, "scrollPans": true, "dwell": 400})));
    assert_eq!(
        v,
        json!({"orbitPivot": "origin", "inertia": false, "smoothTime": 0.123, "wheelDevice": "touchpad", "touchpadScroll": "orbit", "dwell": 400})
    );
    assert_eq!(Nav::parse(Some(&v)).wheel, Wheel::Touchpad);
}

#[test]
fn a_scroll_is_a_touchpad_by_the_choice_and_shift_swaps_orbit_and_pan() {
    let mut n = Nav::default();
    assert!(!n.touchpad(false, false));
    assert_eq!(n.touchpad(true, false), cfg!(target_os = "macos"));
    n.wheel = Wheel::Touchpad;
    assert!(n.touchpad(false, false));
    n.wheel = Wheel::Mouse;
    assert!(!n.touchpad(true, false));
    assert!(!n.pans(false) && n.pans(true));
    n.two_finger = TwoFinger::Pan;
    assert!(n.pans(false) && !n.pans(true));
}

#[test]
fn a_pinch_or_ctrl_scroll_zooms_whatever_the_device() {
    for wheel in Wheel::ALL {
        let n = Nav { wheel, ..Nav::default() };
        assert!(!n.touchpad(true, true) && !n.touchpad(false, true), "{wheel:?}");
    }
}

#[test]
fn the_orbit_pivot_is_read_from_the_navigation_object() {
    assert_eq!(current().pivot, PivotPref::Auto);
    crate::settings::write(KEY, &json!({"orbitPivot": "origin", "smoothTime": 0.2}));
    assert_eq!(current().pivot, PivotPref::Origin);
}

#[test]
fn inertia_is_off_unless_stored_on() {
    assert!(!Nav::default().inertia);
    assert!(Nav::parse(Some(&json!({"inertia": true}))).inertia);
    assert!(!Nav::parse(Some(&json!({"inertia": "yes"}))).inertia);
    let on = Nav { inertia: true, ..Nav::default() };
    assert_eq!(on.merged(None)["inertia"], json!(true));
    assert_eq!(Nav::parse(Some(&on.merged(None))), on);
}
