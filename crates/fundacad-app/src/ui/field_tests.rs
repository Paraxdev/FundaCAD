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
    assert_eq!((rest.bg, rest.edge, rest.text, rest.pad), (t.field_bg, t.field_edge, FS_12, Pad::yx(S_2, S_3)));
    assert_ne!(look(&t, Kind::Param, Check::Fine, Status::HOVER).bg, rest.bg);
    let focus = look(&t, Kind::Param, Check::Fine, Status::FOCUS);
    assert_eq!(focus.edge, t.accent);
    assert_ne!(focus.bg, rest.bg);
    assert_eq!(look(&t, Kind::Param, Check::Error, Status::FOCUS).edge, t.error);
    assert_eq!(look(&t, Kind::Param, Check::Stale, Status::FOCUS).edge, t.warn);
    assert_eq!(look(&t, Kind::Text, Check::Fine, Status::DISABLED).opacity, DISABLED_SELECT);
    assert_eq!(look(&t, Kind::Pref, Check::Fine, Status::REST).h, Some(PREF_CONTROL));
}

#[test]
fn a_field_is_a_plain_well_and_only_high_contrast_outlines_it() {
    let edge = |id| look(&theme(id), Kind::Param, Check::Fine, Status::REST).edge;
    assert_eq!(edge(NOIR_ID), Rgb::TRANSPARENT);
    let outlined = crate::theme::palette::SHIPPED.iter().filter(|s| s.palette.control_edge.is_some());
    for s in outlined {
        assert_eq!(Some(edge(s.id)), s.palette.control_edge);
    }
}

#[test]
fn a_refused_value_tints_the_well_before_it_is_typed_into() {
    let t = theme(NOIR_ID);
    let bg = |c| look(&t, Kind::Param, c, Status::REST).bg;
    assert_ne!(bg(Check::Error), bg(Check::Fine));
    assert_ne!(bg(Check::Error), bg(Check::Stale));
}
