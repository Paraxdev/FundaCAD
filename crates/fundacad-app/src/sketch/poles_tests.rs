use fundacad_sketch::bspline::Bspline;
use fundacad_sketch::geom::v;
use glam::DVec2;
use serde_json::{json, Value};

use super::{control_points, held_poles, remap_pole_refs, PoleMarks};
use crate::sketch::draw::spline_polyline_n;
use crate::sketch::menu::Entry;
use crate::sketch::{add_sketch, Editor};

pub(super) fn editor(shapes: Value, constraints: Value) -> Editor {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    add_sketch(&mut d, json!("XY")).unwrap();
    let mut e = Editor::open(&d, "sketch1").unwrap();
    e.entities = shapes.as_array().unwrap().clone();
    e.constraints = constraints.as_array().unwrap().clone();
    e.resolve(false);
    e
}

fn pts(v: &Value) -> Vec<DVec2> {
    v.as_array().unwrap().iter().map(|p| DVec2::new(p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap())).collect()
}

const WAVY: &str = r#"[{"x": -12.5, "y": 4.0}, {"x": 3.0, "y": 17.5}, {"x": 21.5, "y": 9.25}, {"x": 36.0, "y": 28.0}, {"x": 55.5, "y": 19.0}]"#;

#[test]
fn remap_renumbers_later_poles_drops_the_removed_one_and_leaves_other_shapes_alone() {
    let mut cs = vec![
        json!({"type": "coincident", "e1": "b1", "p1": 0, "e2": "l1", "p2": 1}),
        json!({"type": "p2pDistance", "id": "d1", "e1": "b1", "p1": 4, "e2": "b1", "p2": 1, "value": 12.5}),
        json!({"type": "fix", "e": "b1", "p": 3}),
        json!({"type": "p2lDistance", "id": "d2", "e": "b1", "p": 5.0, "line": "l1", "value": 4}),
        json!({"type": "midpoint", "e": "pt", "p": 0, "line": "l1"}),
        json!({"type": "fix", "e": "b2", "p": 3}),
        json!({"type": "radius", "id": "d3", "e": "b1", "value": 3}),
    ];
    let mut other = cs.clone();
    remap_pole_refs(&mut other, "b9", 6, 5, |_| None);
    assert_eq!(other, cs, "no constraint names b9");
    remap_pole_refs(&mut cs, "b1", 6, 5, |i| match i {
        2 => None,
        i if i > 2 => Some(i - 1),
        i => Some(i),
    });
    assert_eq!(
        cs,
        vec![
            json!({"type": "coincident", "e1": "b1", "p1": 0, "e2": "l1", "p2": 1}),
            json!({"type": "p2pDistance", "id": "d1", "e1": "b1", "p1": 3, "e2": "b1", "p2": 1, "value": 12.5}),
            json!({"type": "p2lDistance", "id": "d2", "e": "b1", "p": 4, "line": "l1", "value": 4}),
            json!({"type": "midpoint", "e": "pt", "p": 0, "line": "l1"}),
            json!({"type": "fix", "e": "b2", "p": 3}),
            json!({"type": "radius", "id": "d3", "e": "b1", "value": 3}),
        ]
    );
}

#[test]
fn control_points_need_two_points_and_keep_a_two_point_spline_as_its_points() {
    let two = [DVec2::new(3.5, -8.0), DVec2::new(17.0, 6.25)];
    assert_eq!(control_points(&two[..1]), None);
    assert_eq!(control_points(&[]), None);
    assert_eq!(control_points(&two), Some((two.to_vec(), false)));
}

#[test]
fn three_points_with_the_first_on_the_last_stay_open() {
    let p = [DVec2::new(3.5, -8.0), DVec2::new(17.0, 6.25), DVec2::new(3.5, -8.0)];
    assert!(!control_points(&p).unwrap().1);
}

