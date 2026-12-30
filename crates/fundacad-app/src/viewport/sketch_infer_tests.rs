use gpui::{Modifiers, MouseButton, TestAppContext};

use super::polish_tests::{click_on, editor, features, keys, run, shapes, sketch_on_xy, spot};
use crate::shell::test_app::open;
use crate::sketch::snap::Kind;

#[gpui::test]
fn ctrl_turns_snapping_off_for_the_preview_and_the_click(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    run(cx, "line");
    click_on(&v, cx, -30., 10.);
    let at = spot(&v, cx, -61.4, 10.7);
    let shown = |cx: &mut _| {
        editor(&v, cx, |e| {
            let pv = e.preview().unwrap();
            (e.cursor.as_ref().unwrap().kind == Kind::Free, pv["y2"] == pv["y1"])
        })
    };
    cx.simulate_mouse_move(at, None, Modifiers::none());
    assert_eq!(shown(cx), (false, true));
    cx.simulate_modifiers_change(Modifiers::control());
    assert_eq!(shown(cx), (true, false));
    cx.simulate_modifiers_change(Modifiers::none());
    assert_eq!(shown(cx), (false, true));
    cx.simulate_mouse_move(at, None, Modifiers { alt: true, ..Modifiers::control() });
    assert_eq!(shown(cx), (false, true));
    cx.simulate_mouse_move(at, None, Modifiers::control());
    assert_eq!(shown(cx), (true, false));

    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::control());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::control());
    cx.run_until_parked();
    assert_eq!(shapes(&v, cx), 1);
    let line = editor(&v, cx, |e| (e.entities[0].clone(), e.constraints.clone()));
    assert!(line.1.is_empty(), "{:?}", line.1);
    let y = line.0["y2"].as_f64().unwrap();
    assert!((y - 10.7).abs() < 0.2 && y != 10., "{y}");
}
