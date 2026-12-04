use super::*;
// gpui::* brings its own `test` attribute in through the glob.
use crate::theme::palette::NOIR_ID;
use crate::ui::tokens::tests::theme;
use std::prelude::v1::test;

#[test]
fn select_states_use_the_tokens() {
    let t = theme(NOIR_ID);
    let rest = look(&t, false, Status::REST);
    assert_eq!((rest.bg, rest.edge, rest.text, rest.radius), (t.toggle_hover(), t.kbd_line(), FS_11, R_LG));
    let hover = look(&t, false, Status::HOVER);
    assert_eq!((hover.edge, hover.bg, hover.weight), (t.edge_hover(), t.raised, W_500));
    assert_eq!(look(&t, false, Status::FOCUS).edge, t.accent_mix(0.6));
    assert_eq!(look(&t, false, Status::ON).edge, t.accent);
    assert_eq!(look(&t, false, Status::DISABLED).opacity, DISABLED_SELECT);
    let pref = look(&t, true, Status::REST);
    assert_eq!((pref.h, pref.min_w, pref.text), (Some(PREF_CONTROL), Some(PREF_MIN_W), FS_13));
}

#[test]
fn a_focused_select_draws_the_focus_ring() {
    let t = theme(NOIR_ID);
    let ring = css_shadow(0., 0., 0., FOCUS_RING, t.accent_glow());
    assert!(!look(&t, false, Status::REST).shadow.contains(&ring));
    assert_eq!(look(&t, false, Status::FOCUS).shadow.last(), Some(&ring));
}

#[test]
fn the_arrows_home_and_end_skip_disabled_rows_and_stop_at_the_ends() {
    let d = [true, false, false, true, false, true];
    assert_eq!(roving("home", Some(4), &d), Some(1));
    assert_eq!(roving("end", None, &d), Some(4));
    assert_eq!(roving("down", Some(2), &d), Some(4));
    assert_eq!(roving("down", Some(4), &d), Some(4));
    assert_eq!(roving("up", Some(1), &d), Some(1));
    assert_eq!(roving("up", Some(4), &d), Some(2));
    assert_eq!(roving("down", None, &d), Some(1));
    assert_eq!(roving("up", None, &d), Some(4));
    assert_eq!(roving("left", Some(2), &d), None);
    assert_eq!(roving("down", Some(0), &[true, true]), None);
}

#[test]
fn the_list_opens_on_the_selected_row_or_the_first_enabled_one() {
    let d = [true, false, false];
    assert_eq!(roving_stop(Some(2), &d), Some(2));
    assert_eq!(roving_stop(Some(0), &d), Some(1));
    assert_eq!(roving_stop(None, &d), Some(1));
}

#[test]
fn type_ahead_cycles_a_repeated_letter_and_keeps_a_fitting_word() {
    let rows: Vec<(SharedString, bool)> =
        [("Normal", false), ("Performance", false), ("Potato", false), ("Pixel", true)]
            .map(|(l, d)| (l.into(), d))
            .to_vec();
    assert_eq!(type_ahead("p", Some(0), &rows), Some(1));
    assert_eq!(type_ahead("pp", Some(1), &rows), Some(2));
    assert_eq!(type_ahead("ppp", Some(2), &rows), Some(1));
    assert_eq!(type_ahead("po", Some(1), &rows), Some(2));
    assert_eq!(type_ahead("pe", Some(1), &rows), Some(1));
    assert_eq!(type_ahead("pi", Some(0), &rows), None);
    assert_eq!(type_ahead("n", None, &rows), Some(0));
}
