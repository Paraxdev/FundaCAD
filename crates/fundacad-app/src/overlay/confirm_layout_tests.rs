use gpui::prelude::*;
use gpui::{Bounds, Context, Entity, IntoElement, Pixels, Render, VisualTestContext, Window};

use super::{confirm, Choice, Overlay};
use crate::i18n::t;

struct Bench(Entity<Overlay>);

impl Render for Bench {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::div().size_full().child(self.0.clone())
    }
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
    let icons: Vec<_> = choices.iter().map(|c| c.icon).collect();
    cx.update(|window, cx| {
        let _ = confirm(window, cx, "?", choices);
        window.refresh();
    });
    cx.run_until_parked();
    let card = cx.debug_bounds("confirm-card").expect("the card drawn");
    let buttons: Vec<Bounds<Pixels>> = (0..n)
        .map(|i| cx.debug_bounds(["confirm-choice-0", "confirm-choice-1", "confirm-choice-2"][i]).expect("drawn"))
        .collect();
    for (i, name) in icons.iter().enumerate().filter_map(|(i, g)| Some((i, (*g)?))) {
        let selector: &'static str = format!("icon-{name}").leak();
        let icon = cx.debug_bounds(selector).expect(selector);
        assert_eq!(buttons[i].intersect(&icon), icon, "answer {i} holds its icon");
    }
    cx.simulate_keystrokes("escape");
    (card, buttons)
}

#[test]
fn every_answer_and_its_icon_stay_inside_the_question_in_any_language() {
    let mut app = crate::shell::test_app::with_real_letters();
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

#[test]
fn a_long_document_name_wraps_inside_its_answer() {
    let mut app = crate::shell::test_app::with_real_letters();
    let (_bench, cx) = app.add_window_view(|_, cx| Bench(super::new(cx)));
    let add_to = |doc: &str| {
        vec![
            Choice::primary(crate::i18n::tr!("document.import.addTo", doc = doc)).icon("insertDocument"),
            Choice::plain(t("document.import.newDocument")).icon("plus"),
            Choice::plain(t("common.cancel")),
        ]
    };
    for lang in ["en", "de", "ja"] {
        crate::i18n::speak(lang);
        let (_, short) = ask(add_to("Lamp"), cx);
        let (card, long) = ask(add_to("Workshop lamp bracket with swivel arm and cable clip v12"), cx);
        for b in &long {
            assert!(b.left() >= card.left() && b.right() <= card.right(), "{lang}: {b:?} in {card:?}");
        }
        assert!(long[0].size.height > short[0].size.height, "{lang}: the name takes a second line, {long:?}");
    }
}
