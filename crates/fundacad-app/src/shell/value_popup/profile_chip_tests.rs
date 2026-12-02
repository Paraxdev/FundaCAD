use super::{close, forget, Scrub, STATE};

#[test]
fn a_press_that_stays_inside_the_slop_is_a_click_and_moves_nothing() {
    let mut s = Scrub::new(100.0, 0.0);
    assert_eq!(s.to(102.0, false), None);
    assert!(!s.moved);
}

#[test]
fn a_drag_sideways_scrubs_from_the_press_and_shift_scrubs_finer() {
    let mut s = Scrub::new(100.0, -1.0);
    let p = s.to(165.0, false).unwrap();
    assert!((p + 0.75).abs() < 1e-6, "{p}");
    let q = s.to(230.0, true).unwrap();
    assert!((q + 0.6875).abs() < 1e-6, "{q}");
    assert_eq!(s.to(-2000.0, false).unwrap(), -1.0, "held to the range");
}

#[test]
fn esc_closes_an_open_panel_once() {
    STATE.with_borrow_mut(|s| s.open = Some("tool:f1".into()));
    assert!(close());
    assert!(!close());
}

#[test]
fn a_scrub_writes_nothing_while_the_profile_stays_in_the_detent_or_held_at_an_end() {
    let mut s = Scrub::new(100.0, 0.0);
    assert_eq!(s.to(108.0, true), None, "inside the detent the round stands");
    assert!(s.to(-200.0, false).is_some());
    assert_eq!(s.to(-250.0, false), None, "held at the chamfer end");
    assert_eq!(s.to(-300.0, false), None);
}

#[test]
fn a_popup_going_away_drops_its_panel_and_scrub_so_a_later_esc_cancels_as_usual() {
    STATE.with_borrow_mut(|s| {
        s.open = Some("tool:f1".into());
        s.scrub = Some(Scrub::new(0.0, 0.0));
    });
    forget();
    assert!(STATE.with_borrow(|s| s.scrub.is_none()));
    assert!(!close());
}

#[test]
fn the_slider_places_a_pointer_along_its_track_held_to_its_ends() {
    assert_eq!(super::track_at(100.0, 100.0, 196.0), 0.0);
    assert_eq!(super::track_at(198.0, 100.0, 196.0), 0.5);
    assert_eq!(super::track_at(900.0, 100.0, 196.0), 1.0);
    assert_eq!(super::track_at(10.0, 100.0, 0.0), 0.5);
}
