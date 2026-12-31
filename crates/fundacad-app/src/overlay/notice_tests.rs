use std::time::Duration;

use gpui::{
    div, prelude::*, px, size, Context, KeyUpEvent, Keystroke, Modifiers, Render, SharedString, TestAppContext,
    VisualTestContext, Window,
};

use super::notice::Slot;
use super::{notice, test_window, toast, toasts, Toast};
use crate::theme::ActiveTheme as _;

#[test]
fn a_burst_of_errors_is_one_notice_counting_them() {
    let mut s = Slot::default();
    let first = s.show(Toast::error("a"), None);
    let second = s.show(Toast::error("b"), None);
    let n = s.current.as_ref().unwrap();
    assert_eq!((n.message.as_ref(), n.count, n.first), ("b", 2, first));
    assert!(!s.expire(first), "the earlier error's timer lets the newer one be");
    assert!(s.expire(second));
    assert!(s.current.is_none());
    s.show(Toast::error("c"), None);
    assert_eq!(s.current.as_ref().unwrap().count, 1, "the count starts again once the notice went away");
}

#[test]
fn a_notice_under_the_pointer_stays() {
    let mut s = Slot::default();
    let seq = s.show(Toast::error("a"), None);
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

struct Bar;

impl Render for Bar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.theme().clone();
        div().w(px(730.)).h(px(36.)).flex().child(super::notice_slot(&t, cx))
    }
}

#[test]
fn a_notice_without_a_timer_has_a_button_that_only_closes_it() {
    let mut app = TestAppContext::single();
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx);
        crate::diag::init(cx);
    });
    let (_, cx) = app.add_window_view(|window, cx| {
        let bar = cx.new(|_| Bar);
        gpui_kit::base::Root::new(bar, window, cx)
    });
    let _overlay = cx.update(|window, cx| {
        window.activate_window();
        super::new(cx)
    });
    cx.simulate_resize(size(px(900.), px(500.)));
    let raise = |cx: &mut VisualTestContext, time: &str| {
        crate::settings::write(super::NOTICE_TIME_KEY, &time);
        cx.update(|window, cx| {
            toast(cx, Toast::error("Open failed"));
            window.refresh();
        });
        cx.run_until_parked();
        cx.debug_bounds("error-notice-dismiss")
    };
    let state = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            (notice(cx).is_some(), crate::diag::console::is_open(cx))
        })
    };

    assert_eq!(raise(cx, "longer"), None);
    let button = raise(cx, "until-dismissed").expect("a close button");
    cx.simulate_click(button.center(), Modifiers::default());
    assert_eq!(state(cx), (false, false));

    raise(cx, "until-dismissed").expect("a close button");
    cx.simulate_keystrokes("tab tab enter");
    cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse("enter").unwrap() });
    assert_eq!(state(cx), (false, false), "by keyboard");
    assert_eq!(cx.update(|_, cx| super::asking(cx)), None);

    raise(cx, "normal");
    let chip = cx.debug_bounds("error-notice").expect("the notice");
    cx.simulate_click(chip.center(), Modifiers::default());
    assert_eq!(state(cx), (false, false));
    let asked = cx.update(|_, cx| super::asking(cx)).expect("the whole message");
    assert_eq!((asked.0.as_ref(), asked.1.len()), ("Open failed", 2));
    cx.update(|window, cx| super::press(window, cx, "enter"));
    cx.run_until_parked();
    assert_eq!(state(cx), (false, false), "its first button closes");
    assert_eq!(cx.update(|_, cx| super::asking(cx)), None);
}

#[test]
fn a_toast_without_a_timer_closes_by_its_button_and_by_keyboard() {
    let mut app = TestAppContext::single();
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx);
    });
    let (_, cx) = app.add_window_view(|window, cx| {
        let overlay = super::new(cx);
        gpui_kit::base::Root::new(overlay, window, cx)
    });
    cx.update(|window, _| window.activate_window());
    cx.simulate_resize(size(px(1200.), px(800.)));
    let raise = |cx: &mut VisualTestContext, time: &str| {
        crate::settings::write(super::NOTICE_TIME_KEY, &time);
        cx.update(|window, cx| {
            toast(cx, Toast::info(time.to_string()));
            window.refresh();
        });
        cx.run_until_parked();
        cx.debug_bounds("toast-dismiss")
    };
    assert_eq!(raise(cx, "normal"), None);
    cx.executor().advance_clock(Duration::from_millis(9_000));
    cx.run_until_parked();
    let button = raise(cx, "until-dismissed").expect("a close button");
    let typing = cx.update(|window, cx| {
        let field = cx.focus_handle();
        window.focus(&field, cx);
        field
    });
    cx.simulate_click(button.center(), Modifiers::default());
    assert!(cx.update(|window, _| typing.is_focused(window)), "the caret stays where it was");
    cx.update(|window, cx| window.blur(cx));
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| toasts(cx).len()), 0);

    cx.executor().advance_clock(Duration::from_millis(2_000));
    raise(cx, "until-dismissed").expect("a close button");
    cx.simulate_keystrokes("tab tab enter");
    cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse("enter").unwrap() });
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| toasts(cx).len()), 0, "by keyboard");
}
