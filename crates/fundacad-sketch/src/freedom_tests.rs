//! FundaCAD 1's freedom.test.ts: shape freedom, on the native planegcs solver.

use std::collections::HashMap;

use serde_json::json;

use crate::freedom::{shape_freedom, Freedom};
use crate::geom::v;
use crate::model::{Constraint, Entity};
use crate::test_fixtures::*;

fn f(x: bool, y: bool, size: bool) -> Freedom {
    Freedom { x, y, size }
}

const FIXED: Freedom = Freedom { x: false, y: false, size: false };

fn expect(rows: &[(&str, Freedom)]) -> HashMap<String, Freedom> {
    rows.iter().map(|(id, fr)| (id.to_string(), *fr)).collect()
}

fn polygon() -> Entity {
    Entity::Other { id: "g".into() }
}

// A horizontal line held 22.1 above a fixed point: x1 and x2 stay free, y is set.
fn held_line() -> Vec<Entity> {
    vec![pt("o", -18.4, 9.6), line("h", 14.2, 31.7, 52.9, 31.7)]
}

fn held_rules() -> Vec<Constraint> {
    cons(json!([
        { "type": "fix", "e": "o", "p": 0 },
        { "type": "horizontal", "line": "h" },
        { "type": "vDistance", "e1": "o", "p1": 0, "e2": "h", "p2": 0, "value": 22.1 },
    ]))
}

/// The same answer the slow way: a shape is free in a direction when holding it there takes a degree of freedom.
fn probed(ents: &[Entity], cs: &[Constraint]) -> HashMap<String, Freedom> {
    let base = solve(ents, cs).dof;
    let held = |e: &Entity, hold: &dyn Fn(i64) -> serde_json::Value| {
        let (mut ents, mut rules) = (ents.to_vec(), Vec::new());
        for (k, q) in e.dim_ref_points() {
            let post = format!("post{k}");
            ents.push(pt(&post, q.x + 1000.0, q.y + 1000.0));
            rules.push(json!({ "type": "fix", "e": post, "p": 0 }));
            rules.push(hold(k));
        }
        let mut all = cs.to_vec();
        all.extend(cons(serde_json::Value::Array(rules)));
        solve(&ents, &all).dof < base
    };
    let along = |e: &Entity, t: &str| {
        let id = e.id().to_string();
        held(e, &|k| json!({ "type": t, "e1": id, "p1": k, "e2": format!("post{k}"), "p2": 0, "value": 1000.0 }))
    };
    let mut out = HashMap::new();
    for e in ents.iter().filter(|e| !matches!(e, Entity::Other { .. })) {
        let size = e.as_round().is_some_and(|(_, r)| {
            let mut all = cs.to_vec();
            all.extend(cons(json!([{ "type": "radius", "e": e.id(), "value": r }])));
            solve(ents, &all).dof < base
        });
        out.insert(e.id().to_string(), f(along(e, "hDistance"), along(e, "vDistance"), size));
    }
    out
}

#[test]
fn a_lone_slanted_line_is_free_in_x_and_y() {
    let r = shape_freedom(&[line("a", 12.5, 7.25, 41.75, 23.5)], &[]);
    assert_eq!(r, Some(expect(&[("a", f(true, true, false))])));
}

#[test]
fn a_lone_line_in_the_negative_quadrant_is_free_in_x_and_y() {
    let r = shape_freedom(&[line("a", -52.5, -17.25, -41.75, -63.5)], &[]);
    assert_eq!(r, Some(expect(&[("a", f(true, true, false))])));
}

#[test]
fn an_empty_sketch_has_no_rows() {
    assert_eq!(shape_freedom(&[], &[]), Some(HashMap::new()));
}

#[test]
fn a_horizontal_line_set_in_y_by_a_fixed_point_is_free_in_x_only_and_the_point_is_fixed() {
    let r = shape_freedom(&held_line(), &held_rules());
    assert_eq!(r, Some(expect(&[("o", FIXED), ("h", f(true, false, false))])));
}

#[test]
fn a_vertical_line_set_in_x_by_a_fixed_point_is_free_in_y_only() {
    let ents = vec![pt("o", 18.4, -9.6), line("v", -31.7, 14.2, -31.7, 52.9)];
    let cs = cons(json!([
        { "type": "fix", "e": "o", "p": 0 },
        { "type": "vertical", "line": "v" },
        { "type": "hDistance", "e1": "o", "p1": 0, "e2": "v", "p2": 0, "value": -50.1 },
    ]));
    let r = shape_freedom(&ents, &cs);
    assert_eq!(r, Some(expect(&[("o", FIXED), ("v", f(false, true, false))])));
}

