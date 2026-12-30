use glam::DVec2;
use gpui::{point, px, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::finger_tests::phone;
use super::polish_tests::{click, editor, keys, read, run, sketch_on_xy, spot, View};
use crate::i18n::t;
use crate::shell::test_app::open;
use crate::sketch::point_refs::{PointRef, ORIGIN};
use crate::sketch::{snap, Tool};
use crate::viewport::finger_tests::Hand;

fn px_off(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

/// Shows `shapes` in a new sketch on XY, Select armed.
fn sketch(v: &View, cx: &mut VisualTestContext, shapes: Value) {
    sketch_on_xy(v, cx);
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            let e = v.sketch.as_mut().unwrap();
            e.entities = shapes.as_array().unwrap().clone();
            e.resolve(false);
            v.commit_sketch("Shapes".into(), cx);
        })
    });
    cx.run_until_parked();
}

/// A rectangle off the origin, a slanted line and a circle.
fn shapes() -> Value {
    json!([
        {"id": "r1", "type": "rectangle", "x": 25, "y": 17, "width": 24, "height": 14},
        {"id": "l1", "type": "line", "x1": -31, "y1": -6, "x2": -9, "y2": 13},
        {"id": "c1", "type": "circle", "x": -18, "y": -19, "radius": 7}
    ])
}

fn at(v: &View, cx: &mut VisualTestContext, r: &PointRef) -> DVec2 {
    editor(v, cx, |e| e.ref_pos(r).unwrap())
}

fn screen(v: &View, cx: &mut VisualTestContext, r: &PointRef) -> Point<Pixels> {
    let q = at(v, cx, r);
    spot(v, cx, q.x, q.y)
}

fn r(id: &str, k: i64) -> PointRef {
    (id.into(), k)
}

fn origin() -> PointRef {
    r(ORIGIN, 0)
}

fn press(cx: &mut VisualTestContext, at: Point<Pixels>, m: Modifiers) {
    cx.simulate_mouse_move(at, None, m);
    cx.simulate_mouse_down(at, MouseButton::Left, m);
    cx.simulate_mouse_up(at, MouseButton::Left, m);
    cx.run_until_parked();
}

/// The point the cursor marks with the pointer resting at `at`.
fn marked(v: &View, cx: &mut VisualTestContext, at: Point<Pixels>) -> Option<PointRef> {
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.run_until_parked();
    editor(v, cx, |e| match e.cursor.as_ref()?.r.clone()? {
        snap::Ref::Point { entity, at } if e.marks_point() => Some((entity, at)),
        _ => None,
    })
}

fn of_type(v: &View, cx: &mut VisualTestContext, ty: &str) -> Vec<Value> {
    editor(v, cx, |e| e.constraints.iter().filter(|c| c["type"] == ty).cloned().collect())
}

/// The point that stands for the origin, fixed where the origin is.
fn origin_id(v: &View, cx: &mut VisualTestContext) -> String {
    let id = editor(v, cx, |e| e.origin_point()).expect("a point holds the origin");
    assert!(at(v, cx, &(id.clone(), 0)).length() < 1e-6);
    assert!(editor(v, cx, |e| e.is_construction(&id)));
    id
}

#[gpui::test]
fn dimension_takes_the_origin_and_a_corner_either_way_round(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    for (first, second) in [(origin(), r("r1", 2)), (r("r1", 2), origin())] {
        sketch(&v, cx, shapes());
        run(cx, "dimension");
        let (a, b) = (screen(&v, cx, &first), screen(&v, cx, &second));
        assert_eq!(marked(&v, cx, a + px_off(5., -4.)), Some(first.clone()));
        click(cx, a + px_off(5., -4.));
        assert_eq!(read(&v, cx, |v| v.said.clone()), Some(t("sketch.dim.pickSecond")));
        assert_eq!(editor(&v, cx, |e| (e.points.clone(), e.constraints.len())), (vec![first.clone()], 0));
        assert_eq!(marked(&v, cx, b + px_off(-5., 4.)), Some(second.clone()));
        click(cx, b + px_off(-5., 4.));

        let o = origin_id(&v, cx);
        let dims = of_type(&v, cx, "p2pDistance");
        assert_eq!(dims.len(), 1);
        let named: Vec<_> = [("e1", "p1"), ("e2", "p2")]
            .iter()
            .map(|(e, p)| (dims[0][*e].as_str().unwrap().to_string(), dims[0][*p].as_i64().unwrap()))
            .collect();
        let settled = |p: &PointRef| if *p == origin() { (o.clone(), 0) } else { p.clone() };
        assert_eq!(named, [settled(&first), settled(&second)]);
        assert!((dims[0]["value"].as_f64().unwrap() - 37f64.hypot(24.)).abs() < 1e-3);

        assert!(read(&v, cx, |v| v.sketch_typing()), "its number waits for typing");
        keys(cx, "5 0 enter");
        assert!((at(&v, cx, &r("r1", 2)).length() - 50.).abs() < 1e-5);
        assert_eq!(origin_id(&v, cx), o);
        run(cx, "finish-sketch");
    }
}

