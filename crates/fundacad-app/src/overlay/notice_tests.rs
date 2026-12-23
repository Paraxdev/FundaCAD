use std::time::Duration;

use gpui::{SharedString, TestAppContext};

use super::notice::Slot;
use super::{notice, test_window, toast, toasts, Toast};

#[test]
fn a_burst_of_errors_is_one_notice_counting_them() {
    let mut s = Slot::default();
    let first = s.show("a".into(), None);
    let second = s.show("b".into(), None);
    let n = s.current.as_ref().unwrap();
    assert_eq!((n.message.as_ref(), n.count, n.first), ("b", 2, first));
    assert!(!s.expire(first), "the earlier error's timer lets the newer one be");
    assert!(s.expire(second));
    assert!(s.current.is_none());
    s.show("c".into(), None);
    assert_eq!(s.current.as_ref().unwrap().count, 1, "the count starts again once the notice went away");
}

#[test]
fn a_notice_under_the_pointer_stays() {
    let mut s = Slot::default();
    let seq = s.show("a".into(), None);
    s.held = true;
    assert!(!s.expire(seq));
    s.held = false;
    assert!(s.expire(seq));
}

#[test]
fn an_error_goes_to_the_title_bar_not_the_toasts() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = test_window(&mut app);
    cx.update(|_, cx| {
        toast(cx, Toast::error("Open failed"));
        toast(cx, Toast::warning("Careful"));
        toast(cx, Toast::error("Open failed again"));
    });
    assert_eq!(cx.update(|_, cx| toasts(cx)), vec![SharedString::from("Careful")]);
    assert_eq!(cx.update(|_, cx| notice(cx)), Some(("Open failed again".into(), 2)));
}

#[test]
fn the_notice_and_a_toast_stay_as_long_as_the_notice_time_says() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = test_window(&mut app);
    let shown = |cx: &mut gpui::VisualTestContext| cx.update(|_, cx| (notice(cx).is_some(), toasts(cx).len()));
    for (stored, stays, gone) in [("normal", 4_900, 9_100), ("longer", 14_900, 27_100), ("until-dismissed", 600_000, 0)]
    {
        crate::settings::write(super::NOTICE_TIME_KEY, &stored);
        cx.update(|_, cx| {
            toast(cx, Toast::error("Open failed"));
            toast(cx, Toast::info(stored));
        });
        cx.executor().advance_clock(Duration::from_millis(stays));
        cx.run_until_parked();
        assert_eq!(shown(cx), (true, 1), "{stored}");
        if gone > 0 {
            cx.executor().advance_clock(Duration::from_millis(gone - stays));
            cx.run_until_parked();
            assert_eq!(shown(cx), (false, 0), "{stored}");
        }
    }
}
