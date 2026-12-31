use std::time::{Duration, Instant};

use gpui::{px, size, TestAppContext};

use super::{Pop, State};

#[test]
fn a_button_opens_its_popover_and_closes_it_again() {
    let mut s = State::default();
    let now = Instant::now();
    s.toggle(Pop::Snap, now);
    assert!(s.is_open(Pop::Snap));
    s.toggle(Pop::Views, now);
    assert!(s.is_open(Pop::Views) && !s.is_open(Pop::Snap), "one popover at a time");
    s.toggle(Pop::Views, now);
    assert!(!s.is_open(Pop::Views));
}

#[test]
fn the_press_that_closed_a_popover_does_not_reopen_it_on_its_own_button() {
    let mut s = State::default();
    let now = Instant::now();
    s.toggle(Pop::Display, now);
    s.close_outside(now);
    s.toggle(Pop::Display, now + Duration::from_millis(80));
    assert!(!s.is_open(Pop::Display));
}

#[test]
fn another_button_still_opens_after_a_press_outside() {
    let mut s = State::default();
    let now = Instant::now();
    s.toggle(Pop::Display, now);
    s.close_outside(now);
    s.toggle(Pop::Grid, now + Duration::from_millis(80));
    assert!(s.is_open(Pop::Grid));
}

#[test]
fn a_late_click_on_the_same_button_opens_it() {
    let mut s = State::default();
    let now = Instant::now();
    s.toggle(Pop::Snap, now);
    s.close_outside(now);
    s.toggle(Pop::Snap, now + Duration::from_secs(2));
    assert!(s.is_open(Pop::Snap));
}

#[gpui::test]
fn the_display_popover_scrolls_in_a_low_window_and_shows_the_stripe_options_with_zebra(app: &mut TestAppContext) {
    let (vp, shell, cx) = crate::shell::regions::tests::bare(app);
    cx.simulate_resize(size(px(1440.), px(600.)));
    cx.update(|_, cx| {
        shell.update(cx, |s, cx| {
            s.view_ctl.open = Some(Pop::Display);
            cx.notify();
        })
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("zebra-width").is_none());
    cx.update(|_, cx| vp.update(cx, |v, cx| super::edit_display(v, |d| d.zebra = true, cx)));
    cx.run_until_parked();
    let card = cx.debug_bounds("vc-pop-display").expect("the popover");
    assert!(card.top() >= px(0.) && card.bottom() <= px(600.), "{card:?}");
    let track = cx.debug_bounds("zebra-width").expect("the width slider");
    assert!(track.left() > card.left() && track.right() < card.right());
}
