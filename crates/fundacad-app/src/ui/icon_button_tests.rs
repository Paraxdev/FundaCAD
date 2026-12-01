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
