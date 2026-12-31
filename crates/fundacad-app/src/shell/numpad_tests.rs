use super::*;
use crate::shell::regions::tests::bare;
use std::prelude::v1::test;

#[test]
fn automatic_keeps_the_mouse_keyboard_and_uses_the_pad_for_pen_and_finger() {
    for kind in [PointerKind::Mouse, PointerKind::Touch, PointerKind::Pen, PointerKind::Eraser] {
        assert_eq!(wanted(0, kind), matches!(kind, PointerKind::Pen | PointerKind::Touch));
        assert!(wanted(1, kind));
        assert!(!wanted(2, kind));
    }
}

#[test]
fn a_saved_position_cannot_hide_a_value_or_push_the_pad_out_on_a_turn() {
    for (w, h) in [(891., 412.), (780., 360.), (412., 891.), (960., 600.), (1600., 900.)] {
        let area = compact::Layout { w, h, ..Default::default() };
        for (x, y) in [(20., 20.), (w * 0.5, h * 0.5), (w - 30., h - 15.)] {
            let at = point(px(x), px(y));
            let pos = place(area, at, Some(at));
            let b = Bounds::new(pos, size(px(W), px(H)));
            assert!(!b.contains(&at));
            assert!(b.left() >= px(0.) && b.right() <= px(w) && b.top() >= px(0.) && b.bottom() <= px(h));
        }
    }
}

#[test]
fn a_phone_keeps_its_title_bar_clear_of_the_pad_when_there_is_room() {
    let at = point(px(560.), px(40.));
    let top = |w: f32, h: f32, tight: bool| {
        let area = compact::Layout { on: true, tight, w, h, ..Default::default() };
        let f = footprint(area);
        assert!(f.w <= w && f.h <= h);
        (f.side, place(area, at, Some(point(px(0.), px(0.)))).y.as_f32())
    };
    assert_eq!(top(891., 412., false), (false, 50.));
    assert_eq!(top(780., 330., false), (true, 50.));
    assert_eq!(top(568., 270., false).0, true);
    assert!(top(568., 270., false).1 < 50.);
    assert_eq!(top(780., 330., true), (false, 5.));
}

#[test]
fn one_bracket_key_opens_and_closes() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    cx.update(|w, cx| {
        set_mode(1, cx);
        keyed("77|", "mm", point(px(100.), px(100.)), w, cx);
        let target = TARGET.with_borrow(Clone::clone).unwrap();
        let field = target.input.upgrade().unwrap();
        let mut enter = |keys: &[&str], expected: &str| {
            for k in keys {
                apply(k, &target, 0.5, w, cx);
            }
            assert_eq!(field.read(cx).value().to_string(), expected);
        };
        enter(&["()", "2", "+", "()", "3", "()", "()"], "(2+(3))");
        enter(&["×", "()"], "(2+(3))*(");
        enter(&["C", "sin", "3", "0", "()", "+", "1"], "sin(30)+1");
        enter(&["C", "max", "2", ",", "()"], "max(2,()");
        close();
        set_mode(0, cx);
    });
}

#[test]
fn functions_leave_the_caret_inside_and_step_keys_evaluate_the_result() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    cx.update(|w, cx| {
        set_mode(1, cx);
        keyed("77|", "mm", point(px(100.), px(100.)), w, cx);
        let target = TARGET.with_borrow(Clone::clone).unwrap();
        let field = target.input.upgrade().unwrap();
        let mut enter = |keys: &[&str], expected: &str| {
            for k in keys {
                apply(k, &target, 0.5, w, cx);
            }
            assert_eq!(field.read(cx).value().to_string(), expected);
        };
        enter(&["sqrt", "9"], "sqrt(9)");
        enter(&["+Δ"], "3.5");
        enter(&["C", "1", "/", "4", "in"], "1/4in");
        enter(&["−Δ"], "5.85");
        enter(&["⌫"], "5.8");
        enter(&["±", "±"], "5.8");
        enter(&["C", "1", "≤", "2"], "1<=2");
        enter(&["C", "@C", "+", "@fx"], "C+fx");
        enter(&["C", "max", "2"], "max(2)");
        close();
        set_mode(0, cx);
        assert!(!virtual_keyboard_held());
    });
}

#[test]
fn the_fraction_picker_keeps_signs_units_and_expressions_separate() {
    for (raw, expected) in [
        ("03", "3/16"),
        ("3/", "3/16"),
        ("8µm", "8/16µm"),
        ("-5in", "-5/16in"),
        ("7/8 mm", "7/16 mm"),
        ("-2 3/8", "-2 3/16"),
        ("2*", "2*1/16"),
    ] {
        let mut range = raw.len()..raw.len();
        let part = Fraction::start(raw, &mut range).unwrap();
        let mut actual = raw.to_owned();
        actual.replace_range(range, &part.value(16));
        assert_eq!(actual, expected);
    }
    for raw in ["3.25", "2+7", "width", "3/8+2"] {
        assert!(Fraction::start(raw, &mut (raw.len()..raw.len())).is_none());
    }
    assert!(Fraction::start("157", &mut (1..1)).is_none());
}

#[test]
fn a_mixed_inch_length_is_one_edit_and_an_exact_value() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    cx.update(|w, cx| {
        set_mode(1, cx);
        keyed("77|", "mm", point(px(153.), px(92.)), w, cx);
        let target = TARGET.with_borrow(Clone::clone).unwrap();
        let field = target.input.upgrade().unwrap();
        let mut enter = |keys: &[&str], expected: &str| {
            for k in keys {
                apply(k, &target, 0.5, w, cx);
            }
            assert_eq!(field.read(cx).value().to_string(), expected);
        };
        enter(&["½", "smaller"], "77");
        enter(&["/512"], "1/512");
        enter(&["C", "2", "½", "mixed", "larger", "larger"], "2");
        enter(&["/8", "in"], "2 3/8in");
        assert_eq!(PAGE.get(), 0);
        let length = inspector::parse_in(Kind::Length, &field.read(cx).value(), 1.).unwrap();
        assert!((length - 60.325).abs() < 1e-10);
        close();
        set_mode(0, cx);
    });
}

#[test]
fn sign_preserves_simple_and_mixed_inch_lengths_before_and_after_a_fraction_pick() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    cx.update(|w, cx| {
        set_mode(1, cx);
        keyed("77|", "mm", point(px(153.), px(92.)), w, cx);
        let target = TARGET.with_borrow(Clone::clone).unwrap();
        let field = target.input.upgrade().unwrap();
        let mut enter = |keys: &[&str], expected: &str, mm: f64| {
            for k in keys {
                apply(k, &target, 0.5, w, cx);
            }
            let raw = field.read(cx).value().to_string();
            assert_eq!(raw, expected);
            let length = inspector::parse_in(Kind::Length, &raw, 1.).unwrap();
            assert!((length - mm).abs() < 1e-10, "{raw} gave {length} mm");
        };
        enter(&["½", "/2", "in", "±"], "-1/2in", -12.7);
        enter(&["±"], "1/2in", 12.7);
        enter(&["C", "2", "½", "mixed", "larger", "larger", "/8", "in", "±"], "-2 3/8in", -60.325);
        enter(&["±"], "2 3/8in", 60.325);
        enter(&["C", "3", "±", "½", "mixed", "/4", "in"], "-3 1/4in", -82.55);
        enter(&["C", "2", "+", "3", "±"], "-(2+3)", -5.);
        enter(&["±"], "2+3", 5.);
        close();
        set_mode(0, cx);
    });
}
