use gpui::{px, Modifiers, MouseButton, TestAppContext};

use super::polish_tests::{click, click_on, editor, features, keys, read, run, settle, shapes, sketch_on_xy, spot};
use crate::shell::test_app::open;
use crate::sketch::hold::Hold;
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

#[gpui::test]
fn an_open_sketch_counts_what_moves_and_goes_from_one_open_end_to_the_next(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    let seen = |cx: &mut _| read(&v, cx, |v| (v.sketch_hold(), v.sketch_open_ends()));
    assert_eq!(seen(cx), (None, (0, None)));
    run(cx, "line");
    click_on(&v, cx, -34., -13.);
    click_on(&v, cx, 41., 22.);
    keys(cx, "escape escape");
    let (hold, ends) = seen(cx);
    let id = editor(&v, cx, |e| e.entities[0]["id"].as_str().unwrap().to_string());
    assert_eq!((hold, ends), (Some(Hold::Loose(vec![id])), (2, None)));
    assert!(cx.debug_bounds("palette-held").is_some() && cx.debug_bounds("palette-open-ends").is_some());

    let row = cx.debug_bounds("palette-open-ends").unwrap().center();
    for (i, end) in [(0, "1"), (1, "2"), (0, "1")] {
        click(cx, row);
        settle(&v, cx);
        assert_eq!(seen(cx).1, (2, Some(i)));
        let e = editor(&v, cx, |e| e.entities[0].clone());
        let at = spot(&v, cx, e[format!("x{end}")].as_f64().unwrap(), e[format!("y{end}")].as_f64().unwrap());
        let middle = read(&v, cx, |v| v.win.bounds.center());
        assert!((at.x - middle.x).abs() < px(2.) && (at.y - middle.y).abs() < px(2.), "{at:?} {middle:?}");
    }
}
