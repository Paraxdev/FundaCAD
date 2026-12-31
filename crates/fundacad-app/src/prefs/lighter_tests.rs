use gpui::TestAppContext;

use super::*;
use crate::overlay;

const GB: u64 = 1 << 30;

#[test]
fn only_software_graphics_or_very_little_memory_is_a_slow_computer() {
    assert_eq!(slow(true, Some(64 * GB)), Some(Slow::Software));
    assert_eq!(slow(false, Some(2 * GB)), Some(Slow::Memory));
    assert_eq!(slow(false, Some(4 * GB)), None);
    assert_eq!(slow(false, None), None, "a computer that does not say is not slow");
}

#[gpui::test]
fn a_slow_computer_starts_lighter_says_so_once_and_the_users_pick_wins(app: &mut TestAppContext) {
    let (cx, _overlay) = overlay::test_window(app);
    let said = |cx: &mut gpui::VisualTestContext| {
        cx.run_until_parked();
        cx.update(|_, cx| overlay::toasts(cx).len())
    };
    cx.update(|_, cx| start(None, cx));
    assert_eq!((render_mode::current(), said(cx)), (RenderMode::Normal, 0));

    cx.update(|_, cx| start(Some(Slow::Software), cx));
    assert_eq!((render_mode::current(), said(cx)), (RenderMode::Performance, 1));
    cx.update(|_, cx| start(Some(Slow::Software), cx));
    assert_eq!(said(cx), 1, "said once, not at every start");

    cx.update(|_, cx| render_mode::set(RenderMode::Normal, cx));
    cx.update(|_, cx| start(Some(Slow::Software), cx));
    assert_eq!(render_mode::current(), RenderMode::Normal, "Normal picked by hand stays");
}

#[gpui::test]
fn a_slow_view_offers_the_next_lighter_mode_until_told_never_to(app: &mut TestAppContext) {
    let (cx, _overlay) = overlay::test_window(app);
    cx.update(|_, cx| offer(RenderMode::Potato, cx));
    cx.run_until_parked();
    assert!(cx.update(|_, cx| overlay::toasts(cx)).is_empty(), "nothing is lighter than Potato");

    cx.update(|_, cx| offer(RenderMode::Normal, cx));
    cx.run_until_parked();
    cx.update(|window, cx| overlay::press_toast(window, cx));
    cx.run_until_parked();
    assert_eq!(render_mode::current(), RenderMode::Performance);

    cx.update(|_, cx| offer(RenderMode::Performance, cx));
    cx.run_until_parked();
    cx.update(|_, cx| overlay::refuse_toast(cx));
    assert_eq!(render_mode::current(), RenderMode::Performance);
    let before = cx.update(|_, cx| overlay::toasts(cx));
    cx.update(|_, cx| offer(RenderMode::Performance, cx));
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| overlay::toasts(cx)), before);
}
