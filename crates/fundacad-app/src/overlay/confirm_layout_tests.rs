use gpui::prelude::*;
use gpui::{Bounds, Context, Entity, IntoElement, Pixels, Render, TestAppContext, VisualTestContext, Window};

use super::{confirm, Choice, Overlay};
use crate::i18n::t;

struct Bench(Entity<Overlay>);

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::div().size_full().child(self.0.clone())
    }
}

/// The real letters where the platform can be asked for them without a window, else the test platform's.
fn app() -> TestAppContext {
    #[cfg(windows)]
    let app = {
        use gpui::Platform as _;
        let platform = gpui_windows::WindowsPlatform::new(false).unwrap();
        let app = TestAppContext::build_with_text_system(gpui::TestDispatcher::new(0), None, platform.text_system());
        app.update(crate::theme::fonts::register);
        app
    };
    #[cfg(not(windows))]
    let app = TestAppContext::single();
    app.update(|cx| crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx));
    app
}

/// The dialogs with the most or the longest answers, as their callers ask them.
fn dialogs() -> Vec<Vec<Choice>> {
    let cancel = || Choice::plain(t("common.cancel"));
    vec![
        vec![
            Choice::primary(t("command.save")).icon("save"),
            Choice::danger(t("unsaved.dontSave")).icon("trash").hint(t("unsaved.beforeCloseHint")),
            cancel(),
        ],
        vec![
            Choice::primary(t("recovery.recover")).icon("history").hint(t("recovery.recoverHint")),
            Choice::danger(t("recovery.discard")).icon("trash").hint(t("recovery.discardHint")),
            cancel(),
        ],
        vec![Choice::danger(t("render.mat.delete")).icon("trash"), cancel()],
        vec![Choice::danger(t("document.discard.label")).icon("trash").hint(t("document.discard.hint")), cancel()],
    ]
}

fn ask(choices: Vec<Choice>, cx: &mut VisualTestContext) -> (Bounds<Pixels>, Vec<Bounds<Pixels>>) {
    let n = choices.len();
    cx.update(|window, cx| {
        let _ = confirm(window, cx, "?", choices);
        window.refresh();
    });
    cx.run_until_parked();
    let card = cx.debug_bounds("confirm-card").expect("the card drawn");
    let buttons = (0..n)
        .map(|i| cx.debug_bounds(["confirm-choice-0", "confirm-choice-1", "confirm-choice-2"][i]).expect("drawn"))
        .collect();
    cx.simulate_keystrokes("escape");
    (card, buttons)
}

#[test]
fn every_answer_and_its_icon_stay_inside_the_question_in_any_language() {
    let mut app = app();
    let (_bench, cx) = app.add_window_view(|_, cx| Bench(super::new(cx)));
    for lang in ["en", "de", "es", "fr", "ja", "zh-CN"] {
        crate::i18n::speak(lang);
        for (which, choices) in dialogs().into_iter().enumerate() {
            let (card, buttons) = ask(choices, cx);
            for (i, b) in buttons.iter().enumerate() {
                println!("{lang} {which} {i} {b:?}");
                assert!(b.left() >= card.left() && b.right() <= card.right(), "{lang} {which} {i}: {b:?} in {card:?}");
                for other in &buttons[i + 1..] {
                    assert!(!b.intersects(other), "{lang} {which} {i}: {b:?} over {other:?}");
                }
            }
        }
    }
}
