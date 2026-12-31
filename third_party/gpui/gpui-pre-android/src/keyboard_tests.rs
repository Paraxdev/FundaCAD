use super::{Composing, Keyboard};

#[test]
fn another_field_starts_the_input_method_over() {
    let mut composing = Composing::default();
    assert!(composing.moves_to(Some("width")));
    assert!(!composing.moves_to(Some("width")), "typing goes on in the same field");
    assert!(composing.moves_to(Some("height")));
    assert!(!composing.moves_to(None));
    assert!(composing.moves_to(Some("height")), "the text it kept has been settled in between");
}

#[test]
fn a_field_shows_it_and_leaving_hides_it() {
    let mut k = Keyboard::default();
    assert_eq!(k.sync(false, false), None);
    assert_eq!(k.sync(true, false), Some(true));
    assert_eq!(k.sync(true, true), None);
    k.ask();
    assert_eq!(k.sync(true, true), None, "a tap in the field while it is up");
    assert_eq!(k.sync(false, true), Some(false));
}

#[test]
fn a_closed_one_comes_back_only_when_asked_for() {
    let mut k = Keyboard::default();
    k.ask();
    assert_eq!(k.sync(false, false), Some(true));
    assert_eq!(k.sync(false, true), None);
    assert_eq!(k.sync(false, false), None, "the user closed it");
    k.ask();
    assert_eq!(k.sync(false, false), Some(true));
    k.rest();
    assert_eq!(k.sync(false, true), Some(false));
}

#[test]
fn a_field_the_app_focused_itself_waits_for_a_tap() {
    let mut k = Keyboard::default();
    k.rest();
    assert_eq!(k.sync(false, false), None);
    assert_eq!(k.sync(true, false), None);
    k.ask();
    assert_eq!(k.sync(true, false), Some(true));
    assert_eq!(k.sync(false, true), Some(false));
    assert_eq!(k.sync(true, false), Some(true), "the next field is an ordinary one");
}

#[test]
fn a_value_that_closes_leaves_the_keyboard_to_the_field_tapped() {
    let mut k = Keyboard::default();
    k.ask();
    assert_eq!(k.sync(false, false), Some(true));
    k.ask();
    k.rest();
    assert_eq!(k.sync(true, true), None);
}

#[test]
fn it_moves_nothing_from_under_a_finger() {
    let mut k = Keyboard::default();
    assert_eq!((k.covers(740, false), k.lifted()), (Some(740), None));
    assert_eq!((k.covers(812, true), k.covers(0, true)), (None, None));
    assert_eq!((k.lifted(), k.lifted()), (Some(0), None));
    k.covers(812, true);
    assert_eq!((k.covers(740, false), k.lifted()), (Some(740), None));
}
