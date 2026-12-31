use gpui::{
    note_pointer, point, px, size, virtual_keyboard_held, Pixels, Point, PointerKind, TestAppContext, VisualTestContext,
};

use super::finger_tests::phone;
use super::polish_tests::{click, click_on, corner, editor, features, keys, read, run, sketch_on_xy, spot, View};
use crate::viewport::finger_tests::Hand;

fn rectangle(v: &View, cx: &mut VisualTestContext) {
    cx.simulate_resize(size(px(720.), px(360.)));
    sketch_on_xy(v, cx);
    let mut hand = Hand::new();
    keys(cx, "r");
    let (a, b) = (spot(v, cx, -41., -11.), spot(v, cx, 59., 18.));
    hand.drag(cx, a, b - a);
    assert_eq!(editor(v, cx, |e| e.entities.len()), 1);
    assert!(cx.debug_bounds("number-pad").is_none());
}

fn label(v: &View, cx: &mut VisualTestContext) -> Point<Pixels> {
    let c = read(v, cx, |v| v.placed_dims()[0].pill.c);
    point(px(c.x as f32), px(c.y as f32))
}

fn tap_label(v: &View, cx: &mut VisualTestContext) {
    note_pointer(PointerKind::Touch);
    let at = label(v, cx);
    Hand::new().tap(cx, at);
    assert!(cx.debug_bounds("number-pad").is_some());
    assert!(virtual_keyboard_held());
    assert!(!read(v, cx, |v| v.win.keyboard));
}

fn tap(cx: &mut VisualTestContext, ids: &[&'static str]) {
    let mut hand = Hand::new();
    for &id in ids {
        let at = cx.debug_bounds(id).unwrap_or_else(|| panic!("missing {id}")).center();
        hand.tap(cx, at);
    }
}

#[gpui::test]
fn a_rectangle_tap_validates_the_size_and_accepts_explicit_units(app: &mut TestAppContext) {
    let Some((v, cx)) = phone(app) else { return };
    rectangle(&v, cx);
    let drawn = features(&v, cx);
    tap_label(&v, cx);
    tap(cx, &["pad-key-24", "pad-key-39"]);
    assert_eq!(features(&v, cx), drawn);
    assert!(virtual_keyboard_held());
    tap(cx, &["pad-key-17", "pad-key-19", "pad-key-4", "pad-key-39"]);
    assert_eq!(editor(&v, cx, |e| e.entities[0]["width"].as_f64()), Some(50.8));
    assert!(!read(&v, cx, |v| v.sketch_typing() || v.win.keyboard));
    assert!(!virtual_keyboard_held());
    keys(cx, "ctrl-z");
    assert_eq!(features(&v, cx), drawn);
    note_pointer(PointerKind::Mouse);
}

#[gpui::test]
fn a_parameter_from_the_pad_stays_linked_and_cancel_keeps_the_formula(app: &mut TestAppContext) {
    let Some((v, cx)) = phone(app) else { return };
    rectangle(&v, cx);
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.edit(|doc| fundacad_core::params::edit::add_param(doc, "span", "78", "mm").map(drop), cx).unwrap();
        })
    });
    let before = read(&v, cx, |v| v.doc().unwrap().clone());
    tap_label(&v, cx);
    tap(cx, &["pad-key-2", "pad-key-100", "pad-key-9", "pad-key-19", "pad-key-39"]);
    assert!(!virtual_keyboard_held());
    let linked = read(&v, cx, |v| v.doc().unwrap().clone());
    let (id, key) = editor(&v, cx, |e| (e.feature.clone(), e.dims(0.)[0].key.clone()));
    assert_eq!(crate::sketch::dim_expr::binding(&linked, &id, &key).map(|(_, expr)| expr), Some("span/2"));
    assert_eq!(editor(&v, cx, |e| e.dims(0.)[0].value), 39.);
    tap_label(&v, cx);
    assert_eq!(read(&v, cx, |v| v.sketch_ui.typing.clone()), Some((key, "span/2".into())));
    tap(cx, &["pad-key-7", "pad-key-38"]);
    assert!(!virtual_keyboard_held());
    assert!(!read(&v, cx, |v| v.sketch_typing()));
    assert_eq!(read(&v, cx, |v| v.doc().unwrap().clone()), linked);
    keys(cx, "ctrl-z");
    assert_eq!(read(&v, cx, |v| v.doc().unwrap().clone()), before);
    note_pointer(PointerKind::Mouse);
}

#[gpui::test]
fn mouse_and_disabled_pad_keep_the_keyboard_edit(app: &mut TestAppContext) {
    let Some((v, cx)) = phone(app) else { return };
    rectangle(&v, cx);
    for (pointer, mode) in [(PointerKind::Mouse, 0), (PointerKind::Touch, 2)] {
        note_pointer(pointer);
        cx.update(|_, cx| crate::shell::numpad::set_mode(mode, cx));
        let at = label(&v, cx);
        click(cx, at);
        assert!(cx.debug_bounds("number-pad").is_none());
        assert!(!virtual_keyboard_held());
        assert!(read(&v, cx, |v| v.sketch_typing()));
        keys(cx, "3 7 enter");
        assert_eq!(editor(&v, cx, |e| e.entities[0]["width"].as_f64()), Some(37.));
        keys(cx, "ctrl-z");
    }
    note_pointer(PointerKind::Mouse);
    cx.update(|_, cx| crate::shell::numpad::set_mode(0, cx));
}