#[test]
fn an_open_spline_becomes_poles_that_keep_its_ends_and_its_constraints() {
    let shapes = json!([
        {"id": "s1", "type": "spline", "points": serde_json::from_str::<Value>(WAVY).unwrap(), "construction": true},
        {"id": "l1", "type": "line", "x1": 55.5, "y1": 19.0, "x2": 70.0, "y2": 31.5}
    ]);
    let cs = json!([
        {"type": "coincident", "e1": "s1", "p1": 1, "e2": "l1", "p2": 0},
        {"type": "fix", "e": "s1", "p": 0}
    ]);
    let mut e = editor(shapes, cs.clone());
    e.selected = vec!["s1".into(), "l1".into()];
    let line = e.entities[1].clone();
    assert_eq!(e.edit_as_control_points().as_deref(), Some("Edit as Control Points"));
    let b = &e.entities[0];
    let poles = pts(&b["poles"]);
    let keys: Vec<&String> = b.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["id", "type", "poles", "construction"]);
    assert_eq!(
        (b["id"].clone(), b["type"].clone(), b["construction"].clone()),
        (json!("s1"), json!("bspline"), json!(true))
    );
    assert_eq!(poles.len(), 16);
    assert_eq!((poles[0], poles[15]), (DVec2::new(-12.5, 4.0), DVec2::new(55.5, 19.0)));
    let curve =
        Bspline { poles: poles.iter().map(|p| v(p.x, p.y)).collect(), degree: None, closed: false, knots: None };
    let worst = spline_polyline_n(&pts(&serde_json::from_str(WAVY).unwrap()), 24)
        .iter()
        .map(|q| {
            let on = curve.point(curve.nearest_param(v(q.x, q.y)));
            DVec2::new(on.x, on.y).distance(*q)
        })
        .fold(0.0, f64::max);
    assert!(worst <= 0.002 * DVec2::new(68.0, 24.0).length(), "worst {worst}");
    assert_eq!(e.entities[1], line, "the line is not a spline and stays");
    assert_eq!(Value::Array(e.constraints.clone()), cs);
    assert!(e.solved.ok);
}

#[test]
fn a_closed_spline_becomes_a_closed_curve_without_its_point_constraints() {
    let ring = json!([{"x": 8.0, "y": 2.5}, {"x": 31.0, "y": 6.0}, {"x": 27.5, "y": 24.0}, {"x": 5.5, "y": 19.5}, {"x": 8.0, "y": 2.5}]);
    let shapes = json!([
        {"id": "s1", "type": "spline", "points": ring},
        {"id": "l1", "type": "line", "x1": 40.0, "y1": 3.0, "x2": 52.5, "y2": 11.0}
    ]);
    let cs = json!([
        {"type": "fix", "e": "s1", "p": 0},
        {"type": "coincident", "e1": "l1", "p1": 0, "e2": "s1", "p2": 1},
        {"type": "horizontal", "line": "l1"}
    ]);
    let mut e = editor(shapes, cs);
    e.selected = vec!["s1".into()];
    assert!(e.edit_as_control_points().is_some());
    let b = &e.entities[0];
    assert_eq!(b["closed"], json!(true));
    assert_eq!(b.get("construction"), None);
    assert!(pts(&b["poles"]).len() >= 5);
    assert_eq!(e.constraints, vec![json!({"type": "horizontal", "line": "l1"})]);
}

#[test]
fn nothing_converts_without_a_selected_spline() {
    let shapes = json!([
        {"id": "s1", "type": "spline", "points": serde_json::from_str::<Value>(WAVY).unwrap()},
        {"id": "l1", "type": "line", "x1": 40.0, "y1": 3.0, "x2": 52.5, "y2": 11.0}
    ]);
    let mut e = editor(shapes.clone(), json!([]));
    e.selected = vec!["l1".into()];
    assert_eq!(e.edit_as_control_points(), None);
    assert_eq!(Value::Array(e.entities.clone()), shapes);
}

#[test]
fn the_menu_offers_edit_as_control_points_only_with_a_spline_selected() {
    let shapes = json!([
        {"id": "s1", "type": "spline", "points": serde_json::from_str::<Value>(WAVY).unwrap()},
        {"id": "s2", "type": "spline", "points": [{"x": 3.5, "y": -8.0}, {"x": 17.0, "y": 6.25}]},
        {"id": "l1", "type": "line", "x1": 40.0, "y1": 3.0, "x2": 52.5, "y2": 11.0}
    ]);
    let mut e = editor(shapes, json!([]));
    e.selected = vec!["l1".into()];
    assert!(!e.menu(None, 1.0).contains(&Entry::EditAsControlPoints));
    e.selected = vec!["l1".into(), "s2".into()];
    let rows = e.menu(None, 1.0);
    assert_eq!(rows[0], Entry::EditAsControlPoints);
    assert_eq!(e.menu_run(&Entry::EditAsControlPoints).as_deref(), Some("Edit as Control Points"));
    assert_eq!(
        e.entities[1],
        json!({"id": "s2", "type": "bspline", "poles": [{"x": 3.5, "y": -8.0}, {"x": 17.0, "y": 6.25}]})
    );
    assert_eq!(e.entities[0]["type"], json!("spline"));
    assert!(!e.menu(None, 1.0).contains(&Entry::EditAsControlPoints), "a control point spline is done");
}

fn curves() -> Value {
    json!([
        {"id": "b1", "type": "bspline", "poles": [{"x": -7.5, "y": 3.25}, {"x": 4.0, "y": 15.5}, {"x": 18.25, "y": 9.0}, {"x": 31.0, "y": 22.75}, {"x": 44.5, "y": 12.0}]},
        {"id": "b2", "type": "bspline", "closed": true, "poles": [{"x": 60.0, "y": -10.0}, {"x": 75.0, "y": -4.0}, {"x": 71.0, "y": 8.0}, {"x": 58.0, "y": 5.0}]},
        {"id": "l1", "type": "line", "x1": -20.0, "y1": -6.5, "x2": -3.0, "y2": -14.0}
    ])
}

