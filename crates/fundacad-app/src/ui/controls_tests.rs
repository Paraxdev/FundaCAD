use super::*;
// gpui::* brings its own `test` attribute in through the glob.
use crate::theme::palette::NOIR_ID;
use crate::ui::tokens::tests::theme;
use std::prelude::v1::test;

#[test]
fn control_states_use_the_tokens() {
    let t = theme(NOIR_ID);
    assert_eq!(slider_look(&t, Status::REST).0, t.accent);
    assert_eq!(slider_look(&t, Status::HOVER).0, t.accent_hot);
    assert_eq!(slider_look(&t, Status::DISABLED).0, t.text_mute);
    let off = check_look(&t, Status::REST);
    assert_eq!((off.w, off.bg, off.edge), (Some(CHECK), t.check_off, t.text_mute));
    assert_eq!(check_look(&t, Status::ON).bg, t.accent);
    let seg = seg_look(&t, Status::REST);
    assert_eq!((seg.min_w, seg.h, seg.fg), (Some(SEG_MIN_W), Some(PREF_CONTROL), t.text_dim));
    let on = seg_look(&t, Status::ON);
    assert_eq!((on.bg, on.fg, on.weight), (t.accent_tint_2, t.accent_hot, W_600));
    assert_eq!(seg_look(&t, Status::HOVER).bg, t.raised);
}

#[test]
fn a_segment_can_be_disabled() {
    let seg = Segmented::new("s", "a").option("a", "A").option("b", "B").disable_last(true);
    assert_eq!(seg.off, vec![false, true]);
    assert_eq!(seg.disabled(true).off, vec![true, true]);
    assert_eq!(seg_look(&theme(NOIR_ID), Status::DISABLED).opacity, DISABLED);
}