#[gpui::test]
fn a_keyboard_can_finish_or_cancel_a_dimension_started_on_the_pad(app: &mut TestAppContext) {
    let Some((v, cx)) = phone(app) else { return };
    rectangle(&v, cx);
    for (digit, keyboard) in [("pad-key-7", "0 enter"), ("pad-key-20", "escape")] {
        tap_label(&v, cx);
        tap(cx, &[digit]);
        keys(cx, keyboard);
        assert_eq!(editor(&v, cx, |e| e.entities[0]["width"].as_f64()), Some(80.));
        assert!(cx.debug_bounds("number-pad").is_none());
        assert!(!virtual_keyboard_held());
        assert!(!read(&v, cx, |v| v.sketch_typing() || v.win.keyboard));
    }
    note_pointer(PointerKind::Mouse);
}

#[gpui::test]
fn canceling_a_chamfer_size_keeps_the_picked_lines_and_previous_value(app: &mut TestAppContext) {
    let Some((v, cx)) = phone(app) else { return };
    sketch_on_xy(&v, cx);
    corner(&v, cx);
    let before = features(&v, cx);
    run(cx, "chamfer-sketch");
    click_on(&v, cx, -14., -1.5);
    click_on(&v, cx, 15., -3.5);
    keys(cx, "4");
    let pending = |cx: &mut VisualTestContext| editor(&v, cx, |e| (e.tool, e.fillet.clone(), e.entry.clone()));
    let picked = pending(cx);
    assert!(picked.1.is_some());
    assert_eq!(picked.2.as_deref(), Some("4"));
    note_pointer(PointerKind::Touch);
    for draft in [&["pad-key-7"][..], &["pad-key-24", "pad-key-39"][..]] {
        tap(cx, &["sketch-entry"]);
        tap(cx, draft);
        assert!(virtual_keyboard_held());
        tap(cx, &["pad-key-38"]);
        assert!(!virtual_keyboard_held());
        assert!(cx.debug_bounds("number-pad").is_none());
        assert_eq!(pending(cx), picked);
        assert_eq!(features(&v, cx), before);
    }
    keys(cx, "enter");
    assert_eq!(editor(&v, cx, |e| (e.entry.clone(), e.entities.len())), (None, 3));
    note_pointer(PointerKind::Mouse);
}

#[gpui::test]
fn the_chamfer_chip_takes_a_size_from_the_pad(app: &mut TestAppContext) {
    let Some((v, cx)) = phone(app) else { return };
    sketch_on_xy(&v, cx);
    corner(&v, cx);
    let before = features(&v, cx);
    run(cx, "chamfer-sketch");
    click_on(&v, cx, -14., -1.5);
    click_on(&v, cx, 15., -3.5);
    note_pointer(PointerKind::Touch);
    tap(cx, &["sketch-entry", "pad-key-19", "pad-key-27", "pad-key-18", "pad-key-39"]);
    assert_eq!(editor(&v, cx, |e| (e.entry.clone(), e.entities.len())), (None, 3));
    assert!(!virtual_keyboard_held());
    keys(cx, "ctrl-z");
    assert_eq!(features(&v, cx), before);
    note_pointer(PointerKind::Mouse);
}

#[gpui::test]
fn a_polygon_and_a_slot_take_their_sizes_from_the_pad(app: &mut TestAppContext) {
    let Some((v, cx)) = phone(app) else { return };
    sketch_on_xy(&v, cx);
    let size = |v: &View, cx: &mut VisualTestContext, i: usize, key: &str| {
        editor(v, cx, |e| e.entities[i][key].as_f64().unwrap())
    };
    let mut hand = Hand::new();
    let mut draw = |id, x, y, cx: &mut VisualTestContext| {
        run(cx, id);
        let at = spot(&v, cx, x, y);
        hand.tap(cx, at);
        note_pointer(PointerKind::Touch);
    };
    draw("polygon", -23., 7., cx);
    tap(cx, &["sketch:size:polygon:field:1", "pad-key-19", "pad-key-39"]);
    assert_eq!(editor(&v, cx, |e| (e.entities.len(), e.polygon_sides)), (0, 6), "two sides are refused");
    tap(
        cx,
        &[
            "sketch:size:polygon:field:1",
            "pad-key-6",
            "pad-key-11",
            "sketch:size:polygon:field:0",
            "pad-key-12",
            "pad-key-39",
        ],
    );
    assert_eq!((size(&v, cx, 0, "radius"), size(&v, cx, 0, "sides")), (4., 7.));

    draw("slot", 11., -8., cx);
    tap(cx, &["sketch:size:slot:field:0", "pad-key-6", "pad-key-39"]);
    tap(cx, &["sketch:size:slot-width:field:0", "pad-key-12", "pad-key-39"]);
    let ends = ["x1", "y1", "x2", "y2"].map(|k| size(&v, cx, 1, k));
    assert!(((ends[2] - ends[0]).hypot(ends[3] - ends[1]) - 7.).abs() < 2e-3, "{ends:?}");
    assert_eq!(size(&v, cx, 1, "width"), 4.);
    note_pointer(PointerKind::Mouse);
}
