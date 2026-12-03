use serde_json::{json, Value};

use super::tests::editor;
use crate::sketch::menu::Entry;
use crate::sketch::{Editor, Tool};

const SIX: &str = r#"[{"x": -9.5, "y": 2.75}, {"x": 3.0, "y": 16.5}, {"x": 14.25, "y": 7.0}, {"x": "px", "y": 24.5}, {"x": 41.0, "y": 11.25}, {"x": 56.5, "y": 20.0}]"#;

fn six() -> Vec<Value> {
    serde_json::from_str(SIX).unwrap()
}

fn without(k: usize) -> Vec<Value> {
    let mut ps = six();
    ps.remove(k);
    ps
}

fn line() -> Value {
    json!({"id": "l1", "type": "line", "x1": -22.0, "y1": -4.5, "x2": -6.0, "y2": -13.25})
}

fn picked(curve: Value, constraints: Value, k: usize) -> Editor {
    let mut e = editor(json!([curve, line()]), json!([]));
    e.params.insert("px".into(), 27.5);
    e.constraints = constraints.as_array().unwrap().clone();
    e.resolve(false);
    e.selected = vec!["b1".into()];
    e.pole = Some(("b1".into(), k));
    e
}

fn held() -> Value {
    json!([
        {"type": "fix", "e": "b1", "p": 2},
        {"type": "p2pDistance", "id": "d1", "e1": "b1", "p1": 3, "e2": "l1", "p2": 0, "value": 21.5},
        {"type": "coincident", "e1": "l1", "p1": 1, "e2": "b1", "p2": 4},
        {"type": "fix", "e": "b1", "p": 5},
        {"type": "fix", "e": "b1", "p": 1},
        {"type": "horizontal", "e": "l1"}
    ])
}

#[test]
fn deleting_an_interior_pole_drops_its_constraints_and_renumbers_the_later_ones() {
    let mut e = picked(json!({"id": "b1", "type": "bspline", "poles": six()}), held(), 2);
    assert_eq!(e.delete_selected().as_deref(), Some("Delete Control Point"));
    assert_eq!(e.entities, vec![json!({"id": "b1", "type": "bspline", "poles": without(2)}), line()]);
    let want = json!([
        {"type": "fix", "e": "b1", "p": 2},
        {"type": "coincident", "e1": "l1", "p1": 1, "e2": "b1", "p2": 3},
        {"type": "fix", "e": "b1", "p": 4},
        {"type": "fix", "e": "b1", "p": 1},
        {"type": "horizontal", "e": "l1"}
    ]);
    assert_eq!(Value::Array(e.constraints.clone()), want);
    assert_eq!((e.pole.clone(), e.selected.clone()), (None, vec!["b1".to_string()]));
}

#[test]
fn deleting_the_last_pole_makes_the_one_before_it_the_end() {
    let mut e = picked(json!({"id": "b1", "type": "bspline", "poles": six()}), held(), 5);
    assert!(e.delete_selected().is_some());
    assert_eq!(e.entities[0]["poles"], json!(without(5)));
    let want = json!([
        {"type": "fix", "e": "b1", "p": 2},
        {"type": "p2pDistance", "id": "d1", "e1": "b1", "p1": 3, "e2": "l1", "p2": 0, "value": 21.5},
        {"type": "coincident", "e1": "l1", "p1": 1, "e2": "b1", "p2": 4},
        {"type": "fix", "e": "b1", "p": 1},
        {"type": "horizontal", "e": "l1"}
    ]);
    assert_eq!(Value::Array(e.constraints.clone()), want);
}

#[test]
fn stored_knots_lose_one_and_every_other_key_stays() {
    let curve = json!({"id": "b1", "type": "bspline", "poles": six(), "knots": [0.5, 1.25, 3.0, 4.5],
        "weights": [1, 1, 1, 1, 1, 1], "construction": true});
    let mut e = picked(curve, json!([]), 2);
    assert!(e.delete_selected().is_some());
    let want = json!({"id": "b1", "type": "bspline", "poles": without(2), "knots": [0.5, 3.0, 4.5],
        "weights": [1, 1, 1, 1, 1, 1], "construction": true});
    assert_eq!(e.entities[0], want);

    let closed = json!({"id": "b1", "type": "bspline", "closed": true, "degree": 2, "poles": six()});
    let mut e = picked(closed, json!([{"type": "fix", "e": "b1", "p": 1}]), 0);
    assert!(e.delete_selected().is_some());
    let want = json!({"id": "b1", "type": "bspline", "closed": true, "degree": 2, "poles": without(0)});
    assert_eq!(e.entities[0], want);
    assert_eq!(e.constraints, vec![json!({"type": "fix", "e": "b1", "p": 1})]);
}

#[test]
fn a_curve_at_its_fewest_poles_refuses_and_says_why() {
    let four = json!({"id": "b1", "type": "bspline", "poles": six()[..4]});
    let cs = json!([{"type": "fix", "e": "b1", "p": 2}]);
    let mut e = picked(four.clone(), cs.clone(), 1);
    let (entities, constraints) = (e.entities.clone(), e.constraints.clone());
    assert_eq!(e.delete_selected(), None);
    assert_eq!((e.entities.clone(), e.constraints.clone()), (entities, constraints));
    let notice = e.notice.take().unwrap();
    assert!(notice.contains('3') && notice.contains('4'), "{notice}");
    assert_eq!((e.pole.clone(), e.selected.clone()), (None, vec!["b1".to_string()]));

    let five = json!({"id": "b1", "type": "bspline", "poles": six()[..5]});
    let mut e = picked(five, cs, 1);
    assert!(e.delete_selected().is_some());
    assert_eq!((e.entities[0]["poles"].as_array().unwrap().len(), e.notice.clone()), (4, None));
}

#[test]
fn without_a_live_picked_pole_delete_removes_the_selected_shapes() {
    let curve = json!({"id": "b1", "type": "bspline", "poles": six()});
    let mut e = picked(curve.clone(), held(), 2);
    e.selected = vec!["l1".into()];
    assert!(e.delete_selected().is_some());
    assert_eq!(e.entities, vec![curve.clone()]);

    let mut e = picked(curve.clone(), held(), 2);
    e.tool = Tool::Line;
    e.selected = vec!["b1".into()];
    assert!(e.delete_selected().is_some());
    assert_eq!(e.entities, vec![line()]);
    assert_eq!(e.constraints, vec![json!({"type": "horizontal", "e": "l1"})]);
}

#[test]
fn the_menu_offers_delete_control_point_only_with_a_picked_pole() {
    let curve = json!({"id": "b1", "type": "bspline", "poles": six()});
    let mut e = picked(curve.clone(), json!([]), 3);
    let rows = e.menu(None, 0.5);
    let at = rows.iter().position(|r| *r == Entry::DeletePole).unwrap();
    assert!(matches!(rows[at - 1], Entry::CloseCurve { .. }));
    assert_eq!(e.menu_run(&Entry::DeletePole).as_deref(), Some("Delete Control Point"));
    assert_eq!(e.entities[0]["poles"], json!(without(3)));
    assert!(!e.menu(None, 0.5).contains(&Entry::DeletePole));

    let mut e = picked(curve, json!([]), 3);
    let rows = e.menu(None, 0.5);
    let n = rows.iter().find_map(|r| if let Entry::Delete(n) = r { Some(*n) } else { None });
    assert!(e.menu_run(&Entry::Delete(n.unwrap())).is_some());
    assert_eq!(e.entities, vec![line()]);
}
