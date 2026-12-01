use super::{place, Card, Foot, Room, Spot};

const M: f32 = 12.;

fn room(card: Option<Card>) -> Room {
    Room { left: 287., right: 628., card, ..Room::default() }
}

#[test]
fn a_popup_that_fits_beside_the_gizmo_stays_on_one_row() {
    let s = place(200., 113., 380., (200., 30.), 200., room(None), M);
    assert_eq!(s, Spot { x: 313., y: 380., cap: None });
}

#[test]
fn a_popup_wider_than_the_room_between_the_left_cards_and_the_view_controls_wraps_inside_it() {
    let s = place(500., 113., 380., (367., 30.), 367., room(None), M);
    assert_eq!(s.cap, Some(341.));
    assert_eq!(s.x, 287.);
    assert!(s.x + 341. <= 628.);
}

#[test]
fn a_wrapped_popup_keeps_its_cap_from_the_width_it_wants_on_one_row() {
    let s = place(500., 113., 380., (300., 64.), 367., room(None), M);
    assert_eq!(s.cap, Some(341.));
    assert!(s.x + 300. <= 628.);
}

#[test]
fn level_with_the_inspect_card_the_popup_keeps_left_of_it() {
    let card = Card { left: 700., top: 160., bottom: 600. };
    let wide = Room { left: 287., right: 1068., card: Some(card), ..Room::default() };
    let s = place(650., 113., 380., (367., 30.), 367., wide, M);
    assert_eq!(s.y, 380.);
    assert!(s.x + 367. <= 688.);
    assert_eq!(s.cap, None);
}

#[test]
fn with_no_room_beside_the_inspect_card_the_popup_goes_below_it() {
    let card = Card { left: 330., top: 160., bottom: 500. };
    let s = place(500., 113., 380., (367., 30.), 367., room(Some(card)), M);
    assert_eq!(s.y, 512.);
    assert_eq!(s.cap, Some(341.));
}

#[test]
fn a_popup_above_or_below_the_inspect_card_ignores_it() {
    let card = Card { left: 330., top: 160., bottom: 300. };
    let s = place(200., 113., 400., (200., 30.), 200., room(Some(card)), M);
    assert_eq!(s, Spot { x: 313., y: 400., cap: None });
}

#[test]
fn level_with_the_view_cube_the_popup_keeps_left_of_it() {
    let cube = Card { left: 520., top: 14., bottom: 148. };
    let s = place(400., 16., 60., (200., 30.), 200., Room { cube: Some(cube), ..room(None) }, M);
    assert_eq!(s.y, 60.);
    assert!(s.x + 200. <= 508., "{s:?}");
}

#[test]
fn below_the_view_cube_the_popup_still_keeps_left_of_the_inspect_card_under_it() {
    let cube = Card { left: 420., top: 14., bottom: 148. };
    let card = Card { left: 500., top: 160., bottom: 400. };
    let r = Room { left: 287., right: 628., card: Some(card), cube: Some(cube), foot: None };
    let s = place(300., 16., 60., (200., 30.), 200., r, M);
    assert_eq!(s.y, 160.);
    assert!(s.x + 200. <= 488., "{s:?}");
}

#[test]
fn level_with_the_rail_foot_the_popup_keeps_right_of_its_labels() {
    let foot = Foot { right: 400., top: 600., bottom: 760. };
    let r = Room { foot: Some(foot), ..room(None) };
    let s = place(300., 16., 640., (200., 30.), 200., r, M);
    assert_eq!(s.y, 640.);
    assert!(s.x >= 412., "{s:?}");
    let s = place(300., 16., 500., (200., 30.), 200., r, M);
    assert_eq!(s, Spot { x: 316., y: 500., cap: None });
}

#[test]
fn with_no_room_beside_the_rail_foot_the_popup_goes_above_it() {
    let foot = Foot { right: 560., top: 600., bottom: 760. };
    let s = place(300., 16., 640., (200., 30.), 200., Room { foot: Some(foot), ..room(None) }, M);
    assert_eq!(s.y, 558.);
}

#[test]
fn dropped_below_the_inspect_card_under_the_view_cube_the_popup_has_the_full_width_again() {
    let cube = Card { left: 520., top: 14., bottom: 148. };
    let card = Card { left: 330., top: 40., bottom: 300. };
    let r = Room { left: 287., right: 628., card: Some(card), cube: Some(cube), foot: None };
    let s = place(500., 113., 60., (367., 30.), 367., r, M);
    assert_eq!(s.y, 312.);
    assert_eq!(s.cap, Some(341.), "{s:?}");
}
