use gpui::{point, px, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext};

use super::polish_tests::{click_on, corner, editor, features, keys, read, run, shapes, sketch_on_xy, spot, type_size};
use crate::i18n;
use crate::shell::test_app::open;
use crate::sketch::Tool;
use crate::viewport::OverlayKind;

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
    let fixed = Some(i18n::t("sketch.mode.pointFixed"));
    left(cx, at, to);
    assert_eq!(read(&v, cx, |v| v.said.clone()), fixed);
    keys(cx, "escape");
    assert_eq!(read(&v, cx, |v| v.said.clone()), None);
    assert_eq!(editor(&v, cx, |e| (e.drag.is_none(), e.entities.clone())), (true, drawn.clone()));
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());

    left(cx, at, to);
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
/// The open field: its text, and whether the next key replaces it.
fn field(v: &super::polish_tests::View, cx: &mut VisualTestContext) -> Option<(String, bool)> {
    read(v, cx, |v| v.sketch_ui.typing.as_ref().map(|(_, t)| (t.clone(), v.sketch_ui.typing_all)))
}

fn kinds(v: &super::polish_tests::View, cx: &mut VisualTestContext) -> Vec<String> {
    editor(v, cx, |e| e.constraints.iter().map(|c| c["type"].as_str().unwrap().to_string()).collect())
}

#[gpui::test]
fn the_dimension_tool_opens_its_field_and_a_second_shape_makes_it_a_pair(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    corner(&v, cx);
    let tied = kinds(&v, cx);
    let drawn = features(&v, cx);
    let with = |ty: &str| tied.iter().cloned().chain([ty.to_string()]).collect::<Vec<_>>();
    keys(cx, "escape d");

    click_on(&v, cx, -14.0, -1.5);
    let (text, all) = field(&v, cx).expect("the field is open");
    let long = |e: &crate::sketch::Editor| {
        let at = |k: &str| e.entities[0][k].as_f64().unwrap();
        (at("x2") - at("x1")).hypot(at("y2") - at("y1"))
    };
    assert!(all && (text.parse::<f64>().unwrap() - editor(&v, cx, long)).abs() < 1e-2, "{text}");
    keys(cx, "5 0 enter");
    assert_eq!(field(&v, cx), None);
    assert!((editor(&v, cx, long) - 50.0).abs() < 1e-6);
    keys(cx, "ctrl-z");
    assert_eq!(features(&v, cx), drawn, "the dimension and its value are one step");
    keys(cx, "ctrl-y");
    assert!((editor(&v, cx, long) - 50.0).abs() < 1e-6);
    keys(cx, "ctrl-z");

    click_on(&v, cx, -14.0, -1.5);
    assert_eq!(kinds(&v, cx), with("distance"));
    click_on(&v, cx, 15.0, -3.5);
    assert_eq!(kinds(&v, cx), with("angle"));
    assert!(field(&v, cx).is_some_and(|(_, all)| all));
    keys(cx, "9 0 enter");
    assert_eq!(editor(&v, cx, |e| e.constraints.last().unwrap()["value"].as_f64()), Some(90.0));
    keys(cx, "ctrl-z");
    assert_eq!(features(&v, cx), drawn, "so are the pair and its value");

    click_on(&v, cx, -14.0, -1.5);
    keys(cx, "escape");
    assert_eq!((field(&v, cx), editor(&v, cx, |e| (e.tool, e.first.clone()))), (None, (Tool::Dimension, None)));
    assert_eq!(kinds(&v, cx), with("distance"));
    let held = features(&v, cx);
    click_on(&v, cx, -14.0, -1.5);
    assert!(field(&v, cx).is_some(), "a dimensioned line opens its dimension");
    keys(cx, "backspace");
    assert_eq!(field(&v, cx), Some((String::new(), false)));
    keys(cx, "escape");
    assert_eq!(features(&v, cx), held);
    keys(cx, "ctrl-z");
    assert_eq!(features(&v, cx), drawn);

    click_on(&v, cx, -14.0, -1.5);
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(crate::files::new_document(), cx)).unwrap());
    cx.run_until_parked();
    assert!(read(&v, cx, |v| v.sketch.is_none() && !v.sketch_typing()));
}

fn toggle(v: &super::polish_tests::View, cx: &mut VisualTestContext, which: crate::sketch::palette::Toggle, on: bool) {
    cx.update(|_, cx| v.update(cx, |v, cx| v.set_sketch_toggle(which, on, cx)));
    cx.run_until_parked();
}

fn values(v: &super::polish_tests::View, cx: &mut VisualTestContext) -> Vec<Option<f64>> {
    editor(v, cx, |e| e.constraints.iter().map(|c| c["value"].as_f64()).collect())
}