fn b1() -> Vec<DVec2> {
    pts(&curves()[0]["poles"])
}

fn b2() -> Vec<DVec2> {
    pts(&curves()[1]["poles"])
}

#[test]
fn held_poles_lists_each_pole_a_constraint_names_once_in_order() {
    assert_eq!(held_poles(&[], "b1", 5), Vec::<usize>::new());
    let one = [json!({"type": "fix", "e": "b1", "p": 3})];
    assert_eq!(held_poles(&one, "b1", 5), vec![2]);
    let many = [
        json!({"type": "p2pDistance", "id": "d1", "e1": "b1", "p1": 4, "e2": "b1", "p2": 0, "value": 9.5}),
        json!({"type": "coincident", "e1": "l1", "p1": 0, "e2": "b1", "p2": 1}),
        json!({"type": "fix", "e": "b1", "p": 3.0}),
        json!({"type": "fix", "e": "b1", "p": 4}),
        json!({"type": "fix", "e": "b2", "p": 2}),
        json!({"type": "fix", "e": "b1", "p": 9}),
        json!({"type": "radius", "id": "d2", "e": "b1", "value": 3}),
    ];
    assert_eq!(held_poles(&many, "b1", 5), vec![0, 2, 3, 4]);
}

#[test]
fn a_selected_curve_shows_its_polygon_and_every_pole_with_the_picked_one_flagged() {
    let mut e = editor(curves(), json!([]));
    assert_eq!(e.pole_marks(), vec![], "nothing selected, nothing held");
    e.selected = vec!["b1".into(), "b2".into(), "l1".into()];
    e.pole = Some(("b1".into(), 3));
    let open = b1();
    let mut ring = b2();
    ring.push(ring[0]);
    assert_eq!(
        e.pole_marks(),
        vec![
            PoleMarks {
                polygon: Some(open.clone()),
                poles: open.iter().enumerate().map(|(k, q)| (*q, k == 3)).collect(),
            },
            PoleMarks { polygon: Some(ring), poles: b2().into_iter().map(|q| (q, false)).collect() },
        ]
    );
}

#[test]
fn an_unselected_curve_shows_only_its_held_poles() {
    let one = json!([{"type": "fix", "e": "b2", "p": 3}]);
    let e = editor(curves(), one);
    assert_eq!(e.pole_marks(), vec![PoleMarks { polygon: None, poles: vec![(b2()[2], false)] }]);
    let many = json!([
        {"type": "fix", "e": "b1", "p": 0},
        {"type": "fix", "e": "b1", "p": 4},
        {"type": "fix", "e": "b1", "p": 1}
    ]);
    let mut e = editor(curves(), many);
    e.pole = Some(("b1".into(), 3));
    let q = b1();
    assert_eq!(
        e.pole_marks(),
        vec![PoleMarks { polygon: None, poles: vec![(q[0], false), (q[3], false), (q[4], false)] }],
        "a pole picked on an unselected curve is not flagged"
    );
}

#[test]
fn pole_at_finds_the_nearest_pole_of_a_selected_curve_within_the_tolerance() {
    let mut e = editor(curves(), json!([]));
    let probe = DVec2::new(4.75, 16.5);
    assert_eq!(e.pole_at(probe, 1.25), None, "unselected");
    e.selected = vec!["b1".into()];
    assert_eq!(e.pole_at(probe, 1.25), Some(("b1".into(), 1)));
    assert_eq!(e.pole_at(probe, 1.2499), None);
    assert_eq!(e.pole_at(DVec2::new(12.0, 12.0), 20.0), Some(("b1".into(), 2)), "8.7 to pole 1, 6.9 to pole 2");
    e.selected = vec!["b1".into(), "b2".into()];
    assert_eq!(e.pole_at(DVec2::new(52.0, 9.5), 20.0), Some(("b2".into(), 3)), "7.9 to b1's last, 7.5 to b2's");
}

#[test]
fn selected_pole_holds_only_while_its_curve_is_selected_and_long_enough() {
    let mut e = editor(curves(), json!([]));
    e.selected = vec!["b1".into()];
    e.pole = Some(("b1".into(), 4));
    assert_eq!(e.selected_pole(), Some(("b1".into(), 4)));
    e.selected = vec!["b2".into()];
    assert_eq!(e.selected_pole(), None, "deselected");
    e.selected = vec!["b1".into()];
    e.entities[0]["poles"].as_array_mut().unwrap().pop();
    e.resolve(false);
    assert_eq!(e.selected_pole(), None, "an undo left four poles");
    e.pole = Some(("b1".into(), 3));
    assert_eq!(e.selected_pole(), Some(("b1".into(), 3)));
    e.selected = vec!["l1".into()];
    e.pole = Some(("l1".into(), 0));
    assert_eq!(e.selected_pole(), None, "a line has no poles");
}

