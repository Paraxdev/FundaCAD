use glam::DVec2;
use serde_json::{json, Value};

use super::*;
use crate::sketch::{add_sketch, Editor};

fn editor(shapes: Value, constraints: Value) -> Editor {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    add_sketch(&mut d, json!("XY")).unwrap();
    let mut e = Editor::open(&d, "sketch1").unwrap();
    e.entities = shapes.as_array().unwrap().clone();
    e.constraints = constraints.as_array().unwrap().clone();
    e.resolve(false);
    e
}

fn line(id: &str, a: (f64, f64), b: (f64, f64)) -> Value {
    json!({"id": id, "type": "line", "x1": a.0, "y1": a.1, "x2": b.0, "y2": b.1})
}

fn ends(v: &[End]) -> Vec<(&str, i64)> {
    v.iter().map(|e| (e.entity.as_str(), e.p)).collect()
}

/// A square of four lines, its last corner left `gap` short.
fn square(gap: f64) -> Value {
    json!([
        line("a", (0., 0.), (20., 0.)),
        line("b", (20., 0.), (20., 20.)),
        line("c", (20., 20.), (0., 20.)),
        line("d", (0., 20.), (0., gap)),
    ])
}

#[test]
fn a_lone_line_has_two_open_ends() {
    let e = editor(json!([line("a", (0., 0.), (10., 0.))]), json!([]));
    let le = e.loose_now(0.5);
    assert_eq!(ends(&le.open), [("a", 0), ("a", 1)]);
    assert!(le.untied.is_empty());
}

#[test]
fn ends_meeting_by_position_are_untied_and_one_coincident_ties_both() {
    let e = editor(json!([line("a", (0., 0.), (10., 0.)), line("b", (10., 0.), (10., 10.))]), json!([]));
    let le = e.loose_now(0.5);
    assert_eq!(ends(&le.open), [("a", 0), ("b", 1)]);
    assert_eq!(le.untied.len(), 2);
    assert!(le.untied.iter().all(|u| u.tieable && matches!(u.touches, Touch::End { .. })));
    let ties = tie_constraints(&le, &e.constraints);
    assert_eq!(ties, [json!({"type": "coincident", "e1": "a", "p1": 1, "e2": "b", "p2": 0})]);
}

#[test]
fn a_coincident_ties_the_ends_it_joins() {
    let c = json!([{"type": "coincident", "e1": "a", "p1": 1, "e2": "b", "p2": 0}]);
    let e = editor(json!([line("a", (0., 0.), (10., 0.)), line("b", (10., 0.), (10., 10.))]), c);
    let le = e.loose_now(0.5);
    assert!(le.untied.is_empty());
    assert_eq!(le.open.len(), 2);
}

#[test]
fn an_end_on_the_middle_of_a_line_ties_to_the_curve() {
    let e = editor(json!([line("a", (0., 0.), (20., 0.)), line("b", (10., 0.2), (10., 10.))]), json!([]));
    let le = e.loose_now(0.5);
    let u = le.untied.iter().find(|u| u.end.entity == "b").unwrap();
    assert_eq!(u.touches, Touch::Curve { entity: "a".into() });
    assert!((u.gap - 0.2).abs() < 1e-9);
    let ties = tie_constraints(&le, &[]);
    assert_eq!(ties, [json!({"type": "pointOnCurve", "e": "b", "p": 0, "curve": "a"})]);
}

#[test]
fn construction_and_closed_shapes_have_no_loose_ends() {
    let mut c = line("k", (0., 0.), (5., 0.));
    c["construction"] = json!(true);
    let shapes = json!([c, {"id": "r", "type": "rectangle", "x": 0, "y": 0, "width": 10, "height": 5},
        {"id": "o", "type": "circle", "x": 30, "y": 0, "radius": 4}]);
    assert_eq!(*editor(shapes, json!([])).loose_now(0.5), LooseEnds::default());
}

#[test]
fn a_small_gap_is_reported_with_the_reach_that_closes_it() {
    let e = editor(square(1.0), json!([]));
    let r = gap_report(&e.solved.entities, &|_| false, &e.constraints, 0.1);
    assert_eq!(r.kind, GapKind::Gap);
    assert_eq!(r.open, 2);
    assert!((r.gap_mm - 1.0).abs() < 1e-9 && r.reach > 1.0);
    let far = editor(json!([line("a", (0., 0.), (20., 0.)), line("b", (20., 0.), (20., 20.))]), json!([]));
    assert_eq!(gap_report(&far.solved.entities, &|_| false, &far.constraints, 0.1).kind, GapKind::Tieable);
}

#[test]
fn tie_loose_ends_closes_the_square_in_one_step_and_says_how_many() {
    let mut e = editor(square(0.0), json!([]));
    let (label, gap) = e.tie_loose_ends(0.5, None);
    assert_eq!(label, Some(crate::i18n::t("tool.tieLooseEnds")));
    assert_eq!(gap, None);
    assert_eq!(e.constraints.len(), 4);
    assert_eq!(*e.loose_now(0.5), LooseEnds::default());
    assert_eq!(e.notice, Some(crate::i18n::tr!("sketch.mode.tied", n = 4, rest = 0)));
}

