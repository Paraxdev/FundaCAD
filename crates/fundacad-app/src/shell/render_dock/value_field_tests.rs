use std::cell::Cell;
use std::rc::Rc;

use super::{is_fraction, parse_amount, stale, Entry};

#[test]
fn a_fraction_a_bare_fraction_and_a_percent_all_set_the_same_value() {
    for text in ["0.5", ".5", "50%", "50 %", " 50% ", "0,5", "+.5"] {
        assert_eq!(parse_amount(text, 0.0, 1.0), Some(0.5), "{text}");
    }
    assert_eq!(parse_amount("12.5%", 0.0, 1.0), Some(0.125));
    assert_eq!(parse_amount("1.45", 1.0, 2.5), Some(1.45));
}

#[test]
fn a_typed_value_clamps_to_the_range_and_text_that_is_no_number_sets_nothing() {
    assert_eq!(parse_amount("150%", 0.0, 1.0), Some(1.0));
    assert_eq!(parse_amount("50", 0.0, 1.0), Some(1.0));
    assert_eq!(parse_amount("-.2", 0.0, 1.0), Some(0.0));
    assert_eq!(parse_amount("50%", 1.0, 2.5), Some(1.0));
    for text in ["", "%", "abc", "5 0", "inf", "NaN", "50%%"] {
        assert_eq!(parse_amount(text, 0.0, 1.0), None, "{text}");
    }
}

#[test]
fn only_a_zero_to_one_range_reads_as_a_fraction() {
    assert!(is_fraction(0.0, 1.0));
    assert!(!is_fraction(1.0, 2.5));
    assert!(!is_fraction(0.0, 10.0));
}

#[test]
fn the_first_key_replaces_the_value_shown_and_backspace_then_edits() {
    let mut e = Entry::new("f", "0.30".into(), (0.0, 1.0), Rc::new(|_, _| {}));
    e.put("7");
    e.put("5");
    e.put("%");
    assert_eq!(e.text, "75%");
    assert_eq!(e.value(), Some(0.75));
    e.back();
    assert_eq!(e.text, "75");
    let mut e = Entry::new("f", "0.30".into(), (0.0, 1.0), Rc::new(|_, _| {}));
    e.back();
    assert_eq!(e.text, "", "backspace on the selected value clears it");
}

#[test]
fn enter_sets_what_was_typed_and_escape_drops_it() {
    use gpui::{Keystroke, TestAppContext};

    let app = TestAppContext::single();
    let got = Rc::new(Cell::new(None));
    fn keys(cx: &mut gpui::App, s: &'static str) {
        for k in s.split(' ') {
            let mut ks = Keystroke::parse(k).unwrap();
            if ks.key.chars().count() == 1 {
                ks.key_char = Some(ks.key.clone());
            }
            assert!(super::key(&ks, cx), "{k}");
        }
    }
    let entry = |got: &Rc<Cell<Option<f32>>>| {
        let got = got.clone();
        Entry::new("f", "0.30".into(), (0.0, 1.0), Rc::new(move |v, _| got.set(Some(v))))
    };
    app.update(|cx| {
        super::begin(entry(&got), cx);
        assert!(super::is_active(cx, "f"));
        keys(cx, "4 0 % enter");
        assert_eq!(got.get(), Some(0.4));
        assert!(!super::is_active(cx, "f"));
        assert!(!super::key(&Keystroke::parse("a").unwrap(), cx), "no entry, no keys taken");

        got.set(None);
        super::begin(entry(&got), cx);
        keys(cx, "9 escape");
        assert_eq!(got.get(), None);

        super::begin(entry(&got), cx);
        keys(cx, "x enter");
        assert_eq!(got.get(), None, "text that is no number leaves the value");

        super::begin(entry(&got), cx);
        keys(cx, "enter");
        assert!(!super::is_active(cx, "f"));
        assert_eq!(got.get(), None, "the value shown is rounded, so left alone it sets nothing");
        super::begin(entry(&got), cx);
        keys(cx, "0 . 3 0 enter");
        assert_eq!(got.get(), Some(0.3), "typed out it does");
    });
}

#[test]
fn an_entry_whose_field_was_not_drawn_in_the_frame_before_is_stale() {
    let mut slot = Some(Entry::new("f", "0.30".into(), (0.0, 1.0), Rc::new(|_, _| {})));
    assert!(!stale(&slot), "the frame that begins the entry counts as drawn");
    slot.as_ref().unwrap().drawn.set(true);
    assert!(!stale(&slot), "drawn again, so kept");
    assert!(stale(&slot), "not drawn since, so dropped");
    slot = None;
    assert!(!stale(&slot));
}
