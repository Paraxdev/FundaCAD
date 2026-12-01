use super::*;
// gpui::* brings its own `test` attribute in through the glob.
use crate::theme::palette::NOIR_ID;
use crate::ui::tokens::tests::theme;
use std::prelude::v1::test;

#[test]
fn shortcut_keys_use_the_tokens() {
    let t = theme(NOIR_ID);
    let kbd = sc_kbd_look(&t);
    assert_eq!(
        (kbd.min_w, kbd.pad, kbd.edge, kbd.bg, kbd.fg),
        (Some(SC_KEY_MIN_W), Pad::yx(S_0, S_2), t.line_strong, t.bg, t.accent_hot)
    );
    let key = sc_key_look(&t, false, Status::REST);
    assert_eq!((key.h, key.edge, key.fg), (Some(SC_KEY_H), t.line_strong, t.accent_hot));
    assert_eq!(sc_key_look(&t, false, Status::HOVER).edge, t.accent);
    assert_eq!(sc_key_look(&t, true, Status::REST).fg, t.text_mute);
    let capturing = sc_key_look(&t, true, Status::ON);
    assert_eq!((capturing.bg, capturing.edge, capturing.fg), (t.accent_tint, t.accent, t.accent_hot));
}