#[gpui::test]
fn a_typed_sketch_formula_reopens_and_undo_restores_the_geometry_and_bindings(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    corner(&v, cx);
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.edit(|doc| fundacad_core::params::edit::add_param(doc, "span", "38", "mm").map(drop), cx).unwrap();
        })
    });
    let before = read(&v, cx, |v| v.doc().unwrap().clone());
    keys(cx, "escape d");
    click_on(&v, cx, -14., -1.5);
    type_size(cx, "span/2");
    let key = editor(&v, cx, |e| e.dims(0.).into_iter().find(|d| d.constraint.is_some()).unwrap().key);
    assert_eq!(values(&v, cx), [None, Some(19.)]);
    cx.update(|_, cx| v.update(cx, |v, _| v.open_dim(key.clone())));
    assert_eq!(field(&v, cx), Some(("span/2".into(), true)));
    keys(cx, "escape ctrl-z");
    assert_eq!(read(&v, cx, |v| v.doc().unwrap().clone()), before);
}

#[gpui::test]
fn an_edit_after_the_first_dimension_click_outlives_the_second(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    corner(&v, cx);
    let id = editor(&v, cx, |e| e.entities[1]["id"].as_str().unwrap().to_string());
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.sketch_do(cx, |e| {
                e.constraints.push(serde_json::json!({"type": "fix", "e": id, "p": 1}));
                Some("fix".into())
            })
        })
    });
    keys(cx, "escape d");
    click_on(&v, cx, -14.0, -1.5);
    assert_eq!(kinds(&v, cx), ["coincident", "fix", "distance"]);
    cx.update(|_, cx| v.update(cx, |v, cx| v.delete_sketch_constraint(1, cx)));
    let held = features(&v, cx);
    click_on(&v, cx, 15.0, -3.5);
    assert_eq!(kinds(&v, cx), ["coincident", "distance", "distance"]);
    assert_eq!(features(&v, cx)[0]["constraints"].as_array().map(Vec::len), Some(3));
    keys(cx, "ctrl-z");
    assert_eq!(features(&v, cx), held, "the second click is a step of its own");

    click_on(&v, cx, 15.0, -3.5);
    cx.update(|_, cx| v.update(cx, |v, cx| v.select_sketch_shapes(vec![id.clone()], cx)));
    toggle(&v, cx, crate::sketch::palette::Toggle::Construction, true);
    assert!(editor(&v, cx, |e| e.is_construction(&id)));
    click_on(&v, cx, -14.0, -1.5);
    assert!(editor(&v, cx, |e| e.is_construction(&id)));
    assert_eq!(kinds(&v, cx), ["coincident", "distance", "distance"]);
}

#[gpui::test]
fn reference_lengths_are_measured_one_after_the_other(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    corner(&v, cx);
    keys(cx, "escape d");
    toggle(&v, cx, crate::sketch::palette::Toggle::Reference, true);
    click_on(&v, cx, -14.0, -1.5);
    assert_eq!((kinds(&v, cx), field(&v, cx)), (vec!["coincident".to_string(), "distance".into()], None));
    click_on(&v, cx, 15.0, -3.5);
    assert_eq!(kinds(&v, cx), ["coincident", "distance", "distance"]);
    assert!(editor(&v, cx, |e| e.constraints[1..].iter().all(|c| c["driven"] == true)));
    toggle(&v, cx, crate::sketch::palette::Toggle::Reference, false);
}

#[gpui::test]
fn a_click_elsewhere_sets_the_typed_number(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    corner(&v, cx);
    let drawn = features(&v, cx);
    keys(cx, "escape d");
    click_on(&v, cx, -14.0, -1.5);
    keys(cx, "4 5");
    click_on(&v, cx, -30.0, 18.0);
    assert_eq!((field(&v, cx), values(&v, cx)), (None, vec![None, Some(45.0)]));
    keys(cx, "ctrl-z");
    assert_eq!(features(&v, cx), drawn, "the dimension and its value are one step");

    click_on(&v, cx, -14.0, -1.5);
    keys(cx, "4 5");
    click_on(&v, cx, 15.0, -3.5);
    assert_eq!(kinds(&v, cx), ["coincident", "distance", "distance"], "the clicked shape is next");
    assert_eq!(values(&v, cx)[1], Some(45.0));
    assert!(field(&v, cx).is_some_and(|(_, all)| all));
    keys(cx, "ctrl-z ctrl-z");
    assert_eq!(features(&v, cx), drawn);

    click_on(&v, cx, -14.0, -1.5);
    let held = features(&v, cx);
    keys(cx, "1 . 2 . 3");
    click_on(&v, cx, 15.0, -3.5);
    assert_eq!(read(&v, cx, |v| v.said.clone()), Some(i18n::t("field.problem.notMeasurement")));
    assert_eq!((field(&v, cx), features(&v, cx)), (None, held.clone()));

    click_on(&v, cx, -14.0, -1.5);
    keys(cx, "backspace");
    click_on(&v, cx, -30.0, 18.0);
    assert_eq!((field(&v, cx), features(&v, cx)), (None, held), "an emptied field sets nothing");
}

