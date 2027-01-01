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
fn a_typed_center_rectangle_stays_on_its_center_with_both_sizes() {
    let mut e = editor(Tool::CenterRectangle);
    start(&mut e, FROM, TO);
    let shown = e.dims_in.as_ref().unwrap().fields.iter().map(|f| f.live).collect::<Vec<_>>();
    assert_eq!(shown, [50.5, 33.5]);
    keys(&mut e, "40\t18");
    let pv = e.preview().unwrap();
    assert_eq!((&pv["type"], pv["width"].as_f64(), pv["height"].as_f64()), (&json!("rectangle"), Some(40.), Some(18.)));
    assert!(keys(&mut e, "\n").is_some());
    assert_eq!(e.constraints, vec![dist("d1", "rect1~0", 40.), dist("d2", "rect1~1", 18.)]);
    let Entity::Rectangle { x, y, .. } = &e.solved.entities[0] else { panic!("{:?}", e.solved.entities) };
    assert_eq!((*x, *y), (FROM.x, FROM.y));
}

#[test]
fn a_three_point_rectangle_keeps_the_width_and_the_height_typed_one_after_the_other() {
    let mut e = editor(Tool::Rectangle3);
    start(&mut e, FROM, TO);
    assert_eq!(keys(&mut e, "30\t25\n"), None);
    let edge = DVec2::from_angle(25f64.to_radians());
    assert!(e.clicks[1].p.distance(FROM + edge * 30.) < 1e-9);
    e.hover(FROM + edge.perp() * -7., 10.);
    assert!(keys(&mut e, "12\n").is_some());
    assert_eq!(e.constraints, vec![dist("d1", "rect1~0", 30.), dist("d2", "rect1~1", 12.)]);
    let Entity::Rectangle { x, y, angle, .. } = &e.solved.entities[0] else { panic!("{:?}", e.solved.entities) };
    assert_eq!(*angle, 25.);
    assert!(DVec2::new(*x, *y).distance(FROM + edge * 15. - edge.perp() * 6.) < 2e-3, "{x} {y}");

    e.constraints.clear();
    e.clicks.clear();
    start(&mut e, FROM, TO);
    keys(&mut e, "30\n");
    e.click(FROM + DVec2::new(0., 20.), 10.);
    assert_eq!(e.constraints, vec![dist("d1", "rect2~0", 30.)]);
}

#[test]
fn a_typed_two_point_circle_stays_on_its_first_point_with_its_diameter() {
    let mut e = editor(Tool::Circle2);
    start(&mut e, FROM, FROM + DVec2::new(3., 4.));
    keys(&mut e, "20\n");
    assert_eq!(e.constraints, vec![json!({"type": "diameter", "id": "d1", "circle": "circle1", "value": 20.})]);
    assert_eq!((e.entities[0]["x"].as_f64(), e.entities[0]["y"].as_f64()), (Some(18.5), Some(0.75)));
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

const ARC_A: DVec2 = DVec2::new(12.5, -3.5);
const ARC_B: DVec2 = DVec2::new(32.5, 11.5);

fn arc_radius(e: &Editor, id: &str) -> Option<f64> {
    e.solved.entities.iter().find(|s| s.id() == id).and_then(|s| s.as_round()).map(|(_, r)| r)
}

#[test]
fn a_typed_arc_radius_stays_as_a_radius_dimension() {
    let mut e = editor(Tool::Arc);
    e.click(ARC_A, 10.);
    e.click(ARC_B, 10.);
    e.hover(DVec2::new(18.9, 9.2), 10.);
    let rows: Vec<_> = super::heads::heads(&e, crate::prefs::units::Unit::Mm, '.')
        .unwrap()
        .rows
        .into_iter()
        .map(|r| (r.label, r.held))
        .collect();
    assert_eq!(rows, vec![("Radius".to_string(), false)]);
    assert!(keys(&mut e, "20\n").is_some());
    assert_eq!(e.constraints, vec![json!({"type": "radius", "id": "d1", "e": "arc1", "value": 20.})]);
    let r = arc_radius(&e, "arc1").unwrap();
    assert!((r - 20.).abs() < 1e-6, "{r}");
    assert!(e.clicks.is_empty());

    e.click(ARC_A + DVec2::new(40., 3.), 10.);
    e.click(ARC_B + DVec2::new(40., 3.), 10.);
    e.click(DVec2::new(59.5, 2.25), 10.);
    assert_eq!(e.constraints.len(), 1);
}

#[test]
fn a_short_arc_radius_keeps_the_arc_open() {
    let mut e = editor(Tool::Arc);
    e.click(ARC_A, 10.);
    e.click(ARC_B, 10.);
    e.hover(DVec2::new(18.9, 9.2), 10.);
    assert_eq!(keys(&mut e, "12.4999\n"), None);
    assert_eq!((e.entities.len(), e.clicks.len()), (0, 2));
    assert!(e.dims_in.as_ref().unwrap().problem.is_some());
}

#[test]
fn a_tangent_arc_shows_no_radius_field() {
    let mut e = editor(Tool::Line);
    e.click(DVec2::new(2.5, 1.5), 10.);
    e.click(ARC_A, 10.);
    e.set_tool(Tool::Arc);
    e.tangent_arc = true;
    e.click(ARC_A, 10.);
    assert!(e.tangent_from().is_some());
    e.hover(ARC_B, 10.);
    assert_eq!(e.clicks.len(), 1);
    assert_eq!(e.dims_in, None);
    assert_eq!(super::heads::heads(&e, crate::prefs::units::Unit::Mm, '.'), None);
}
