use super::*;
// gpui::* brings its own `test` attribute in through the glob.
use crate::theme::palette::NOIR_ID;
use crate::ui::tokens::tests::theme;
use std::prelude::v1::test;

#[test]
fn prefs_card_states_use_the_tokens() {
    let t = theme(NOIR_ID);
    let rest = look(&t, Status::REST);
    assert_eq!((rest.bg, rest.edge, rest.radius, rest.pad), (t.panel_2, t.line, R_8, Pad::yx(S_4, S_4)));
    assert_eq!(look(&t, Status::HOVER).edge, t.line_strong);
    assert_eq!((title_look(&t).text, hint_look(&t).fg), (FS_14, t.text_dim));
}
