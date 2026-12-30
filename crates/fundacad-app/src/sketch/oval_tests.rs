use glam::DVec2;
use serde_json::{json, Value};

use super::*;
use crate::sketch::{add_sketch, snap, Tool};

const PPM: f64 = 10.0;

fn editor(shapes: Value) -> Editor {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    add_sketch(&mut d, json!("XY")).unwrap();
    let mut e = Editor::open(&d, "sketch1").unwrap();
    e.entities = shapes.as_array().unwrap().clone();
    e.resolve(false);
    e.snap_grid = false;
    e
}

fn p(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn keys(e: &mut Editor, typed: &str) -> Option<String> {
    let mut out = None;
    for c in typed.chars() {
        let (k, ch) = match c {
            '\t' => ("tab".to_string(), None),
            '\n' => ("enter".to_string(), None),
            c => (c.to_string(), Some(c.to_string())),
        };
        out = e.dims_key(&k, ch.as_deref(), false, 1.0).flatten();
    }
    out
}

fn numbers(e: &Editor, id: &str) -> [f64; 5] {
    let Some(Entity::Ellipse { x, y, rx, ry, angle, .. }) = e.solved.entities.iter().find(|x| x.id() == id) else {
        panic!("no ellipse {id} in {:?}", e.entities)
    };
    [*x, *y, *rx, *ry, *angle]
}

fn close(a: [f64; 5], b: [f64; 5]) {
    assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 2e-3), "{a:?} is not {b:?}");
}

fn tilted() -> Value {
    json!([{"type": "ellipse", "id": "e", "x": 5, "y": 2, "rx": 10, "ry": 4, "angle": 30}])
}

#[test]
fn three_clicks_set_the_center_and_both_axes() {
    let mut e = editor(json!([]));
    e.set_tool(Tool::Ellipse);
    assert_eq!(e.click(p(20.0, 10.0), PPM), None);
    e.hover(p(20.0, 22.0), PPM);
    assert_eq!(e.preview().unwrap()["type"], "line");
    assert_eq!(e.click(p(20.0, 22.0), PPM), None);
    e.hover(p(15.0, 13.0), PPM);
    assert_eq!(e.preview().unwrap()["type"], "ellipse");
    assert!(e.click(p(15.0, 13.0), PPM).is_some());
    close(numbers(&e, "ellipse1"), [20.0, 10.0, 12.0, 5.0, 90.0]);
    assert_eq!(e.regions().len(), 1);
}

#[test]
fn typed_sizes_make_the_ellipse_without_the_last_click() {
    let mut e = editor(json!([]));
    e.set_tool(Tool::Ellipse);
    e.click(p(20.0, 10.0), PPM);
    e.hover(p(33.0, 12.0), PPM);
    assert!(keys(&mut e, "15\t6\t40\n").is_some());
    close(numbers(&e, "ellipse1"), [20.0, 10.0, 15.0, 6.0, 40.0]);
    e.click(p(60.0, 10.0), PPM);
    e.click(p(70.0, 10.0), PPM);
    e.hover(p(65.0, 3.0), PPM);
    assert!(keys(&mut e, "2.5\n").is_some());
    close(numbers(&e, "ellipse2"), [60.0, 10.0, 10.0, 2.5, 0.0]);
}

#[test]
fn keys_alone_draw_an_ellipse() {
    let mut e = editor(json!([]));
    e.set_tool(Tool::Ellipse);
    e.open_point(crate::prefs::units::Unit::Mm, '.');
    for (key, ch) in [("5", Some("5")), ("tab", None), ("7", Some("7")), ("enter", None)] {
        assert_eq!(e.point_key(key, ch, (1.0, 1.0), '.'), None);
    }
    assert!(keys(&mut e, "20\t8\t30\n").is_some());
    close(numbers(&e, "ellipse1"), [5.0, 7.0, 20.0, 8.0, 30.0]);
}

#[test]
fn an_ellipse_drawn_on_the_origin_stays_there() {
    let mut e = editor(json!([]));
    e.set_tool(Tool::Ellipse);
    for q in [p(0.0, 0.0), p(12.0, 0.0), p(3.0, 5.0)] {
        e.click(q, PPM);
    }
    assert!(e.constraints.iter().any(|c| c["type"] == "fix" && c["e"] == "ellipse1" && c["p"] == 0));
    e.set_tool(Tool::Select);
    assert!(e.drag_start(p(0.0, 0.0), 0.5));
    e.drag_to(p(8.0, 8.0));
    e.drag_end();
    close(numbers(&e, "ellipse1"), [0.0, 0.0, 12.0, 5.0, 0.0]);
}

#[test]
fn both_radii_and_the_angle_are_dimensions() {
    let mut e = editor(tilted());
    let dims: Vec<_> = e.dims(0.0).into_iter().map(|d| (d.key, d.value, d.angle)).collect();
    let want = [("entities.e.rx", 10.0, false), ("entities.e.ry", 4.0, false), ("entities.e.angle", 30.0, true)];
    assert_eq!(dims, want.map(|(k, v, a)| (k.to_string(), v, a)));
    e.set_dim("entities.e.ry", 7.0).unwrap();
    e.set_dim("entities.e.angle", 0.0).unwrap();
    close(numbers(&e, "e"), [5.0, 2.0, 10.0, 7.0, 0.0]);
    assert!(e.set_dim("entities.e.rx", 0.0).is_err());
}

