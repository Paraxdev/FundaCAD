use super::*;
// gpui::* brings its own `test` attribute in through the glob.
use crate::theme::palette::NOIR_ID;
use crate::ui::tokens::tests::theme;
use std::prelude::v1::test;

#[test]
fn opt_row_states_use_the_tokens() {
    let t = theme(NOIR_ID);
    let rest = row_look(&t, Status::REST);
    assert_eq!((rest.pad, rest.radius, rest.bg), (Pad::yx(OPT_ROW_PAD_Y, S_3), FLOAT_CHIP_RADIUS, Rgb::TRANSPARENT));
    assert_eq!(row_look(&t, Status::HOVER).bg, t.row_hover());
    let on = row_look(&t, Status::ON);
    assert_eq!((on.bg, on.fg, on.shadow.len()), (t.accent_mix(0.14), t.accent_hot, 1));
    let off = row_look(&t, Status { disabled: true, ..Status::HOVER });
    assert_eq!((off.bg, off.opacity), (Rgb::TRANSPARENT, DISABLED));
}
