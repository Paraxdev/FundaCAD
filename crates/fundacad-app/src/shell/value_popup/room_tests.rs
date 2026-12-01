use super::{place, Card, Room, Spot};

const M: f32 = 12.;

fn room(card: Option<Card>) -> Room {
    Room { left: 287., right: 628., card }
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
    let wide = Room { left: 287., right: 1068., card: Some(card) };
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
