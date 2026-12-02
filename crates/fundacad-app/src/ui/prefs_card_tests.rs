use super::*;
// gpui::* brings its own `test` attribute in through the glob.
use crate::theme::palette::NOIR_ID;
use crate::ui::tokens::tests::theme;
use std::prelude::v1::test;

#[test]
fn prefs_card_states_use_the_tokens() {
    let t = theme(NOIR_ID);
    let rest = look(&t, Status::REST);
    assert_eq!((rest.bg, rest.edge, rest.radius, rest.pad), (t.panel_2, t.line, R_CARD, Pad::yx(S_4, S_4)));
    assert_eq!(look(&t, Status::HOVER).edge, t.line_strong);
    assert_eq!((title_look(&t).text, hint_look(&t).fg), (FS_14, t.text_dim));
}

#[test]
fn prefs_parts_use_the_tokens() {
    let t = theme(NOIR_ID);
    let rest = nav_look(&t, Status::REST);
    assert_eq!((rest.pad, rest.radius, rest.text, rest.bg), (Pad::yx(S_2, S_3), R_LG, FS_14, Rgb::TRANSPARENT));
    assert_eq!(rest.fg, t.text_dim);
    let hover = nav_look(&t, Status::HOVER);
    assert_eq!((hover.bg, hover.fg), (t.raised, t.text));
    let on = nav_look(&t, Status::ON);
    assert_eq!((on.bg, on.edge, on.fg, on.weight), (t.accent_tint, t.accent_tint_2, t.accent_hot, W_600));
    let w = warning_look(&t);
    assert_eq!((w.edge, w.radius, w.pad, w.text), (t.warn, R_ROW, Pad::yx(S_2, S_3), FS_13));
    assert_eq!((readout_look(&t).fg, readout_look(&t).text), (t.text_dim, FS_13));
    assert_eq!((pane_title_look(&t).text, pane_title_look(&t).weight), (FS_18, W_600));
}
