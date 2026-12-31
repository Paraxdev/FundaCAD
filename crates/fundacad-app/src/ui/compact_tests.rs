use gpui::Edges;

use super::{layout, Layout};

fn at(w: f32, h: f32, keyboard: f32) -> (bool, bool, bool) {
    let Layout { on, upright, tight, .. } = layout((w, h), 1., Edges::default(), keyboard);
    (on, upright, tight)
}

#[test]
fn the_desktop_layout_starts_at_its_least_window() {
    assert_eq!(at(1000., 640., 0.), (false, false, false));
    assert_eq!(at(999., 640., 0.), (true, false, false));
    assert_eq!(at(1000., 639., 0.), (true, false, false));
    assert_eq!(at(1000., 1600., 0.), (false, false, false), "a large tablet upright has the room");
}

#[test]
fn phones_and_small_tablets_are_compact_either_way_up() {
    assert_eq!(at(891., 412., 0.), (true, false, false));
    assert_eq!(at(412., 891., 0.), (true, true, false));
    assert_eq!(at(600., 960., 0.), (true, true, false));
}

#[test]
fn a_keyboard_takes_height_and_turns_nothing() {
    assert_eq!(at(891., 200., 212.), (true, false, true));
    assert_eq!(at(412., 400., 491.), (true, true, false));
    assert_eq!(at(1280., 380., 420.), (false, false, false), "a tablet keeps the desktop layout while it types");
}

#[test]
fn the_apps_zoom_does_not_turn_a_desktop_window_compact() {
    let zoomed = layout((933., 600.), 1.5, Edges::default(), 0.);
    assert!(!zoomed.on);
    assert!(layout((600., 400.), 1.5, Edges::default(), 0.).on);
}
