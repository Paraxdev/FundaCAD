use super::*;

const SECOND: Duration = Duration::from_secs(1);

#[test]
fn a_wayland_display_lost_before_the_window_was_up_moves_to_x11() {
    assert_eq!(next(true, true, None, true), Next::X11);
    // GNOME answers the first picture with the error, so the window may count as drawn.
    assert_eq!(next(true, true, Some(SECOND), true), Next::X11);
}

#[test]
fn a_session_that_worked_or_has_no_x11_ends() {
    assert_eq!(next(true, true, Some(60 * SECOND), true), Next::Lost);
    assert_eq!(next(true, true, None, false), Next::Lost);
}

#[test]
fn a_quit_and_a_lost_x11_display_never_start_the_app_again() {
    assert_eq!(next(false, true, None, true), Next::End);
    assert_eq!(next(true, false, None, true), Next::End);
}
