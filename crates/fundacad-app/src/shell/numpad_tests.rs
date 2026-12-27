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
        close();
        set_mode(0, cx);
        assert!(!virtual_keyboard_held());
    });
}
