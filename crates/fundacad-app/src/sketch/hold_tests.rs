use serde_json::{json, Value};

use super::Hold;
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

/// A held point and a slanted line with one end on it.
fn hung_line(rest: &[Value]) -> Editor {
    let mut cs = vec![
        json!({"type": "fix", "e": "p", "p": 0}),
        json!({"type": "coincident", "e1": "p", "p1": 0, "e2": "a", "p2": 0}),
    ];
    cs.extend(rest.iter().cloned());
    editor(
        json!([
            {"id": "p", "type": "point", "x": 12.5, "y": -7.25},
            {"id": "a", "type": "line", "x1": 12.5, "y1": -7.25, "x2": 41.75, "y2": 23.5},
        ]),
        Value::Array(cs),
    )
}

#[test]
fn only_what_can_still_move_is_named_until_the_last_rule_holds_it() {
    let e = hung_line(&[]);
    assert_eq!(e.hold(), Some(Hold::Loose(vec!["a".into()])));
    assert!(e.solved.is_held("p") && !e.solved.is_held("a"));
    let ends = json!({"type": "fix", "e": "a", "p": 1});
    let e = hung_line(std::slice::from_ref(&ends));
    assert_eq!(e.hold(), Some(Hold::Held));
    assert!(e.solved.is_held("a"));
}

#[test]
fn a_polygon_always_moves_and_an_empty_sketch_says_nothing() {
    assert_eq!(editor(json!([]), json!([])).hold(), None);
    let e = editor(
        json!([{"id": "g", "type": "polygon", "x": 7.0, "y": -3.0, "radius": 9.0, "sides": 5, "angle": 17.0}]),
        json!([]),
    );
    assert_eq!(e.hold(), Some(Hold::Loose(vec!["g".into()])));
}

#[test]
fn fully_defined_constraints_are_not_named_beside_a_shape_that_moves() {
    let mut e = hung_line(&[json!({"type": "fix", "e": "a", "p": 1})]);
    e.entities.push(json!({"id": "g", "type": "polygon", "x": 7.0, "y": -3.0, "radius": 9.0, "sides": 5}));
    e.resolve(false);
    let hold = e.hold().unwrap();
    assert_eq!((&hold, e.solved.dof), (&Hold::Loose(vec!["g".into()]), 0));
    assert!(!hold.leaves_unsaid(&crate::sketch::relations::summary(0, false)));
    assert!(hold.leaves_unsaid(&crate::sketch::relations::summary(2, false)));
}

#[test]
fn a_solve_that_failed_with_nothing_left_to_count_is_not_called_held() {
    let mut e = hung_line(&[]);
    e.solved = crate::sketch::Solved::default();
    assert_eq!(e.hold(), Some(Hold::Conflict));
}

#[test]
fn rules_that_cannot_all_hold_are_a_conflict() {
    let fixed = json!({"type": "fix", "e": "a", "p": 1});
    let short = json!({"type": "p2pDistance", "e1": "a", "p1": 0, "e2": "a", "p2": 1, "value": 5.0});
    assert_eq!(hung_line(&[fixed, short]).hold(), Some(Hold::Conflict));
}
