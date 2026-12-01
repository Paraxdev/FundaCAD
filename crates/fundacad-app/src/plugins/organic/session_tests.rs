use super::*;

#[test]
fn a_drag_rebuilds_at_most_once_a_gap() {
    let mut t = Throttle::default();
    assert_eq!(t.change(1000), Flush::Now);
    assert_eq!(t.change(1010), Flush::After(REBUILD_GAP_MS - 10));
    assert!(t.holding());
    assert_eq!(t.change(1020), Flush::Held);
    assert_eq!(t.change(1050), Flush::Held);
    t.flushed(1000 + REBUILD_GAP_MS);
    assert!(!t.holding());
    assert_eq!(t.change(1000 + REBUILD_GAP_MS + 5), Flush::After(REBUILD_GAP_MS - 5));
}

#[test]
fn a_change_after_a_pause_goes_at_once() {
    let mut t = Throttle::default();
    assert_eq!(t.change(0), Flush::Now);
    assert_eq!(t.change(REBUILD_GAP_MS), Flush::Now);
    assert_eq!(t.change(REBUILD_GAP_MS * 3), Flush::Now);
}

#[test]
fn a_release_flushes_and_the_next_drag_starts_fresh() {
    let mut t = Throttle::default();
    t.change(500);
    assert!(matches!(t.change(510), Flush::After(_)));
    t.flushed(520);
    t.reset();
    assert_eq!(t.change(525), Flush::Now);
}

#[test]
fn a_ring_or_cube_press_grabs_that_handle_and_never_clicks() {
    let mut s = Session::new();
    s.press(Vec2::ZERO, None, Some(Handle::Ring(1)), false, false);
    assert_eq!(s.moved(Vec2::new(9., 0.)), Some(Drag::Begin(Grab::Ring(1))));
    assert_eq!(s.release(), None);
    s.press(Vec2::ZERO, None, Some(Handle::Cube(0)), false, false);
    assert_eq!(s.moved(Vec2::new(9., 0.)), Some(Drag::Begin(Grab::Cube(0))));
    s.press(Vec2::ZERO, None, Some(Handle::Cube(2)), false, false);
    assert_eq!(s.release(), None);
    s.press(Vec2::ZERO, Some("n1".into()), Some(Handle::Ring(0)), false, false);
    assert_eq!(s.release(), Some(Click::Select("n1".into())));
}