#[gpui::test]
fn dimension_takes_two_points_of_any_shapes(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    for (a, b, ty, value) in [
        (r("r1", 0), r("r1", 2), "p2pDistance", 24f64.hypot(14.)),
        (r("l1", 1), r("r1", 3), "p2pDistance", 22f64.hypot(11.)),
        (r("c1", 0), r("l1", 0), "p2pDistance", 13f64.hypot(13.)),
        (r("l1", 0), r("l1", 1), "distance", 22f64.hypot(19.)),
        (r("r1", 1), r("r1", 2), "distance", 14.),
    ] {
        sketch(&v, cx, shapes());
        run(cx, "dimension");
        for p in [&a, &b] {
            let s = screen(&v, cx, p);
            click(cx, s);
        }
        let made = editor(&v, cx, |e| e.constraints.clone());
        assert_eq!(made.iter().map(|c| c["type"].as_str().unwrap()).collect::<Vec<_>>(), [ty], "{a:?} {b:?}");
        assert!((made[0]["value"].as_f64().unwrap() - value).abs() < 1e-3, "{made:?}");
        run(cx, "finish-sketch");
    }
}

#[gpui::test]
fn dimension_takes_a_point_and_a_side(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch(&v, cx, shapes());
    run(cx, "dimension");
    let o = screen(&v, cx, &origin());
    click(cx, o);
    let side = spot(&v, cx, 13., 13.5);
    assert_eq!(marked(&v, cx, side), None);
    click(cx, side);
    let made = of_type(&v, cx, "p2lDistance");
    assert_eq!((made.len(), &made[0]["line"], &made[0]["value"]), (1, &json!("r1~3"), &json!(13.0)));
    assert_eq!(made[0]["e"], json!(origin_id(&v, cx)));
}

#[gpui::test]
fn the_origin_and_a_corner_selected_become_coincident(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    for (first, second) in [(origin(), r("r1", 0)), (r("l1", 1), origin())] {
        sketch(&v, cx, shapes());
        let (a, b) = (screen(&v, cx, &first), screen(&v, cx, &second));
        assert_eq!(marked(&v, cx, a), Some(first.clone()));
        press(cx, a, Modifiers::none());
        press(cx, b, Modifiers::shift());
        assert_eq!(editor(&v, cx, |e| e.sel_points.clone()), [first.clone(), second.clone()]);
        run(cx, "coincident");
        assert_eq!(of_type(&v, cx, "coincident").len(), 1);
        origin_id(&v, cx);
        let held = if first == origin() { second } else { first };
        assert!(at(&v, cx, &held).length() < 1e-6, "{held:?} went to the origin");
        assert_eq!(editor(&v, cx, |e| e.tool), Tool::Select);
        keys(cx, "ctrl-z");
        assert_eq!(editor(&v, cx, |e| (e.entities.len(), e.constraints.len())), (3, 0), "one step back");
        assert!(editor(&v, cx, |e| e.sel_points.iter().all(|p| e.ref_pos(p).is_some())));
        run(cx, "finish-sketch");
    }
}

#[gpui::test]
fn constraint_tools_take_the_origin_and_corners(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    let corner = r("r1", 1);
    for (tool, ty) in [("coincident", "coincident"), ("horizontal", "horizontalPoints"), ("vertical", "verticalPoints")]
    {
        sketch(&v, cx, shapes());
        run(cx, tool);
        for p in [&corner, &origin()] {
            let s = screen(&v, cx, p) + px_off(-4., -5.);
            assert_eq!(marked(&v, cx, s).as_ref(), Some(p), "{tool}");
            click(cx, s);
        }
        assert_eq!(of_type(&v, cx, ty).len(), 1, "{tool}");
        origin_id(&v, cx);
        let q = at(&v, cx, &corner);
        assert!(tool == "vertical" || q.y.abs() < 1e-6, "{tool} {q}");
        assert!(tool == "horizontal" || q.x.abs() < 1e-6, "{tool} {q}");
        run(cx, "finish-sketch");
    }
}