#[gpui::test]
fn a_press_on_the_open_fields_own_label_keeps_the_dimension_and_its_number_one_step(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    corner(&v, cx);
    let drawn = features(&v, cx);
    keys(cx, "escape d");
    let label = |cx: &mut VisualTestContext| {
        let c = read(&v, cx, |v| v.placed_dims()[0].pill.c);
        point(px(c.x as f32), px(c.y as f32))
    };
    for (before, after) in [("4 5", ""), ("", "4 5"), ("4", "5")] {
        click_on(&v, cx, -14.0, -1.5);
        keys(cx, before);
        let at = label(cx);
        super::polish_tests::click(cx, at);
        keys(cx, after);
        assert_eq!(field(&v, cx), Some(("45".into(), false)), "{before:?} {after:?}");
        keys(cx, "enter");
        assert_eq!(values(&v, cx).last(), Some(&Some(45.0)));
        keys(cx, "ctrl-z");
        assert_eq!(features(&v, cx), drawn, "{before:?} {after:?}");
    }
}

#[gpui::test]
fn the_overlay_switch_takes_the_dimensions_off_the_sketch(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    corner(&v, cx);
    keys(cx, "escape d");
    click_on(&v, cx, -14.0, -1.5);
    keys(cx, "4 5 enter");
    let shown = read(&v, cx, |v| v.placed_dims().len());
    assert!(shown > 0);
    for (on, want) in [(false, 0), (true, shown)] {
        cx.update(|_, cx| v.update(cx, |v, _| v.win.display.overlays.set(OverlayKind::SketchLabels, on)));
        assert_eq!(read(&v, cx, |v| v.placed_dims().len()), want);
    }
}

#[gpui::test]
fn dragging_the_open_fields_own_label_after_typing_stays_one_step(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    corner(&v, cx);
    let drawn = features(&v, cx);
    keys(cx, "escape d");
    let drag_label = |cx: &mut VisualTestContext| {
        let c = read(&v, cx, |v| v.placed_dims()[0].pill.c);
        let at = point(px(c.x as f32), px(c.y as f32));
        let to = at - point(px(30.), px(40.));
        left(cx, at, to);
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
        cx.run_until_parked();
    };
    click_on(&v, cx, -14.0, -1.5);
    keys(cx, "4 5");
    drag_label(cx);
    assert_eq!(field(&v, cx), Some(("45".into(), false)));
    let placed = |cx: &mut VisualTestContext| editor(&v, cx, |e| e.entities[0].get("dimPlace").is_some());
    assert!(placed(cx));
    keys(cx, "enter");
    assert_eq!(values(&v, cx).last(), Some(&Some(45.0)));
    assert!(placed(cx));
    let set = features(&v, cx);

    drag_label(cx);
    assert_ne!(features(&v, cx), set);
    keys(cx, "ctrl-z");
    assert_eq!(features(&v, cx), set, "a settled dimension's label moves in a step of its own");
    keys(cx, "ctrl-z");
    assert_eq!(features(&v, cx), drawn);
}

/// The end of the second line of `corner`, taken and carried to (33, 5) with the button still down.
fn end_held(v: &super::polish_tests::View, cx: &mut VisualTestContext) -> Point<Pixels> {
    keys(cx, "escape");
    let (x, y) = editor(v, cx, |e| (e.entities[1]["x2"].as_f64().unwrap(), e.entities[1]["y2"].as_f64().unwrap()));
    let (from, to) = (spot(v, cx, x, y), spot(v, cx, 33.0, 5.0));
    left(cx, from, to);
    assert!(editor(v, cx, |e| e.drag.is_some()));
    to
}

#[gpui::test]
fn a_point_let_go_beside_the_view_keeps_its_place(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    corner(&v, cx);
    let drawn = features(&v, cx);
    end_held(&v, cx);
    let beside = read(&v, cx, |v| v.win.bounds.origin) - point(px(4.), px(4.));
    cx.simulate_mouse_up(beside, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    run(cx, "finish-sketch");
    let moved = features(&v, cx);
    assert!((moved[0]["entities"][1]["x2"].as_f64().unwrap() - 33.0).abs() < 0.5, "{moved:?}");
    keys(cx, "ctrl-z");
    assert_eq!(features(&v, cx), drawn);
}

#[gpui::test]
fn finishing_with_a_point_still_held_keeps_its_place(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    corner(&v, cx);
    end_held(&v, cx);
    run(cx, "finish-sketch");
    let moved = features(&v, cx);
    assert!((moved[0]["entities"][1]["x2"].as_f64().unwrap() - 33.0).abs() < 0.5, "{moved:?}");
}

#[gpui::test]
fn undo_waits_while_a_point_is_held(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    corner(&v, cx);
    let drawn = features(&v, cx);
    let to = end_held(&v, cx);
    keys(cx, "ctrl-z");
    assert_eq!(features(&v, cx), drawn, "the step before stays while the point is held");
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert_ne!(features(&v, cx), drawn);
    keys(cx, "ctrl-z");
    assert_eq!(features(&v, cx), drawn);
}
