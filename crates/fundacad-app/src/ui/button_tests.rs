use super::*;
// gpui::* brings its own `test` attribute in through the glob.
use crate::theme::palette::NOIR_ID;
use crate::ui::tokens::tests::theme;
use std::prelude::v1::test;

#[test]
fn button_states_use_the_tokens() {
    let t = theme(NOIR_ID);
    let rest = look(&t, Variant::Secondary, Size::Default, Status::REST);
    assert_eq!((rest.radius, rest.pad, rest.text, rest.edge_w), (R_LG, Pad::yx(S_3, S_4), FS_12, BORDER));
    assert_eq!((rest.bg, rest.edge), (t.kbd_bg(), t.kbd_line()));
    let hover = look(&t, Variant::Secondary, Size::Default, Status::HOVER);
    assert_eq!((hover.bg, hover.edge), (t.kbd_line(), t.accent_mix(0.45)));
    assert_eq!(look(&t, Variant::Plain, Size::Default, Status::REST).radius, R_LG);
    let p = look(&t, Variant::Primary, Size::Default, Status::HOVER);
    assert_eq!((p.bg, p.fg, p.weight), (t.accent_hot, t.on_accent, W_600));
    assert_eq!(look(&t, Variant::Primary, Size::Default, Status::DISABLED).opacity, DISABLED);
    let pref = look(&t, Variant::Secondary, Size::Pref, Status::REST);
    assert_eq!((pref.h, pref.text), (Some(PREF_CONTROL), FS_13));
    let on = look(&t, Variant::Plain, Size::Default, Status::ON);
    assert_eq!((on.bg, on.edge, on.fg), (t.accent_tint, t.accent, t.accent_hot));
    assert_eq!(look(&t, Variant::Primary, Size::Default, Status::FOCUS).shadow.len(), 2);
    assert_eq!(look(&t, Variant::Ghost, Size::Default, Status::HOVER).bg, Rgb::TRANSPARENT);
    assert_eq!(look(&t, Variant::Danger, Size::Default, Status::DISABLED).bg, t.kbd_bg());
}

#[test]
fn a_link_is_bare_text() {
    let t = theme(NOIR_ID);
    let rest = look(&t, Variant::Link, Size::Pref, Status::REST);
    assert_eq!((rest.edge_w, rest.pad, rest.h, rest.text, rest.fg), (0., Pad::ZERO, None, FS_12, t.text_dim));
    assert_eq!(look(&t, Variant::Link, Size::Default, Status::HOVER).fg, t.text);
}

#[test]
fn a_pressed_button_shrinks_to_0_97_and_a_link_stays() {
    let t = theme(NOIR_ID);
    for v in [Variant::Plain, Variant::Secondary, Variant::Primary, Variant::Danger] {
        let (rest, l) = (look(&t, v, Size::Pref, Status::HOVER), look(&t, v, Size::Pref, Status::ACTIVE));
        let d = rest.h.unwrap() * 0.015;
        assert!((l.inset.1 - d).abs() < 1e-4 && (l.h.unwrap() - rest.h.unwrap() * 0.97).abs() < 1e-4, "{v:?}");
        assert_eq!(l.pad, Pad(0., S_4 - l.inset.0, 0., S_4 - l.inset.0), "{v:?}");
    }
    let l = look(&t, Variant::Secondary, Size::Default, Status::ACTIVE);
    assert!(l.inset.1 > 0. && l.pad.0 < S_3, "{:?}", (l.inset, l.pad));
    let link = look(&t, Variant::Link, Size::Default, Status::ACTIVE);
    assert_eq!(link, look(&t, Variant::Link, Size::Default, Status::HOVER));
}
