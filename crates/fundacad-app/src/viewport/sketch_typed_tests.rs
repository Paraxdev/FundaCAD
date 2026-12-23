use gpui::{point, px, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext};

use super::polish_tests::{click_on, corner, editor, keys, read, run, shapes, sketch_on_xy, spot, type_size};
use crate::i18n;
use crate::shell::test_app::open;

#[gpui::test]
fn a_chamfer_typed_in_inches_is_set_in_inches(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    crate::settings::write("unit", &"in");
    sketch_on_xy(&v, cx);
    corner(&v, cx);
    let drawn = editor(&v, cx, |e| e.entities.clone());
    let pick = |cx: &mut VisualTestContext| {
        run(cx, "chamfer-sketch");
        click_on(&v, cx, -14.0, -1.5);
        click_on(&v, cx, 15.0, -3.5);
    };
    pick(cx);
    keys(cx, "0 , 5 escape");
    assert_eq!(editor(&v, cx, |e| (e.entry.clone(), e.entities.clone())), (None, drawn.clone()));
    pick(cx);
    type_size(cx, "0,5");
    let at = |i: usize, x: &str, y: &str, cx: &mut VisualTestContext| {
        editor(&v, cx, |e| glam::DVec2::new(e.entities[i][x].as_f64().unwrap(), e.entities[i][y].as_f64().unwrap()))
    };
    let was = glam::DVec2::new(drawn[0]["x2"].as_f64().unwrap(), drawn[0]["y2"].as_f64().unwrap());
    let cut = at(0, "x2", "y2", cx).distance(was);
    assert!((cut - 12.7).abs() < 1e-6, "{cut}");
    assert_eq!(shapes(&v, cx), 3);
    keys(cx, "ctrl-z");
    assert_eq!(editor(&v, cx, |e| e.entities.clone()), drawn);

    pick(cx);
    keys(cx, "1 . 2 . 3 enter");
    assert_eq!(read(&v, cx, |v| v.said.clone()), Some(i18n::t("field.problem.notMeasurement")));
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(crate::files::new_document(), cx)).unwrap());
    cx.run_until_parked();
    assert!(read(&v, cx, |v| v.sketch.is_none() && !v.sketch_typing()));
    crate::settings::write("unit", &"mm");
}

fn left(cx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>) {
    cx.simulate_mouse_move(from, None, Modifiers::none());
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

#[gpui::test]
fn dragging_a_fixed_corner_says_it_is_fixed(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    corner(&v, cx);
    keys(cx, "escape");
    let ids: Vec<String> =
        editor(&v, cx, |e| e.entities.iter().map(|x| x["id"].as_str().unwrap().to_string()).collect());
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.sketch_do(cx, |e| {
                e.constraints.push(serde_json::json!({"type": "fix", "e": ids[0], "p": 0}));
                Some("fix".into())
            })
        })
    });
    let drawn = editor(&v, cx, |e| e.entities.clone());
    let end = |i: usize, x: &str, y: &str| (drawn[i][x].as_f64().unwrap(), drawn[i][y].as_f64().unwrap());
    let (x, y) = end(0, "x1", "y1");
    let (at, to) = (spot(&v, cx, x, y), spot(&v, cx, -20.0, 4.0));
    // The Fix badge takes a press right on the point.
    let from = at + point(px(0.), px(9.));
    let fixed = Some(i18n::t("sketch.mode.pointFixed"));
    left(cx, from, to);
    assert_eq!(read(&v, cx, |v| v.said.clone()), fixed);
    keys(cx, "escape");
    assert_eq!(read(&v, cx, |v| v.said.clone()), None);
    assert_eq!(editor(&v, cx, |e| (e.drag.is_none(), e.entities.clone())), (true, drawn.clone()));
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());

    left(cx, from, to);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(read(&v, cx, |v| v.said.clone()), fixed, "the line outlives the release");

    let (x, y) = end(1, "x2", "y2");
    let (from, to) = (spot(&v, cx, x, y), spot(&v, cx, 33.0, 5.0));
    left(cx, from, to);
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert_ne!(editor(&v, cx, |e| e.entities.clone()), drawn, "the free end still moves");
    keys(cx, "ctrl-z");
    assert_eq!(editor(&v, cx, |e| e.entities.clone()), drawn);
    left(cx, to, from);
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(crate::files::new_document(), cx)).unwrap());
    cx.run_until_parked();
    assert!(read(&v, cx, |v| v.sketch.is_none()));
}
