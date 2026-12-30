use super::*;
use crate::sketch::add_sketch;
use crate::sketch::menu::Entry;

fn p(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn editor(shapes: Value) -> Editor {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    add_sketch(&mut d, json!("XY")).unwrap();
    let mut e = Editor::open(&d, "sketch1").unwrap();
    e.entities = shapes.as_array().unwrap().clone();
    e.resolve(false);
    e
}

fn at(id: &str, k: i64) -> PointRef {
    (id.into(), k)
}

#[test]
fn a_point_covers_no_more_than_a_third_of_a_short_line() {
    let mut e = editor(json!([{"id": "l1", "type": "line", "x1": 30, "y1": 20, "x2": 33, "y2": 24}]));
    e.set_tool(Tool::Dimension);
    let (a, dir) = (p(30., 20.), p(0.6, 0.8));
    assert_eq!(e.point_pick(a + dir * 1.6, 4.), Some(at("l1", 0)));
    assert_eq!(e.point_pick(a + dir * 2.5, 4.), None, "its middle stays the line's");
    assert_eq!(e.point_pick(a + dir * 3.4, 4.), Some(at("l1", 1)));
    e.set_tool(Tool::Constrain("coincident"));
    assert_eq!(e.point_pick(a + dir * 2.4, 4.), Some(at("l1", 0)), "a tool that takes points only takes the nearer");
}

#[test]
fn a_second_click_at_shared_ends_takes_the_other_one() {
    let mut e = editor(json!([
        {"id": "l1", "type": "line", "x1": 5, "y1": 3, "x2": 45, "y2": 33},
        {"id": "l2", "type": "line", "x1": 45, "y1": 33, "x2": 61, "y2": -7}
    ]));
    e.select_at(p(45.4, 33.2), 1., false);
    e.select_at(p(45.4, 33.2), 1., true);
    e.sel_points.sort();
    assert_eq!(e.sel_points, [at("l1", 1), at("l2", 0)]);
    e.select_at(p(45.4, 33.2), 1., true);
    assert_eq!(e.sel_points.len(), 1, "Shift on a selected point drops it");
}

#[test]
fn the_origin_stays_out_of_fix_and_takes_no_second_hold() {
    let mut e = editor(json!([{"id": "l1", "type": "line", "x1": 5, "y1": 3, "x2": 45, "y2": 33}]));
    e.select_at(p(0.3, -0.2), 1., false);
    assert_eq!(e.sel_points, [at(ORIGIN, 0)]);
    assert_eq!((e.pick_key("fix"), e.notice.take()), (None, Some(t("sketch.mode.pointFixed"))));

    e.constraints.push(json!({"type": "fix", "e": "l1", "p": 1}));
    e.resolve(false);
    e.select_at(p(45., 33.), 1., true);
    assert_eq!((e.pick_key("coincident"), e.notice.take()), (None, Some(t("sketch.mode.pointFixed"))));
    assert_eq!((e.entities.len(), e.constraints.len(), e.tool), (1, 1, Tool::Select));
}

#[test]
fn one_origin_point_serves_every_pick_and_goes_with_its_fix() {
    let mut e = editor(json!([
        {"id": "l1", "type": "line", "x1": 5, "y1": 3, "x2": 45, "y2": 33},
        {"id": "p1", "type": "point", "x": 0, "y": 0}
    ]));
    assert_eq!(e.origin_point(), None, "a loose point there can move away");
    for (k, x) in [(0, 5.), (1, 45.)] {
        e.set_tool(Tool::Constrain("horizontal"));
        e.click(p(0., 0.), 10.);
        let q = e.ref_pos(&at("l1", k)).unwrap();
        assert!((q.x - x).abs() < 1e-6);
        e.click(q, 10.);
        assert!(e.ref_pos(&at("l1", k)).unwrap().y.abs() < 1e-6);
    }
    assert_eq!(e.entities.len(), 3);
    let id = e.origin_point().unwrap();
    e.selected = vec![id];
    e.delete_shapes();
    assert_eq!((e.origin_point(), e.constraints.len()), (None, 0));
}

#[test]
fn a_right_click_on_a_selected_point_offers_what_the_points_take() {
    let mut e = editor(json!([
        {"id": "r1", "type": "rectangle", "x": 30, "y": 20, "width": 24, "height": 10, "angle": 12},
        {"id": "l1", "type": "line", "x1": -5, "y1": 33, "x2": -45, "y2": 13}
    ]));
    e.sel_points = vec![at("r1", 1), at("l1", 0)];
    let labels = |rows: &[Entry]| {
        rows.iter().map(|r| if let Entry::Pair(p) = r { p.label } else { "other" }).collect::<Vec<_>>()
    };
    let rows = e.menu(Some(p(-5., 33.)), 1.);
    assert_eq!(labels(&rows), ["coincident", "alignHorizontally", "alignVertically"]);
    e.menu_run(&rows[2]);
    let (a, b) = (e.ref_pos(&at("r1", 1)).unwrap(), e.ref_pos(&at("l1", 0)).unwrap());
    assert!((a.x - b.x).abs() < 1e-6, "{a} {b}");

    e.sel_points = vec![at("l1", 1), at("l1", 0)];
    assert_eq!(e.menu(Some(b), 1.), [Entry::Exit], "nothing pairs the ends of one line");
}