#[test]
fn nothing_in_reach_offers_the_gap_and_ties_it_once_widened() {
    let corners = json!([
        {"type": "coincident", "e1": "a", "p1": 1, "e2": "b", "p2": 0},
        {"type": "coincident", "e1": "b", "p1": 1, "e2": "c", "p2": 0},
        {"type": "coincident", "e1": "c", "p1": 1, "e2": "d", "p2": 0},
    ]);
    let mut e = editor(square(1.0), corners);
    let (label, gap) = e.tie_loose_ends(0.1, None);
    assert_eq!(label, None);
    let gap = gap.expect("a gap to close");
    assert_eq!(e.notice.take(), Some(nothing_to_tie(&e.loose_now(0.1), &gap)));
    assert!(e.tie_loose_ends(0.1, Some(gap.reach)).0.is_some());
    assert!(e.loose_now(0.1).open.is_empty());
}

#[test]
fn two_digits_reads_as_fundacad_1_to_precision() {
    assert_eq!(two_digits(1.0), "1");
    assert_eq!(two_digits(0.25), "0.25");
    assert_eq!(two_digits(12.34), "12");
    assert_eq!(two_digits(0.1 + 0.2), "0.3");
    assert_eq!(two_digits(DVec2::ONE.length()), "1.4");
}

#[test]
fn ends_of_five_thousand_separate_lines_are_found_at_once() {
    let shapes: Vec<Entity> = (0..5000)
        .map(|i| {
            let (x, y) = (f64::from(i % 50) * 12.0, f64::from(i / 50) * 5.0);
            // Every hundredth line ends just short of the middle of the one above it.
            let (dx, dy) = if i % 100 == 0 { (2.5, 5.4) } else { (5.0, 1.0) };
            Entity::Line { id: format!("l{i}"), x1: x, y1: y, x2: x + dx, y2: y + dy }
        })
        .collect();
    let began = std::time::Instant::now();
    let le = loose_ends(&shapes, &|_| false, &[], 0.5);
    let took = began.elapsed();
    assert_eq!((le.open.len(), le.untied.len()), (9950, 50));
    for (u, i) in le.untied.iter().zip((0..5000).step_by(100)) {
        assert_eq!((&u.end.entity, u.end.p), (&format!("l{i}"), 1));
        assert_eq!(u.touches, Touch::Curve { entity: format!("l{}", i + 50) });
    }
    assert!(took.as_millis() < 400, "{took:?}");
}

#[test]
fn the_dots_are_found_again_when_a_rule_the_reach_or_a_shape_changed() {
    let mut e = editor(json!([line("a", (0., 0.), (10., 0.)), line("b", (10.2, 0.), (20., 7.))]), json!([]));
    assert_eq!((e.loose_now(0.1).untied.len(), e.loose_now(0.5).untied.len()), (0, 2));
    e.constraints.push(json!({"type": "coincident", "e1": "a", "p1": 1, "e2": "b", "p2": 0}));
    assert!(e.loose_now(0.5).untied.is_empty());
    e.entities.pop();
    e.constraints.clear();
    e.resolve(false);
    assert_eq!(ends(&e.loose_now(0.5).open), [("a", 0), ("a", 1)]);
}

fn open(e: &Editor) -> Vec<(String, i64)> {
    e.arrangement().open.iter().map(|o| (o.entity.clone(), o.p)).collect()
}

#[test]
fn a_hair_of_a_gap_is_open_at_any_zoom_and_a_closed_square_is_not() {
    let e = editor(square(0.02), json!([]));
    assert_eq!(e.loose_now(0.5).open, []);
    assert_eq!(open(&e), [("a".to_string(), 0), ("d".to_string(), 1)]);
    assert!(open(&editor(square(0.0), json!([]))).is_empty());
}

#[test]
fn an_end_on_a_slot_an_arc_or_a_copy_closes_an_area_there() {
    let arc = json!({"id": "r", "type": "arc", "x1": -31.0, "y1": 8.0, "x2": -9.0, "y2": 8.0, "mx": -20.0, "my": 19.0});
    let on_arc = DVec2::new(-20.0, 8.0) + DVec2::from_angle(1.1) * 11.0;
    let slot = json!({"id": "s", "type": "slot", "x1": 0.0, "y1": -40.0, "x2": 30.0, "y2": -40.0, "width": 6.0});
    let mut shapes = vec![arc, slot, line("a", (on_arc.x, on_arc.y), (17.0, -37.0))];
    assert_eq!(open(&editor(json!(shapes), json!([]))), [("r".to_string(), 0), ("r".to_string(), 1)]);
    shapes[2]["x1"] = json!(on_arc.x + 0.05);
    shapes[2]["y2"] = json!(-36.9);
    assert_eq!(open(&editor(json!(shapes), json!([]))).len(), 4);
    shapes[1]["construction"] = json!(true);
    shapes[2]["y2"] = json!(-37.0);
    assert!(open(&editor(json!(shapes), json!([]))).contains(&("a".to_string(), 1)));
}
