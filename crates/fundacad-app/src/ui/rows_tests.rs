use super::*;
// gpui::* brings its own `test` attribute in through the glob.
use crate::theme::palette::NOIR_ID;
use crate::ui::tokens::tests::theme;
use std::prelude::v1::test;

#[test]
fn list_row_states_use_the_tokens() {
    let t = theme(NOIR_ID);
    let rest = list_look(&t, Status::REST);
    assert_eq!((rest.pad, rest.radius, rest.bg), (Pad::yx(S_2, S_3), FLOAT_CHIP_RADIUS, Rgb::TRANSPARENT));
    assert_eq!(list_look(&t, Status::HOVER).bg, t.accent_tint);
    let on = list_look(&t, Status::ON);
    assert_eq!((on.bg, on.fg), (t.accent_mix(0.14), t.text));
    assert_eq!(list_look(&t, Status::DISABLED).opacity, DISABLED);
    assert_eq!(label_look(&t).fg, t.text_dim);
}
