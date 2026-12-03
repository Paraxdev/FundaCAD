use glam::DVec2;
use serde_json::{json, Value};

use super::place::PlaceAt;
use super::{Editor, Entity, Tool};

fn editor(tool: Tool) -> Editor {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    super::add_sketch(&mut d, json!("XY")).unwrap();
    let mut e = Editor::open(&d, "sketch1").unwrap();
    e.set_tool(tool);
    e.snap_grid = false;
    e
}

// Tab is \t, Enter is \n, anything else is typed.
fn keys(e: &mut Editor, typed: &str) -> Option<String> {
    let mut out = None;
    for c in typed.chars() {
        let (k, ch) = match c {
            '\t' => ("tab".to_string(), None),
            '\n' => ("enter".to_string(), None),
            c => (c.to_string(), Some(c.to_string())),
        };
        out = e.dims_key(&k, ch.as_deref(), false, 1.).flatten();
    }
    out
}

fn start(e: &mut Editor, from: DVec2, to: DVec2) {
    e.click(from, 10.);
    e.hover(to, 10.);
}

fn dist(id: &str, line: &str, value: f64) -> Value {
    json!({"type": "distance", "id": id, "line": line, "value": value})
}

fn rect_size(e: &Editor, id: &str) -> Option<(f64, f64)> {
    e.solved.entities.iter().find_map(|s| match s {
        Entity::Rectangle { id: i, width, height, .. } if i == id => Some((*width, *height)),
        _ => None,
    })
}

const FROM: DVec2 = DVec2::new(12.5, -7.25);
const TO: DVec2 = DVec2::new(37.75, 9.5);

#[test]
fn a_typed_width_and_a_tab_locked_height_stay_as_two_distances() {
    let mut e = editor(Tool::Rectangle);
    start(&mut e, FROM, TO);
    let label = keys(&mut e, "40\t\t\n");
    assert_eq!(label, Some(crate::i18n::tr!("step.label.add", step = super::dims::shape_name(&e.entities, "rect1"))));
    assert_eq!(e.constraints, vec![dist("d1", "rect1~0", 40.), dist("d2", "rect1~1", 16.75)]);
    let (w, h) = rect_size(&e, "rect1").unwrap();
    assert!((w - 40.).abs() < 1e-6 && (h - 16.75).abs() < 1e-6, "{w} {h}");
    let ds: Vec<_> =
        e.dims(0.).into_iter().filter(|d| d.constraint.is_some()).map(|d| (d.key, d.place_at, d.value)).collect();
    assert_eq!(
        ds,
        vec![
            ("constraints.d1.value".into(), Some(PlaceAt::Entity { id: "rect1".into(), field: "width" }), 40.),
            ("constraints.d2.value".into(), Some(PlaceAt::Entity { id: "rect1".into(), field: "height" }), 16.75),
        ]
    );
}

#[test]
fn only_the_typed_width_becomes_a_dimension_when_height_is_left_free() {
    let mut e = editor(Tool::Rectangle);
    start(&mut e, FROM, TO);
    keys(&mut e, "22.5\n");
    assert_eq!(e.constraints, vec![dist("d1", "rect1~0", 22.5)]);
}

#[test]
fn a_clicked_rectangle_with_nothing_locked_gets_no_dimension() {
    let mut e = editor(Tool::Rectangle);
    start(&mut e, FROM, TO);
    assert!(e.click(TO, 10.).is_some());
    assert_eq!(e.constraints, Vec::<Value>::new());
    assert_eq!(rect_size(&e, "rect1"), Some((25.25, 16.75)));
}

#[test]
fn a_typed_circle_diameter_stays_as_a_diameter() {
    let mut e = editor(Tool::Circle);
    start(&mut e, DVec2::new(-6.5, 3.5), DVec2::new(-1.25, 7.75));
    keys(&mut e, "12\n");
    assert_eq!(e.constraints, vec![json!({"type": "diameter", "id": "d1", "circle": "circle1", "value": 12.})]);
    let r = e.solved.entities.iter().find_map(|s| match s {
        Entity::Circle { radius, .. } => Some(*radius),
        _ => None,
    });
    assert!((r.unwrap() - 6.).abs() < 1e-6);
    let ds: Vec<_> = e.dims(0.).into_iter().map(|d| (d.key, d.value, d.diameter)).collect();
    assert_eq!(ds, vec![("constraints.d1.value".to_string(), 12., true)]);
}

#[test]
fn a_typed_line_and_a_polygon_keep_no_dimension() {
    let mut e = editor(Tool::Line);
    start(&mut e, DVec2::new(4.5, -3.25), DVec2::new(28.5, 14.75));
    assert!(keys(&mut e, "30\n").is_some());
    assert_eq!(e.entities.len(), 1);
    assert_eq!(e.constraints, Vec::<Value>::new());

    let mut e = editor(Tool::Polygon);
    start(&mut e, DVec2::new(4.5, -3.25), DVec2::new(19.5, 2.75));
    assert!(e.click(DVec2::new(19.5, 2.75), 10.).is_some());
    assert_eq!(e.constraints, Vec::<Value>::new());
}

#[test]
fn a_second_rectangle_carries_nothing_over_from_the_first() {
    let mut e = editor(Tool::Rectangle);
    start(&mut e, FROM, TO);
    keys(&mut e, "40\t\t\n");
    let (b, c) = (DVec2::new(-31.5, 18.25), DVec2::new(-12.25, 29.5));
    start(&mut e, b, c);
    assert!(e.click(c, 10.).is_some());
    assert_eq!(e.constraints, vec![dist("d1", "rect1~0", 40.), dist("d2", "rect1~1", 16.75)]);
    let (w, h) = rect_size(&e, "rect1").unwrap();
    assert!((w - 40.).abs() < 1e-6 && (h - 16.75).abs() < 1e-6, "{w} {h}");
    assert_eq!(rect_size(&e, "rect2"), Some((19.25, 11.25)));

    start(&mut e, DVec2::new(71.5, -42.75), DVec2::new(80.25, -29.5));
    keys(&mut e, "\t15\n");
    assert_eq!(e.constraints[2..], [dist("d3", "rect3~0", 8.75), dist("d4", "rect3~1", 15.)]);
}