#[test]
fn an_axis_end_sizes_its_axis_and_turns_the_ellipse() {
    let mut e = editor(tilted());
    let end = Oval::of(&e.solved.entities[0]).unwrap().quadrants()[1];
    assert!(e.drag_start(end, 0.5));
    e.drag_to(p(5.0, 8.0));
    assert!(e.drag_end().is_some());
    close(numbers(&e, "e"), [5.0, 2.0, 10.0, 6.0, 0.0]);
    assert!(e.drag_start(p(5.0, 2.0), 0.5));
    e.drag_to(p(9.0, 9.0));
    e.drag_end();
    close(numbers(&e, "e"), [9.0, 9.0, 10.0, 6.0, 0.0]);
}

#[test]
fn a_radius_held_by_a_parameter_stays_through_a_drag() {
    let mut e = editor(json!([]));
    e.params.insert("w".into(), 10.0);
    e.entities = vec![json!({"type": "ellipse", "id": "e", "x": 0, "y": 0, "rx": "w", "ry": 4})];
    e.resolve(false);
    assert!(e.drag_start(p(10.0, 0.0), 0.5));
    e.drag_to(p(0.0, 25.0));
    e.drag_end();
    assert_eq!(e.entities[0]["rx"], "w");
    assert!(e.notice.is_some());
    close(numbers(&e, "e"), [0.0, 0.0, 10.0, 4.0, 90.0]);
}

#[test]
fn center_and_quadrants_snap() {
    let e = editor(json!([{"type": "ellipse", "id": "e", "x": 5, "y": 2, "rx": 10, "ry": 4}]));
    let of = |q: DVec2| {
        let c = snap::candidates(&e.solved.entities, &e.plane);
        c.into_iter().find(|c| c.p.distance(q) < 1e-9).map(|c| c.kind)
    };
    assert_eq!(of(p(5.0, 2.0)), Some(snap::Kind::Center));
    for q in [p(15.0, 2.0), p(5.0, 6.0), p(-5.0, 2.0), p(5.0, -2.0)] {
        assert_eq!(of(q), Some(snap::Kind::Quadrant), "{q}");
    }
}

#[test]
fn a_line_trims_exactly_at_the_ellipse() {
    let mut e = editor(json!([
        {"type": "ellipse", "id": "e", "x": 0, "y": 0, "rx": 10, "ry": 4},
        {"type": "line", "id": "l", "x1": 0, "y1": 0, "x2": 30, "y2": 0}
    ]));
    e.set_tool(Tool::Trim);
    e.click(p(20.0, 0.0), PPM);
    let l = e.entities.iter().find(|e| e["type"] == "line").unwrap();
    assert!((l["x2"].as_f64().unwrap() - 10.0).abs() < 1e-6, "{l}");
}

#[test]
fn trim_and_offset_say_why_an_ellipse_stays_whole() {
    let mut e = editor(json!([
        {"type": "ellipse", "id": "e", "x": 0, "y": 0, "rx": 10, "ry": 4},
        {"type": "line", "id": "l", "x1": -30, "y1": 1, "x2": 30, "y2": 1}
    ]));
    let before = e.entities.clone();
    for (tool, key) in [(Tool::Trim, "sketch.trim.noEllipse"), (Tool::Offset, "sketch.offset.noEllipse")] {
        e.set_tool(tool);
        assert_eq!(e.click(p(0.0, -4.0), PPM), None);
        assert_eq!(e.notice.take(), Some(crate::i18n::t(key)));
        assert_eq!(e.entities, before);
    }
}

#[test]
fn a_mirror_image_turns_the_other_way() {
    let e = editor(tilted());
    let s = e.shape("e").unwrap();
    let m = crate::sketch::modify::reflect(&s, p(0.0, 0.0), p(0.0, 1.0));
    assert_eq!((m["x"].as_f64(), m["angle"].as_f64().map(f64::round)), (Some(-5.0), Some(150.0)));
    let big = crate::sketch::modify::scale(&s, p(5.0, 2.0), 2.0);
    assert_eq!((big["rx"].as_f64(), big["ry"].as_f64()), (Some(20.0), Some(8.0)));
}

#[test]
fn an_angle_held_by_a_parameter_sizes_along_the_axis_only() {
    let mut e = editor(json!([]));
    e.params.insert("a".into(), 90.0);
    e.entities = vec![json!({"type": "ellipse", "id": "e", "x": 0, "y": 0, "rx": 10, "ry": 4, "angle": "a"})];
    e.resolve(false);
    assert!(e.drag_start(p(0.0, 10.0), 0.5));
    e.drag_to(p(7.0, 14.0));
    e.drag_end();
    close(numbers(&e, "e"), [0.0, 0.0, 14.0, 4.0, 90.0]);
}
