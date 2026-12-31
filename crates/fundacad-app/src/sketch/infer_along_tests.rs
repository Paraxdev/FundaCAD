use glam::DVec2;
use serde_json::json;

use super::infer_along::infer_along;
use super::snap::Kind;
use super::{Editor, Tool};

fn p(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

#[test]
fn the_nearest_line_running_the_same_way_or_square_to_it_is_named() {
    let slant = |id: &str, x: f64, y: f64| (id.to_string(), p(x, y), p(x + 40.0, y + 20.0));
    let lines = || [slant("far", 5.0, -90.0), slant("near", 5.0, 25.0), slant("next", 5.0, 50.0)];
    let ask = |to| infer_along(p(12.0, 11.0), to, 1.0, lines()).map(|(w, end)| (w.kind, w.line, end));

    // 0.5 mm beside the slant of 1 in 2.
    let (kind, line, end) = ask(p(52.0, 31.5)).unwrap();
    assert_eq!((kind, line.as_str()), ("parallel", "near"));
    let d = end - p(12.0, 11.0);
    assert!((d.y / d.x - 0.5).abs() < 1e-9 && end.distance(p(52.0, 31.5)) < 0.5, "{end}");

    let (kind, _, end) = ask(p(2.4, 31.0)).unwrap();
    let d = end - p(12.0, 11.0);
    assert_eq!(kind, "perpendicular");
    assert!((d.x / d.y + 0.5).abs() < 1e-9, "{end}");

    assert_eq!(ask(p(52.0, 35.0)), None);
    assert_eq!(ask(p(12.3, 11.2)), None);
    // No line within reach of either end.
    assert_eq!(infer_along(p(412.0, 11.0), p(452.0, 31.5), 1.0, lines()), None);
}

fn editor(entities: serde_json::Value) -> Editor {
    let doc = json!({"features": [{"id": "sketch1", "type": "sketch", "plane": "XY", "entities": entities}]});
    let mut e = Editor::open(doc.as_object().unwrap(), "sketch1").unwrap();
    e.set_tool(Tool::Line);
    e.snap_grid = false;
    e
}

#[test]
fn a_line_drawn_along_a_slanted_one_keeps_to_it() {
    let mut e = editor(json!([{"id": "l1", "type": "line", "x1": 7.0, "y1": 25.0, "x2": 47.0, "y2": 45.0}]));
    e.click(p(12.0, 11.0), 10.0);
    e.hover(p(51.7, 31.2), 10.0);
    assert_eq!(e.along_hint().map(|(w, ..)| w.kind), Some("parallel"));
    let shown = e.preview().unwrap();
    e.click(p(51.7, 31.2), 10.0).unwrap();
    let line = e.entities[1].clone();
    assert!((shown["x2"].as_f64().unwrap() - line["x2"].as_f64().unwrap()).abs() < 2e-3);
    let n = |k: &str| line[k].as_f64().unwrap();
    assert!(((n("y2") - n("y1")) / (n("x2") - n("x1")) - 0.5).abs() < 1e-4, "{line}");
    let c = &e.constraints[0];
    assert_eq!(
        (&c["type"], &c["l1"], &c["l2"], &c["soft"]),
        (&json!("parallel"), &line["id"], &json!("l1"), &json!(true))
    );

    // From its end square to it, the last line drawn is the one it is square to.
    let end = p(n("x2"), n("y2"));
    e.click(end + p(-10.2, 20.1), 10.0).unwrap();
    let c = e.constraints.iter().find(|c| c["type"] == "perpendicular").unwrap();
    assert_eq!((&c["l1"], &c["l2"]), (&e.entities[2]["id"], &line["id"]));
}

#[test]
fn a_line_that_goes_on_from_an_arc_or_a_line_is_tied_to_it_before_any_other_line() {
    // A quarter turn about (5, 20), it ends at (13, 14) and runs on toward (3, 4).
    let arc = json!({"id": "a1", "type": "arc", "x1": -3.0, "y1": 14.0, "x2": 13.0, "y2": 14.0, "mx": 5.0, "my": 10.0});
    let beside = json!({"id": "l1", "type": "line", "x1": 20.0, "y1": 14.0, "x2": 44.0, "y2": 46.5});
    let mut e = editor(json!([arc, beside]));
    let from = p(13.0, 14.0);
    e.click(from, 10.0);
    let on = p(0.6, 0.8);
    let to = from + on * 30.0 + on.perp() * 0.9;
    e.hover(to, 10.0);
    let (along, _, end) = e.along_hint().expect("runs on from the arc");
    assert_eq!((along.kind, along.line.as_str(), along.path.len() > 2), ("tangent2", "a1", true));
    assert!(end.distance(from + on * 30.0) < 1e-3, "{end}");
    e.click(to, 10.0).unwrap();
    let tie = e.constraints.last().unwrap().clone();
    assert_eq!((&tie["type"], &tie["b"], &tie["soft"]), (&json!("tangent2"), &json!("a1"), &json!(true)));
    assert!(e.solved.conflicts.is_empty() && e.solved.ok, "{:?}", e.solved.conflicts);

    // On again from the end of that line, and back along it, which goes on from nothing.
    let end = p(e.entities[2]["x2"].as_f64().unwrap(), e.entities[2]["y2"].as_f64().unwrap());
    e.hover(end - on * 12.0 + on.perp() * 0.2, 10.0);
    assert_ne!(e.along_hint().map(|(w, ..)| w.kind), Some("collinear"));
    e.click(end + on * 15.0 - on.perp() * 0.4, 10.0).unwrap();
    let tie = e.constraints.last().unwrap();
    assert_eq!(
        (&tie["type"], &tie["l1"], &tie["l2"]),
        (&json!("collinear"), &e.entities[3]["id"], &e.entities[2]["id"])
    );
}

#[test]
fn horizontal_wins_and_ctrl_or_a_real_point_keeps_the_end() {
    let slight = json!([
        {"id": "l1", "type": "line", "x1": 7.0, "y1": 30.0, "x2": 47.0, "y2": 32.0},
        {"id": "r1", "type": "rectangle", "x": 30.0, "y": -20.0, "width": 30.0, "height": 9.0, "angle": 24.0},
    ]);
    let mut e = editor(slight);
    e.click(p(12.0, 11.0), 10.0);
    e.hover(p(52.0, 12.9), 10.0);
    assert_eq!((e.line_axis_hint(), e.along_hint().is_some()), (Some("horizontal"), false));

    let along = DVec2::from_angle(24f64.to_radians());
    let to = p(12.0, 11.0) + along * 40.0 + along.perp() * 0.4;
    e.hover(to, 5.0);
    assert_eq!(e.along_hint().map(|(w, ..)| w.line.clone()).as_deref(), Some("r1~2"));
    assert!(e.set_free(true, 5.0));
    assert!(e.along_hint().is_none() && e.cursor.as_ref().unwrap().p == to);
    e.set_free(false, 5.0);

    // A point near the end is not on the direction, so it is taken and nothing is said about running along.
    e.entities.push(json!({"id": "p1", "type": "point", "x": to.x, "y": to.y}));
    e.resolve(false);
    e.hover(to + p(0.1, -0.1), 5.0);
    assert_eq!(e.cursor.as_ref().unwrap().kind, Kind::Endpoint);
    assert!(e.along_hint().is_none());
}
