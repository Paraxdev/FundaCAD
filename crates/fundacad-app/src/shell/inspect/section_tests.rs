use gpui::{Entity, TestAppContext, VisualTestContext};

use super::{install_keys, run};
use crate::overlay;
use crate::viewport::section_tool::tests::mounted;
use crate::viewport::Viewport;

fn command(v: &Entity<Viewport>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| run(v, window, cx));
    cx.run_until_parked();
}

fn answer(cx: &mut VisualTestContext, keys: &[&str]) {
    for k in keys {
        cx.update(|window, cx| overlay::press(window, cx, k));
    }
    cx.run_until_parked();
}

#[gpui::test]
fn section_view_asks_what_to_cut_along_and_a_second_run_ends_it(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    command(&v, cx);
    let (question, choices) = cx.update(|_, cx| overlay::asking(cx)).expect("a question");
    assert_eq!(question.as_ref(), "Section, cut along what?");
    assert_eq!(choices, ["Face or plane", "Z", "X", "Y"]);
    answer(cx, &["escape"]);
    assert!(cx.update(|_, cx| !v.read(cx).section_aiming() && v.read(cx).inspecting().section.is_none()));

    command(&v, cx);
    answer(cx, &["enter"]);
    assert!(cx.update(|_, cx| v.read(cx).section_aiming()));
    command(&v, cx);
    assert!(cx.update(|_, cx| overlay::asking(cx).is_none() && !v.read(cx).section_aiming()));

    for (steps, normal) in [(1, glam::Vec3::Z), (2, glam::Vec3::X), (3, glam::Vec3::Y)] {
        command(&v, cx);
        answer(cx, &[&["right"; 3][..steps], &["enter"]].concat());
        let s = cx.update(|_, cx| v.read(cx).inspecting().section).expect("a cut");
        assert_eq!((s.normal, s.slide), (normal, 0.0));
        assert!((s.at - glam::Vec3::new(3.0, -2.0, 5.0)).length() < 1e-3);
        command(&v, cx);
        assert!(cx.update(|_, cx| v.read(cx).inspecting().section.is_none() && !v.read(cx).section_editing()));
    }
}

#[gpui::test]
fn section_view_without_a_body_or_over_a_tool_says_why(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    cx.update(|_, cx| {
        v.update(cx, |v, cx| v.open_card(Some(crate::viewport::inspecting::Card::Measure), cx));
    });
    command(&v, cx);
    let empty = cx.update(|_, cx| gpui::AppContext::new(cx, |_| Viewport::new()));
    command(&empty, cx);
    let toasts = cx.update(|_, cx| overlay::toasts(cx));
    let want = ["Section: finish the active tool first (Esc cancels it)", "Section: create or import a body first"];
    assert_eq!(toasts, want);
    assert!(cx.update(|_, cx| overlay::asking(cx)).is_none());
}

#[gpui::test]
fn typed_keys_reach_the_cut_only_while_its_arrow_shows(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    cx.update(|_, cx| install_keys(&v, cx));
    cx.update(|_, cx| v.update(cx, |v, cx| v.section_across(2, cx)));
    cx.run_until_parked();
    let now = |cx: &mut VisualTestContext| cx.update(|_, cx| v.read(cx).inspecting().section).unwrap();
    cx.simulate_keystrokes("f g");
    assert_eq!((now(cx).flip, now(cx).ghost), (false, 3));
    cx.simulate_keystrokes("- 1 . 5");
    assert_eq!(now(cx).slide, -1.5);
    cx.simulate_keystrokes("ctrl-g ctrl-backspace");
    assert_eq!((now(cx).ghost, now(cx).slide), (3, -1.5));
    cx.simulate_keystrokes("enter f 9");
    assert_eq!((now(cx).flip, now(cx).slide), (false, -1.5));
    assert!(cx.update(|_, cx| !v.read(cx).section_editing()));
}
