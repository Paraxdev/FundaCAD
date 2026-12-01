use super::*;
// gpui::* brings its own `test` attribute in through the glob.
use crate::theme::palette::NOIR_ID;
use crate::ui::tokens::tests::theme;
use std::prelude::v1::test;

#[test]
fn select_states_use_the_tokens() {
    let t = theme(NOIR_ID);
    let rest = look(&t, false, Status::REST);
    assert_eq!(
        (rest.bg, rest.edge, rest.text, rest.radius),
        (t.toggle_hover(), t.kbd_line(), FS_11, FLOAT_CHIP_RADIUS)
    );
    let hover = look(&t, false, Status::HOVER);
    assert_eq!((hover.edge, hover.bg, hover.weight), (t.edge_hover(), t.raised, W_500));
    assert_eq!(look(&t, false, Status::FOCUS).edge, t.accent_mix(0.6));
    assert_eq!(look(&t, false, Status::ON).edge, t.accent);
    assert_eq!(look(&t, false, Status::DISABLED).opacity, DISABLED_SELECT);
    let pref = look(&t, true, Status::REST);
    assert_eq!((pref.h, pref.min_w, pref.text), (Some(PREF_CONTROL), Some(PREF_MIN_W), FS_13));
}
