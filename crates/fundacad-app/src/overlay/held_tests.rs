use gpui::{TestAppContext, VisualTestContext};

use super::{asking, confirm, confirm_held, press, test_window, Choice};

fn ask(cx: &mut VisualTestContext, question: &'static str, held: bool) -> async_channel::Receiver<Option<usize>> {
    let choices = vec![Choice::primary("Yes"), Choice::plain("No")];
    cx.update(|window, cx| match held {
        true => confirm_held(window, cx, question, choices),
        false => confirm(window, cx, question, choices),
    })
}

fn shown(cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|_, cx| asking(cx)).map(|(q, _)| q.to_string())
}

fn key(cx: &mut VisualTestContext, k: &str) {
    cx.update(|window, cx| press(window, cx, k));
    cx.run_until_parked();
}

#[gpui::test]
fn questions_asked_over_a_held_one_wait_for_its_answer_and_come_in_order(cx: &mut TestAppContext) {
    let (cx, _overlay) = test_window(cx);
    let before = cx.update(|window, cx| {
        let f = cx.focus_handle();
        window.focus(&f, cx);
        f
    });
    let held = ask(cx, "Save?", true);
    let second = ask(cx, "Update?", false);
    let third = ask(cx, "Open?", false);
    assert_eq!(shown(cx).as_deref(), Some("Save?"));
    assert!(held.try_recv().is_err() && second.try_recv().is_err() && third.try_recv().is_err());

    key(cx, "enter");
    assert_eq!((held.try_recv(), shown(cx).as_deref()), (Ok(Some(0)), Some("Update?")));
    assert!(second.try_recv().is_err());
    // The one after it is not held, so the newest replaces it, as before.
    let fourth = ask(cx, "Remove?", false);
    assert_eq!((second.try_recv(), shown(cx).as_deref()), (Err(async_channel::TryRecvError::Closed), Some("Remove?")));
    key(cx, "escape");
    assert_eq!((fourth.try_recv(), shown(cx).as_deref()), (Ok(None), Some("Open?")));
    key(cx, "right");
    key(cx, "enter");
    assert_eq!((third.try_recv(), shown(cx)), (Ok(Some(1)), None));
    assert!(cx.update(|window, _| before.is_focused(window)), "the keyboard goes back after the last one");
}

#[gpui::test]
fn a_held_question_takes_the_place_of_one_that_is_not(cx: &mut TestAppContext) {
    let (cx, _overlay) = test_window(cx);
    let plain = ask(cx, "Update?", false);
    let held = ask(cx, "Save?", true);
    assert_eq!(plain.try_recv(), Err(async_channel::TryRecvError::Closed));
    assert_eq!(shown(cx).as_deref(), Some("Save?"));
    assert!(held.try_recv().is_err());
}