#[test]
fn on_polygon_follows_the_legs_of_selected_curves_and_a_closed_one_wraps() {
    let mut e = editor(curves(), json!([]));
    let q = b1();
    let n = (q[1] - q[0]).perp().normalize();
    let near_leg = (q[0] + q[1]) / 2.0 + n * 0.5;
    assert!(!e.on_polygon(near_leg, 0.6), "unselected");
    e.selected = vec!["b1".into(), "b2".into()];
    assert!(e.on_polygon(near_leg, 0.6));
    assert!(!e.on_polygon(near_leg, 0.4));
    assert!(e.on_polygon(DVec2::new(59.0, -2.5), 0.6), "b2's closing leg");
    assert!(!e.on_polygon((q[4] + q[0]) / 2.0, 0.6), "b1 is open");
}

#[test]
fn reloading_a_changed_sketch_drops_the_picked_pole_and_a_second_document_starts_without_one() {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    add_sketch(&mut d, json!("XY")).unwrap();
    let mut e = Editor::open(&d, "sketch1").unwrap();
    e.entities = curves().as_array().unwrap().clone();
    e.resolve(false);
    e.write(&mut d).unwrap();
    e.selected = vec!["b1".into()];
    e.pole = Some(("b1".into(), 2));
    assert!(e.reload(&d));
    assert_eq!(e.selected_pole(), Some(("b1".into(), 2)), "an unchanged document keeps it");
    let before = e.entities.clone();
    e.entities[0]["poles"][2]["x"] = json!(19.5);
    e.write(&mut d).unwrap();
    e.entities = before;
    assert!(e.reload(&d));
    assert_eq!(e.pole, None);
    let mut other = json!({"features": []}).as_object().cloned().unwrap();
    add_sketch(&mut other, json!("XZ")).unwrap();
    assert_eq!(Editor::open(&other, "sketch1").unwrap().pole, None);
}

#[test]
fn a_right_click_picks_a_pole_of_a_selected_curve_and_only_selects_an_unselected_one() {
    let mut e = editor(curves(), json!([]));
    let b = Bspline::of(&e.solved.entities[0]).unwrap();
    let (a, z) = b.range();
    let on = b.point((a + z) * 0.37);
    e.menu(Some(DVec2::new(on.x, on.y)), 0.5);
    assert_eq!((e.selected.clone(), e.pole.clone()), (vec!["b1".to_string()], None));
    e.menu(Some(DVec2::new(31.3, 22.5)), 0.5);
    assert_eq!(e.selected_pole(), Some(("b1".into(), 3)));
}

#[test]
fn a_selected_spline_shows_its_fit_points_and_an_inner_one_drags_alone() {
    let line = json!({"id": "l1", "type": "line", "x1": 70, "y1": -9, "x2": 82, "y2": 13.5});
    let wavy: Value = serde_json::from_str(WAVY).unwrap();
    let mut e = editor(json!([{"id": "s1", "type": "spline", "points": wavy}, line]), json!([]));
    let was = pts(&wavy);
    assert_eq!(e.pole_marks(), vec![]);
    e.selected = vec!["s1".into(), "l1".into()];
    let marks = PoleMarks { polygon: None, poles: was.iter().map(|q| (*q, false)).collect() };
    assert_eq!(e.pole_marks(), vec![marks]);

    e.selected.clear();
    assert!(!e.drag_start(DVec2::new(21.5, 11.5), 2.0));
    assert!(e.drag_start(DVec2::new(21.0, 9.75), 2.0));
    assert_eq!(e.grabbed_spline().as_deref(), Some("s1"));
    e.drag_snapped(DVec2::new(22.0, 9.5), 10.0, false);
    let near = pts(&e.entities[0]["points"])[2];
    assert!(near.distance(DVec2::new(22.0, 9.5)) < 1e-6, "it does not snap back to where it was: {near}");
    e.drag_snapped(DVec2::new(24.25, -3.5), 10.0, true);
    assert_eq!(e.drag_end(), Some(crate::i18n::t("sketch.step.drag")));
    let mut want = was.clone();
    want[2] = DVec2::new(24.25, -3.5);
    let now = pts(&e.entities[0]["points"]);
    assert_eq!(now.len(), 5);
    assert!(now.iter().zip(&want).all(|(a, b)| a.distance(*b) < 1e-6), "{now:?}");
    assert_eq!(e.entities[1], line);

    assert!(e.drag_start(DVec2::new(-12.5, 4.5), 2.0));
    assert_eq!(e.grabbed_spline(), None, "an end is shared with other shapes, it selects nothing");
}
