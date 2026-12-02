use serde_json::{json, Value};

use super::{close, comb, figure, forget, level_of, level_value, STATE};

#[test]
fn the_level_reads_g1_for_anything_unknown_and_writes_g1_as_none() {
    assert_eq!(level_of(&json!({})), "G1");
    assert_eq!(level_of(&json!({"continuity": "G2"})), "G2");
    assert_eq!(level_of(&json!({"continuity": "G9"})), "G1");
    assert_eq!(level_value("G1"), Value::Null);
    assert_eq!(level_value("G3"), json!("G3"));
}

#[test]
fn the_three_combs_meet_the_legs_with_a_step_a_kink_and_a_flat() {
    let e = 1e-3;
    let jump = |l: &str| comb(l, 0.0) - comb(l, -e);
    let slope_in = |l: &str| (comb(l, e) - comb(l, 0.0)) / e;
    let slope_out = |l: &str| (comb(l, -e) - comb(l, -2.0 * e)) / e;
    assert!(jump("G1") > 0.9, "G1 steps up off the leg");
    assert!(jump("G2").abs() < 1e-6 && jump("G3").abs() < 1e-6, "G2 and G3 start from zero");
    assert_eq!(slope_out("G2"), 0.0);
    assert!(slope_in("G2") > 1.5, "G2 kinks into its ramp, slope {}", slope_in("G2"));
    assert!(slope_in("G3") < 0.05, "G3 leaves the leg flat, slope {}", slope_in("G3"));
    for l in super::LEVELS {
        assert!((comb(l, 0.5) - 1.0).abs() < 1e-6, "{l} peaks at 1");
        assert!((comb(l, 0.2) - comb(l, 0.8)).abs() < 1e-5, "{l} is symmetric");
    }
    assert!(comb("G3", 0.1) < comb("G2", 0.1) && comb("G2", 0.1) < comb("G1", 0.1));
}

#[test]
fn every_figure_turns_a_quarter_from_a_flat_leg_to_a_falling_leg_inside_its_box() {
    for level in super::LEVELS {
        let f = figure(level, 10);
        let c = &f.curve;
        let (a, b, n) = (c[0], c[1], c.len());
        assert!((a.1 - b.1).abs() < 1e-3 && b.0 > a.0, "{level} starts heading right");
        let (y, z) = (c[n - 2], c[n - 1]);
        assert!((y.0 - z.0).abs() < 1e-3 && z.1 > y.1, "{level} ends heading down");
        let inside = |&(x, y): &(f32, f32)| (1.9..=22.1).contains(&x) && (1.9..=22.1).contains(&y);
        assert!(c.iter().chain(&f.envelope).all(inside), "{level} fits its box");
        assert!(f.hairs.len() >= 9, "{level} draws its comb");
    }
    assert_eq!(figure("G1", 10).hairs.len(), 11, "G1's comb stands at both ends of the arc");
}

#[test]
fn the_g1_blend_is_a_circle_arc() {
    let f = figure("G1", 10);
    let blend = &f.curve[1..f.curve.len() - 1];
    let (a, z) = (blend[0], blend[blend.len() - 1]);
    let (cx, cy) = (a.0, z.1);
    let r = cy - a.1;
    assert!(blend.iter().all(|&(x, y)| ((x - cx).hypot(y - cy) - r).abs() < 0.02 * r));
}

#[test]
fn esc_closes_an_open_picker_once_and_a_popup_going_away_drops_it() {
    STATE.with_borrow_mut(|s| s.open = Some("tool:f1".into()));
    assert!(close());
    assert!(!close());
    STATE.with_borrow_mut(|s| s.open = Some("tool:f1".into()));
    forget();
    assert!(!close());
}
