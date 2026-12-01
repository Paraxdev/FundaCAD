use super::*;
// gpui::* brings its own `test` attribute in through the glob.
use crate::theme::palette::NOIR_ID;
use crate::ui::tokens::tests::theme;
use std::prelude::v1::test;

#[test]
fn switch_states_use_the_tokens() {
    let t = theme(NOIR_ID);
    let (track, knob, x) = switch_look(&t, SwitchKind::Float, Status::REST);
    assert_eq!((track.w, track.h, knob.w, track.bg), (Some(FT_SWITCH_W), Some(FT_SWITCH_H), Some(FT_KNOB), t.raised_2));
    assert_eq!(x, 3.);
    let (track, knob, x) = switch_look(&t, SwitchKind::Float, Status::ON);
    assert_eq!((track.bg, knob.bg, x), (t.accent, t.on_accent, 19.));
    let (track, ..) = switch_look(&t, SwitchKind::Param, Status::ON);
    assert_eq!((track.w, track.edge), (Some(PARAM_SWITCH_W), t.accent));
    assert_eq!(switch_look(&t, SwitchKind::Param, Status::DISABLED).0.opacity, DISABLED_SWITCH);
    assert_eq!(row_look(&t, Status::HOVER).bg, t.toggle_hover());
}
