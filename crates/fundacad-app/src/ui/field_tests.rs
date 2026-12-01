use super::*;
// gpui::* brings its own `test` attribute in through the glob.
use crate::theme::palette::NOIR_ID;
use crate::theme::Rgb;
use crate::ui::tokens::tests::theme;
use std::prelude::v1::test;

#[test]
fn field_states_use_the_tokens() {
    let t = theme(NOIR_ID);
    let rest = look(&t, Kind::Param, Check::Fine, Status::REST);
    assert_eq!((rest.bg, rest.edge, rest.text, rest.pad), (t.panel_2, t.line_strong, FS_12, Pad::yx(S_2, S_3)));
    assert_eq!(look(&t, Kind::Param, Check::Fine, Status::HOVER).edge, t.edge_hover());
    let focus = look(&t, Kind::Param, Check::Fine, Status::FOCUS);
    assert_eq!((focus.edge, focus.bg, focus.shadow.len()), (t.accent, t.bg, 1));
    assert_eq!(look(&t, Kind::Param, Check::Error, Status::REST).edge, t.error);
    assert_eq!(look(&t, Kind::Param, Check::Stale, Status::REST).edge, t.warn);
    assert_eq!(look(&t, Kind::Text, Check::Fine, Status::DISABLED).opacity, DISABLED_SELECT);
    assert_eq!(look(&t, Kind::Pref, Check::Fine, Status::REST).h, Some(PREF_CONTROL));
    let text = look(&t, Kind::Text, Check::Fine, Status::FOCUS);
    assert_eq!((text.radius, text.bg, text.edge), (FLOAT_CHIP_RADIUS, t.toggle_hover(), t.accent_mix(0.6)));
    assert_eq!(unit_look(&t, false, Status::HOVER).edge, t.accent);
    assert_eq!(unit_look(&t, true, Status::HOVER).bg, Rgb::TRANSPARENT);
}