#[test]
fn many_shapes_are_read_at_once_with_fixed_ends_a_fixed_centre_a_projected_line_a_polygon_a_tilted_rectangle_and_free_curves(
) {
    let ents = vec![
        line("both", -7.3, 18.9, 26.1, 4.4),
        circle("c", 27.3, -14.6, 8.4),
        pl("p", -40.2, -11.5, -12.7, 6.8),
        polygon(),
        arc("ar", 61.2, 8.3, 48.6, 27.9, 63.5, 22.1),
        pt("q", 33.8, 41.6),
        rect("tilt", 71.4, -22.6, 14.5, 9.2, 0.35),
        Entity::Spline { id: "sp".into(), points: vec![v(-14.2, -27.5), v(-3.6, -19.8), v(8.9, -31.3)] },
    ];
    let cs = cons(json!([
        { "type": "fix", "e": "both", "p": 0 },
        { "type": "fix", "e": "both", "p": 1 },
        { "type": "fix", "e": "c", "p": 0 },
        { "type": "fix", "e": "sp", "p": 0 },
    ]));
    let r = shape_freedom(&ents, &cs);
    assert_eq!(
        r,
        Some(expect(&[
            ("both", FIXED),
            ("c", f(false, false, true)),
            ("p", FIXED),
            ("ar", f(true, true, true)),
            ("q", f(true, true, false)),
            // A rotated rectangle compiles pinned rigid, so the solver holds it fixed.
            ("tilt", FIXED),
            ("sp", f(true, true, false)),
        ]))
    );
}

#[test]
fn a_fully_defined_sketch_reads_every_solved_shape_fixed_and_still_skips_the_polygon() {
    let ents = vec![rect("r", 13.7, -8.2, 24.5, 11.3, 0.0), line("l", -21.6, 5.9, -3.4, 17.2), polygon()];
    let cs = cons(json!([
        { "type": "fix", "e": "r", "p": 0 },
        { "type": "fix", "e": "r", "p": 2 },
        { "type": "fix", "e": "l", "p": 0 },
        { "type": "fix", "e": "l", "p": 1 },
    ]));
    assert_eq!(solve(&ents, &cs).dof, 0);
    assert_eq!(shape_freedom(&ents, &cs), Some(expect(&[("r", FIXED), ("l", FIXED)])));
}

#[test]
fn a_rectangle_with_one_fixed_corner_is_free_in_x_and_y() {
    let cs = cons(json!([{ "type": "fix", "e": "r", "p": 0 }]));
    let r = shape_freedom(&[rect("r", 13.7, -8.2, 24.5, 11.3, 0.0)], &cs);
    assert_eq!(r, Some(expect(&[("r", f(true, true, false))])));
}

#[test]
fn a_rectangle_in_the_negative_quadrant_with_one_fixed_corner_is_free_in_x_and_y() {
    let cs = cons(json!([{ "type": "fix", "e": "r", "p": 0 }]));
    let r = shape_freedom(&[rect("r", -63.7, -48.2, 24.5, 11.3, 0.0)], &cs);
    assert_eq!(r, Some(expect(&[("r", f(true, true, false))])));
}

#[test]
fn conflicting_constraints_give_no_result() {
    let cs = cons(json!([
        { "type": "distance", "line": "a", "value": 14.5 },
        { "type": "distance", "line": "a", "value": 27.25 },
    ]));
    let ents = [line("a", 12.5, 7.25, 41.75, 23.5)];
    assert!(!solve(&ents, &cs).conflicts.is_empty());
    assert_eq!(shape_freedom(&ents, &cs), None);
}

#[test]
fn slanted_and_curved_shapes_tied_together_read_as_holding_each_of_them_does() {
    let ents = [
        pt("o", -31.0, 12.5),
        line("a", -31.0, 12.5, 8.2, 27.9),
        line("b", 8.2, 27.9, 21.4, -3.3),
        circle("c", 40.7, 18.1, 6.3),
        arc_at("d", 62.0, -21.0, 14.0, 0.4, 2.1, false),
        line("e", 5.0, -40.0, 33.0, -52.0),
        rect("r", -60.0, -30.0, 18.0, 7.5, 0.0),
    ];
    let sets = [
        json!([]),
        json!([{ "type": "fix", "e": "o", "p": 0 }, { "type": "distance", "line": "a", "value": 42.1 }]),
        json!([
            { "type": "fix", "e": "a", "p": 0 },
            { "type": "angle", "l1": "a", "l2": "b", "value": 91.0 },
            { "type": "tangent", "line": "b", "circle": "c" },
            { "type": "radius", "e": "c", "value": 6.0 },
            { "type": "perpendicular", "l1": "b", "l2": "e" },
        ]),
        json!([
            { "type": "horizontal", "line": "e" },
            { "type": "tangent2", "a": "e", "b": "d" },
            { "type": "equalRadius", "a": "c", "b": "d" },
            { "type": "fix", "e": "r", "p": 1 },
            { "type": "distance", "line": "r~1", "value": 7.5 },
            { "type": "p2lDistance", "e": "c", "p": 0, "line": "r~0", "value": 50.0 },
        ]),
    ];
    for set in sets {
        let cs = cons(set.clone());
        let solved = solve(&ents, &cs);
        assert!(solved.ok, "{set}");
        assert_eq!(shape_freedom(&solved.entities, &cs).unwrap(), probed(&solved.entities, &cs), "{set}");
    }
}
