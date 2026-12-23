use super::*;
// gpui::* brings its own `test` attribute in through the glob.
use crate::theme::palette::NOIR_ID;
use crate::ui::tokens::tests::theme;
use std::prelude::v1::test;

#[test]
fn icon_button_states_use_the_tokens() {
    let t = theme(NOIR_ID);
    let rest = look(&t, false, Status::REST);
    assert_eq!((rest.w, rest.radius, rest.fg), (Some(ICON_BTN), FLOAT_RADIUS - S_1, t.text_dim));
    assert_eq!(rest.bg, Rgb::TRANSPARENT);
    let hover = look(&t, false, Status::HOVER);
    assert_eq!((hover.fg, hover.bg), (t.text, t.raised));
    assert_eq!(look(&t, false, Status::ON).fg, t.accent_hot);
    assert_eq!(look(&t, true, Status::REST).w, Some(CARD_BTN));
    assert!(look(&t, false, Status::DISABLED).opacity < 1.);
}

#[test]
fn a_pressed_icon_button_and_card_button_shrink_to_0_94() {
    let t = theme(NOIR_ID);
    let near = |a: Option<f32>, b: f32| (a.unwrap() - b).abs() < 1e-4;
    let icon = look(&t, false, Status::ACTIVE);
    assert!(near(icon.w, ICON_BTN * 0.94) && near(icon.h, ICON_BTN * 0.94), "{:?}", (icon.w, icon.h));
    let card = look(&t, true, Status::ACTIVE);
    assert!(near(card.w, CARD_BTN * 0.94), "{:?}", card.w);
    assert!((card.inset.0 - CARD_BTN * 0.03).abs() < 1e-4);
    let off = Status { disabled: true, ..Status::ACTIVE };
    assert_eq!(look(&t, false, off), look(&t, false, Status::DISABLED));
}