#[gpui::test]
fn horizontal_still_takes_a_line_in_one_click(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch(&v, cx, shapes());
    run(cx, "horizontal");
    let end = screen(&v, cx, &r("l1", 0));
    click(cx, end);
    assert_eq!(editor(&v, cx, |e| e.points.clone()), [r("l1", 0)]);
    let middle = spot(&v, cx, -20., 3.5);
    click(cx, middle);
    assert_eq!(editor(&v, cx, |e| (e.points.len(), e.constraints.clone())).1[0]["line"], "l1");
    assert!(editor(&v, cx, |e| e.points.is_empty()));
}

#[gpui::test]
fn a_line_drawn_from_the_origin_is_held_there_and_the_origin_still_picks(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch(&v, cx, json!([{"id": "l1", "type": "line", "x1": 14, "y1": 21, "x2": 33, "y2": 9}]));
    run(cx, "line");
    let o = screen(&v, cx, &origin());
    click(cx, o + px_off(4., 3.));
    let end = spot(&v, cx, -27., -16.);
    click(cx, end);
    keys(cx, "escape escape");
    let line = editor(&v, cx, |e| e.entities[1]["id"].as_str().unwrap().to_string());
    assert_eq!(of_type(&v, cx, "fix"), [json!({"type": "fix", "e": line, "p": 0})]);

    assert_eq!(marked(&v, cx, o), Some(origin()), "the origin before the line end on it");
    click(cx, o);
    let far = screen(&v, cx, &r("l1", 1));
    press(cx, far, Modifiers::shift());
    run(cx, "coincident");
    assert!(at(&v, cx, &r("l1", 1)).length() < 1e-6);

    // A line started once a point stands on the origin is held there as well.
    run(cx, "line");
    click(cx, o + px_off(-3., 4.));
    let end = spot(&v, cx, 31., -22.);
    click(cx, end);
    let last = editor(&v, cx, |e| e.entities.last().unwrap()["id"].as_str().unwrap().to_string());
    assert!(of_type(&v, cx, "fix").contains(&json!({"type": "fix", "e": last, "p": 0})));
}

#[gpui::test]
fn points_win_over_lines_and_areas_through_them(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    // The rectangle's area and a long line cover the origin, a second line crosses its corner 2.
    let over = json!([
        {"id": "r1", "type": "rectangle", "x": 6, "y": 3, "width": 40, "height": 26},
        {"id": "l1", "type": "line", "x1": -34, "y1": -17, "x2": 48, "y2": 24},
        {"id": "l2", "type": "line", "x1": 18, "y1": 24, "x2": 46, "y2": -4}
    ]);
    sketch(&v, cx, over);
    let corner = screen(&v, cx, &r("r1", 2));
    let o = screen(&v, cx, &origin());
    for tool in ["dimension", "coincident", ""] {
        match tool {
            "" => keys(cx, "escape"),
            _ => run(cx, tool),
        }
        for (s, want) in [(o, origin()), (corner, r("r1", 2))] {
            for off in [px_off(0., 0.), px_off(6., -4.), px_off(-7., 2.)] {
                assert_eq!(marked(&v, cx, s + off), Some(want.clone()), "{tool} {off:?}");
            }
        }
    }
    click(cx, o + px_off(6., -4.));
    assert_eq!(editor(&v, cx, |e| (e.sel_points.clone(), e.selected.len())), (vec![origin()], 0));
    keys(cx, "escape");
    assert!(editor(&v, cx, |e| e.sel_points.is_empty()), "Esc clears it");
    let on_line = spot(&v, cx, -20., -10.);
    click(cx, on_line);
    assert_eq!(editor(&v, cx, |e| (e.sel_points.len(), e.selected.clone())), (0, vec!["l1".to_string()]));
}

fn zoom(v: &View, cx: &mut VisualTestContext, radius: f32) {
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.win.camera.distance *= radius;
            cx.notify();
        })
    });
    cx.run_until_parked();
}

