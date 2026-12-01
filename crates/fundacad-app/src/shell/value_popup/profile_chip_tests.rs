use super::{close, Scrub, STATE};

#[test]
fn a_press_that_stays_inside_the_slop_is_a_click_and_moves_nothing() {
    let mut s = Scrub::new(100.0, 0.0);
    assert_eq!(s.to(102.0, false), None);
    assert!(!s.moved);
}

#[test]
fn a_drag_sideways_scrubs_from_the_press_and_shift_scrubs_finer() {
    let mut s = Scrub::new(100.0, 0.0);
    let p = s.to(165.0, false).unwrap();
    assert!((p - 0.475).abs() < 1e-6, "{p}");
    let q = s.to(230.0, true).unwrap();
    assert!(q > p && q < 0.95 * 0.75, "{q}");
    assert!(s.to(-2000.0, false).unwrap() < -0.98, "held to the range");
}

#[test]
fn esc_closes_an_open_panel_once() {
    STATE.with_borrow_mut(|s| s.open = Some("tool:f1".into()));
    assert!(close());
    assert!(!close());
}
