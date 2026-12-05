use super::*;
// gpui::* brings its own `test` attribute in through the glob.
use crate::theme::palette::NOIR_ID;
use crate::ui::tokens::tests::theme;
use std::prelude::v1::test;

#[test]
fn menu_item_states_use_the_tokens() {
    let t = theme(NOIR_ID);
    let rest = item_look(&t, false, Status::REST);
    assert_eq!((rest.pad, rest.text, rest.bg), (Pad::yx(S_3, S_4), FS_12_5, Rgb::TRANSPARENT));
    let hover = item_look(&t, false, Status::HOVER);
    assert_eq!((hover.bg, hover.fg), (t.accent_mix(0.16), t.accent_hot));
    assert_eq!(item_look(&t, true, Status::HOVER).bg, t.error_tint);
    assert_eq!(item_look(&t, true, Status::REST).fg, t.error);
    assert_eq!(item_look(&t, false, Status::DISABLED).opacity, DISABLED);
    assert_eq!(menu_look(&t).min_w, Some(MENU_MIN_W));
}

#[test]
fn a_dense_row_keeps_the_tones_at_a_fixed_height() {
    let t = theme(NOIR_ID);
    let dense = dense_item_look(&t, false, Status::HOVER);
    assert_eq!((dense.h, dense.pad), (Some(MENU_DENSE_ROW), Pad::yx(0., S_3)));
    let full = item_look(&t, false, Status::HOVER);
    assert_eq!((dense.bg, dense.fg), (full.bg, full.fg));
}
