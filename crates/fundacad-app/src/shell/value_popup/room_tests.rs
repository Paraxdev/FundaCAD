use gpui::{px, Bounds};

use super::{fit, follow, over, place, set_box, set_rail_left, set_size, Card, Foot, Room, Side, Spot};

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

const VIEW: (f32, f32, f32, f32) = (100., 50., 900., 650.);

fn covers(at: (f32, f32), size: (f32, f32), cursor: (f32, f32)) -> bool {
    cursor.0 >= at.0 && cursor.0 <= at.0 + size.0 && cursor.1 >= at.1 && cursor.1 <= at.1 + size.1
}

#[test]
fn a_dragged_chip_rides_below_and_right_of_the_cursor() {
    assert_eq!(follow((400., 300.), (220., 34.), VIEW, 16., &[]), (416., 316.));
}

#[test]
fn a_dragged_chip_flips_to_the_cursors_other_side_at_the_view_edges_and_never_covers_it() {
    let size = (220., 34.);
    for cursor in [(890., 300.), (400., 640.), (895., 645.), (105., 55.), (700., 630.)] {
        let at = follow(cursor, size, VIEW, 16., &[]);
        assert!(at.0 >= VIEW.0 && at.0 + size.0 <= VIEW.2, "{cursor:?} put it at {at:?}");
        assert!(at.1 >= VIEW.1 && at.1 + size.1 <= VIEW.3, "{cursor:?} put it at {at:?}");
        assert!(!covers(at, size, cursor), "{cursor:?} is under the chip at {at:?}");
    }
    assert_eq!(follow((890., 640.), size, VIEW, 16., &[]), (654., 590.));
}

#[test]
fn a_dragged_chip_wider_than_the_view_starts_at_its_left() {
    assert_eq!(follow((500., 300.), (1000., 34.), VIEW, 16., &[]).0, 100.);
}

#[test]
fn a_dragged_chip_steps_to_another_side_of_the_cursor_off_the_inspect_card_and_the_rail_foot() {
    let size = (220., 34.);
    let card = (700., 100., f32::INFINITY, 500.);
    let at = follow((600., 300.), size, VIEW, 16., &[card]);
    assert_eq!(at, (364., 316.));
    let foot = (f32::NEG_INFINITY, 560., 300., 660.);
    let at = follow((200., 520.), size, VIEW, 16., &[foot]);
    assert_eq!(at, (216., 470.));
    assert!(!covers(at, size, (200., 520.)));
}

#[test]
fn a_dragged_chip_with_no_clear_side_keeps_right_of_and_below_the_cursor() {
    let everywhere = (f32::NEG_INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::INFINITY);
    assert_eq!(follow((400., 300.), (220., 34.), VIEW, 16., &[everywhere]), (416., 316.));
}

#[test]
fn a_popup_goes_over_the_buttons_and_the_sheet_under_it() {
    let at = |x: f32, y: f32, w: f32, h: f32| Bounds::new(gpui::point(px(x), px(y)), gpui::size(px(w), px(h)));
    let (buttons, sheet) = (at(216., 770., 188., 52.), at(8., 420., 396., 340.));
    let spot = Spot { x: 118., y: 740., cap: None };
    assert_eq!(over(spot, (222., 50.), 863., &[], 12.), 740., "nothing below, it stays");
    assert_eq!(over(spot, (222., 50.), 780., &[], 12.), 730., "the keyboard's edge");
    assert_eq!(over(spot, (222., 50.), 863., &[sheet, buttons], 12.), 358.);
    assert_eq!(over(spot, (90., 50.), 863., &[buttons], 12.), 740., "beside the buttons");
    assert_eq!(over(Spot { y: 300., ..spot }, (222., 50.), 863., &[sheet], 12.), 300.);
    let high = at(0., 40., 412., 200.);
    assert_eq!(over(Spot { y: 90., ..spot }, (222., 50.), 863., &[high], 12.), 252., "under a sheet at the top");
}

#[test]
fn a_popup_made_larger_keeps_off_the_help_at_the_bottom() {
    let help = Bounds::new(gpui::point(px(488.), px(892.)), gpui::size(px(720.), px(60.)));
    set_box("pill", Side::Middle, Some(help));
    set_rail_left(1232.);
    let top = |scale: u32| {
        crate::shell::layout::set_scale(crate::shell::layout::Area::Values, scale);
        let at = gpui::point(px(1400.), px(1100.));
        let h = 36. * scale as f32 / 100.;
        set_size(322., h, false);
        (fit(at, Some((1400., 113., 276.)), 1000., M).0.y.as_f32(), h)
    };
    assert_eq!(top(100).0, 1100., "as before, the window holds it");
    let (y, h) = top(150);
    assert_eq!(y + h, 892. - M);
    crate::shell::layout::set_scale(crate::shell::layout::Area::Values, 100);
}