#[gpui::test]
fn the_reach_is_the_same_at_any_zoom(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch(&v, cx, shapes());
    let mut seen = Vec::new();
    for by in [1., 0.5, 5., 2.] {
        zoom(&v, cx, by);
        let ppm = read(&v, cx, |v| v.px_per_mm());
        seen.push(ppm);
        run(cx, "dimension");
        for p in [origin(), r("r1", 0)] {
            let s = screen(&v, cx, &p);
            assert_eq!(marked(&v, cx, s + px_off(-3., -2.)), Some(p.clone()), "{ppm} px per mm");
            assert_eq!(marked(&v, cx, s + px_off(9., 8.)), None, "{ppm} px per mm");
        }
    }
    assert!(seen[1] > 1.5 * seen[0] && seen[2] < seen[0], "{seen:?}");
}

#[gpui::test]
fn a_press_on_a_corner_selects_it_and_a_pull_moves_it(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch(&v, cx, shapes());
    let from = screen(&v, cx, &r("l1", 0));
    let pull = |v: &View, cx: &mut VisualTestContext, by: Point<Pixels>| {
        cx.simulate_mouse_move(from, None, Modifiers::none());
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(from + by, Some(MouseButton::Left), Modifiers::none());
        cx.simulate_mouse_up(from + by, MouseButton::Left, Modifiers::none());
        cx.run_until_parked();
        editor(v, cx, |e| (e.sel_points.clone(), e.entities[1]["x1"].as_f64().unwrap()))
    };
    assert_eq!(pull(&v, cx, px_off(2., 1.)), (vec![r("l1", 0)], -31.), "a shaky click moves nothing");
    keys(cx, "escape");
    let (selected, x) = pull(&v, cx, px_off(-37., 19.));
    assert!(selected.is_empty() && x < -31.5, "{selected:?} {x}");
}

#[gpui::test]
fn a_point_under_a_label_can_still_be_dimensioned(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch(&v, cx, shapes());
    run(cx, "dimension");
    let side = spot(&v, cx, 25., 24.);
    click(cx, side);
    keys(cx, "enter");
    let pill = read(&v, cx, |v| v.placed_dims()[0].pill);
    let label = point(px(pill.c.x as f32), px(pill.c.y as f32));
    let q = read(&v, cx, |v| v.sketch_point(label)).unwrap();
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            let e = v.sketch.as_mut().unwrap();
            e.entities.push(json!({"id": "p1", "type": "point", "x": q.x, "y": q.y}));
            e.resolve(false);
            v.commit_sketch("Point".into(), cx);
        })
    });
    cx.run_until_parked();
    let beside = label + px_off(pill.half.x as f32 - 2., 0.);
    assert_eq!(marked(&v, cx, label), Some(r("p1", 0)));
    assert_eq!(marked(&v, cx, beside), None, "the rest of the label stays the label's");
    let o = screen(&v, cx, &origin());
    click(cx, o);
    click(cx, label);
    assert_eq!(of_type(&v, cx, "p2pDistance").len(), 1);
    keys(cx, "escape escape");
    assert_eq!(editor(&v, cx, |e| e.tool), Tool::Select);
    assert_eq!(marked(&v, cx, label), None, "in Select the label opens");
}

#[gpui::test]
fn a_finger_beside_a_point_takes_it(app: &mut TestAppContext) {
    let Some((v, cx)) = phone(app) else { return };
    sketch(&v, cx, shapes());
    let mut hand = Hand::new();
    let off = px_off(-11., -10.);
    run(cx, "dimension");
    for p in [origin(), r("r1", 0)] {
        let s = screen(&v, cx, &p) + off;
        hand.tap(cx, s);
    }
    let made = of_type(&v, cx, "p2pDistance");
    assert_eq!(made.len(), 1);
    assert!((made[0]["value"].as_f64().unwrap() - 13f64.hypot(10.)).abs() < 1e-3);

    keys(cx, "escape escape");
    assert_eq!(editor(&v, cx, |e| e.tool), Tool::Select);
    let end = screen(&v, cx, &r("l1", 1));
    hand.tap(cx, end);
    assert_eq!(editor(&v, cx, |e| e.sel_points.clone()), [r("l1", 1)]);
    let line = spot(&v, cx, -20., 3.5);
    hand.tap(cx, line);
    assert_eq!(editor(&v, cx, |e| (e.sel_points.len(), e.selected.clone())), (0, vec!["l1".to_string()]));
}
