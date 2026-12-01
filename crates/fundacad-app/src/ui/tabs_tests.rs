use super::*;
// gpui::* brings its own `test` attribute in through the glob.
use crate::theme::palette::NOIR_ID;
use crate::ui::tokens::tests::theme;
use std::prelude::v1::test;

#[test]
fn tab_states_use_the_tokens() {
    let t = theme(NOIR_ID);
    let rest = tab_look(&t, Status::REST);
    assert_eq!((rest.text, rest.weight, rest.fg), (FS_12_5, W_600, t.text_dim));
    assert_eq!(tab_look(&t, Status::HOVER).fg, t.text);
    assert_eq!(tab_look(&t, Status::ON).fg, t.text);
    assert_eq!(tab_look(&t, Status::FOCUS).radius, FLOAT_CHIP_RADIUS);
    assert_eq!(tab_look(&t, Status::DISABLED).opacity, DISABLED);
}
