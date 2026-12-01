use glam::{DVec3, Vec3};
use serde_json::json;

use super::{base, fold, locked, step, turn_axes, turned};

#[test]
fn a_ring_snaps_to_five_degrees_one_with_shift_and_none_with_alt() {
    assert_eq!((step(false, false), step(true, false), step(true, true)), (5.0, 1.0, 0.0));
    let f = json!({"type": "datumPlane", "plane": "XY", "offset": 10});
    assert_eq!(
        turned(&f, 0, 12.4, 5.0),
        (json!({"type": "datumPlane", "plane": "XY", "offset": 10, "tiltX": 10.0}), 10.0)
    );
    assert_eq!(turned(&f, 1, 12.4, 1.0).0["tiltY"], json!(12.0));
    assert_eq!(turned(&f, 2, 12.4, 0.0).0["spin"], json!(12.4));
}

#[test]
fn a_turn_back_to_zero_is_left_out_and_past_half_a_turn_reads_the_short_way() {
    let f = json!({"type": "datumPlane", "plane": "XY", "tiltX": 10});
    assert!(turned(&f, 0, -10.0, 5.0).0.get("tiltX").is_none());
    assert_eq!(turned(&f, 0, 180.0, 5.0).0["tiltX"], json!(-170.0));
    assert_eq!((fold(180.0), fold(-180.0), fold(540.0)), (180.0, 180.0, 180.0));
}

#[test]
fn the_tilt_y_and_spin_axes_follow_the_tilts_before_them() {
    let flat = json!({"plane": "XY"});
    assert_eq!(turn_axes(&flat), Some([Vec3::X, Vec3::Y, Vec3::Z]));
    let tilted = json!({"plane": "XY", "tiltX": 90});
    let [x, y, z] = turn_axes(&tilted).unwrap();
    assert!(x.abs_diff_eq(Vec3::X, 1e-6) && y.abs_diff_eq(Vec3::Z, 1e-6) && z.abs_diff_eq(Vec3::NEG_Y, 1e-6));
}

#[test]
fn the_rings_sit_on_the_shifted_origin_and_a_bound_turn_has_none() {
    let f = json!({"plane": "XY", "shiftX": 3, "shiftY": -2, "tiltY": "=a"});
    assert_eq!(base(&f), Some(DVec3::new(3.0, -2.0, 0.0)));
    assert!(locked(&f, 1) && !locked(&f, 0));
}
