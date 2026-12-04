use glam::DVec3;
use serde_json::{json, Map, Value};

use super::*;
use crate::plugins::organic::session::Handle;

fn no_params() -> HashMap<String, f64> {
    HashMap::new()
}

fn body(node: Value) -> Map<String, Value> {
    json!({"type": "organic", "nodes": [node], "chains": []}).as_object().cloned().unwrap()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn same(a: DVec3, b: DVec3) -> bool {
    a.distance(b) < 1e-6
}

#[test]
fn euler_degrees_undoes_the_rotation_matrix() {
    for e in [[0., 0., 0.], [30., -20., 75.], [-120., 45., 10.], [170., -80., -150.]] {
        let back = euler_degrees(rotation_matrix(e[0], e[1], e[2]));
        let m = rotation_matrix(back[0], back[1], back[2]);
        let want = rotation_matrix(e[0], e[1], e[2]);
        for i in 0..3 {
            for j in 0..3 {
                assert!(close(m[i][j], want[i][j]), "{e:?} came back as {back:?}");
            }
        }
    }
    let lock = euler_degrees(rotation_matrix(25., 90., 40.));
    assert!(close(lock[1], 90.) && close(lock[0], 0.));
}

#[test]
fn a_ring_turns_the_node_about_its_own_axis() {
    let start = json!({"id": "n1", "x": 0, "y": 0, "z": 0, "sx": 4, "sy": 2, "sz": 1, "rx": 0, "ry": 0, "rz": 0});
    let mut f = body(start.clone());
    assert!(turn_node(&mut f, "n1", &start, 2, std::f64::consts::FRAC_PI_2, &no_params()));
    let n = node(&f, "n1").unwrap();
    assert!(close(n["rz"].as_f64().unwrap(), 90.));
    assert!(close(n["rx"].as_f64().unwrap(), 0.) && close(n["ry"].as_f64().unwrap(), 0.));
    let ax = axes(n);
    assert!(same(ax[0], DVec3::Y) && same(ax[1], -DVec3::X) && same(ax[2], DVec3::Z));

    let tilted = json!({"id": "n1", "sx": 4, "rx": 0, "ry": 0, "rz": 90});
    let mut f = body(tilted.clone());
    assert!(turn_node(&mut f, "n1", &tilted, 0, std::f64::consts::FRAC_PI_2, &no_params()));
    let n = node(&f, "n1").unwrap();
    let ax = axes(n);
    assert!(same(ax[0], DVec3::Y), "the turn is about the node's own X, which already points along world Y");
    assert!(same(ax[1], DVec3::Z));
}

#[test]
fn a_turn_leaves_a_bound_angle_alone() {
    let start = json!({"id": "n1", "sx": 4, "rx": 0, "ry": 0, "rz": "tilt"});
    let mut f = body(start.clone());
    let params = HashMap::from([("tilt".to_owned(), 0.)]);
    assert!(turn_node(&mut f, "n1", &start, 2, 0.5, &params));
    assert_eq!(node(&f, "n1").unwrap()["rz"], json!("tilt"));
}

#[test]
fn a_cube_stretches_one_radius_and_never_below_the_least() {
    let start = json!({"id": "n1", "sx": 4, "sy": 2, "sz": 1});
    let mut f = body(start.clone());
    scale_node(&mut f, "n1", &start, 1, 2.5);
    assert_eq!(radii(node(&f, "n1").unwrap()), [4., 5., 1.]);
    scale_node(&mut f, "n1", &start, 0, 0.);
    assert_eq!(radii(node(&f, "n1").unwrap()), [MIN_RADIUS, 2., 1.]);
    let round = json!({"id": "n1", "sx": 3});
    let mut f = body(round.clone());
    scale_node(&mut f, "n1", &round, 2, 2.);
    assert_eq!(radii(node(&f, "n1").unwrap()), [3., 3., 6.], "a missing radius is written as the one it followed");
}

#[test]
fn a_cube_drag_is_a_ratio_of_its_reach() {
    assert_eq!(scale_factor(10., 15.), Some(1.5));
    assert_eq!(scale_factor(10., -5.), Some(0.));
    assert_eq!(scale_factor(0., 5.), None);
}

#[test]
fn ring_angles_count_round_from_the_next_axis_and_step_the_short_way() {
    let axes = [DVec3::X, DVec3::Y, DVec3::Z];
    let from_above = |x: f64, y: f64| ring_angle(DVec3::new(x, y, 50.), -DVec3::Z, DVec3::ZERO, axes, 2).unwrap();
    assert!(close(from_above(5., 0.), 0.));
    assert!(close(from_above(0., 5.), std::f64::consts::FRAC_PI_2));
    assert_eq!(ring_angle(DVec3::new(0., -50., 0.), DVec3::Y, DVec3::ZERO, axes, 2), None);
    let pi = std::f64::consts::PI;
    assert!(close(angle_step(pi - 0.1, -pi + 0.1), 0.2));
    assert!(close(angle_step(0.3, 0.1), -0.2));
}

#[test]
fn a_body_with_no_node_or_a_flat_one_is_no_solid() {
    let empty = json!({"type": "organic", "nodes": [], "chains": []}).as_object().cloned().unwrap();
    assert_eq!(problem(&empty), Some("organic.error.noNodes"));
    assert_eq!(problem(&body(json!({"id": "n1", "sx": 0}))), Some("organic.error.radius"));
    assert_eq!(problem(&body(json!({"id": "n1", "sx": 2, "sy": "r"}))), None);
}

#[test]
fn the_geometrys_errors_read_in_the_locale() {
    use super::super::issue_text;
    assert_eq!(issue_text("add at least one node"), crate::i18n::t("organic.error.noNodes"));
    assert_eq!(issue_text("node n2 sx must be greater than 0"), crate::i18n::t("organic.error.radius"));
    assert!(issue_text("the chain n1 > n2: no limb").contains("the chain n1 > n2: no limb"));
}

#[test]
fn a_turn_counts_from_the_driven_angle_as_it_evaluates() {
    let start = json!({"id": "n1", "sx": 4, "rx": 0, "ry": "tilt * 2", "rz": 0});
    let params = HashMap::from([("tilt".to_owned(), 20.)]);
    let mut f = body(start.clone());
    assert!(turn_node(&mut f, "n1", &start, 0, 30f64.to_radians(), &params));
    let n = node(&f, "n1").unwrap();
    assert_eq!(n["ry"], json!("tilt * 2"));
    let want = euler_degrees(mul(rotation_matrix(0., 40., 0.), own_turn(0, 30f64.to_radians())));
    assert!(close(n["rx"].as_f64().unwrap(), want[0]) && close(n["rz"].as_f64().unwrap(), want[2]));
    assert!(close(want[0], 30.), "the turn about X lands on X, not split by a Y read as 0");

    let mut f = body(start.clone());
    assert!(!turn_node(&mut f, "n1", &start, 0, 0.5, &no_params()), "an angle that will not evaluate refuses");
    assert_eq!(node(&f, "n1").unwrap(), &start);
}

#[test]
fn a_driven_field_resolves_for_the_handles_and_stays_written_as_its_expression() {
    let params = HashMap::from([("w".to_owned(), 3.)]);
    let n = json!({"id": "n1", "x": "w + 1", "sx": "w", "rz": "nope"});
    let r = resolve_node(&n, &params);
    assert_eq!(centre(&r).x, 4.);
    assert_eq!(radii(&r)[0], 3.);
    assert_eq!(r["rz"], json!("nope"));
    assert_eq!(resolved(Some(&json!("2.5")), 0., &params), Some(2.5));
    assert_eq!(resolved(None, 7., &params), Some(7.));
}

#[test]
fn handles_snap_to_their_step_and_shift_makes_it_finer() {
    assert_eq!(snap(7.4, 5.), 5.);
    assert_eq!(snap(7.6, 5.), 10.);
    assert_eq!(snap(-0.26, 0.5), -0.5);
    assert_eq!(snap(3.3, 0.), 3.3);
    assert_eq!(snap(37., turn_step(false)), 30.);
    assert_eq!(snap(37.4, turn_step(true)), 37.);
    let (coarse, fine) = (crate::viewport::move_step(0.1, false), crate::viewport::move_step(0.1, true));
    assert!(close(coarse, 0.5) && close(fine, 0.05));
    assert!(close(crate::viewport::snap_scale_factor(1.13, 20., 1.), 1.15));
}

#[test]
fn the_popup_shows_the_last_handles_value_since_the_grab() {
    let start = json!({"id": "n1", "x": 0, "y": 0, "z": 0, "sx": 4, "sy": 2, "sz": 1, "rz": 90});
    let mut now = start.clone();
    now["y"] = json!(6);
    now["sy"] = json!(5);
    assert_eq!(shown(&now, &start, Handle::Arrow(0), 0.), [6., 0., 1.], "the node's own X runs along world Y");
    assert_eq!(shown(&now, &start, Handle::Cube(1), 0.), [0., 0., 2.5]);
    assert_eq!(shown(&now, &start, Handle::Ring(2), 45.), [0., 45., 1.]);
}

#[test]
fn a_typed_value_runs_along_the_last_handle_from_its_grab() {
    let start = json!({"id": "n1", "x": 1, "y": 2, "z": 3, "sx": 4, "sy": 2, "sz": 1, "rx": 0, "ry": 0, "rz": 90});
    let p = no_params();
    let mut f = body(start.clone());
    apply_typed(&mut f, "n1", &start, Handle::Arrow(0), Typed::Move, 10., &p).unwrap();
    assert!(same(centre(node(&f, "n1").unwrap()), DVec3::new(1., 12., 3.)));

    let mut f = body(start.clone());
    apply_typed(&mut f, "n1", &start, Handle::Ring(2), Typed::Turn, -90., &p).unwrap();
    assert!(close(node(&f, "n1").unwrap()["rz"].as_f64().unwrap(), 0.));

    let mut f = body(start.clone());
    apply_typed(&mut f, "n1", &start, Handle::Cube(1), Typed::Size, 3., &p).unwrap();
    assert_eq!(radii(node(&f, "n1").unwrap()), [4., 6., 1.]);

    let mut f = body(start.clone());
    let typed = |f: &mut Map<String, Value>, h, w| apply_typed(f, "n1", &start, h, w, 1., &p);
    assert_eq!(typed(&mut f, Handle::Ring(0), Typed::Move), Err("tool.move.needArrow"));
    assert_eq!(typed(&mut f, Handle::Cube(0), Typed::Move), Err("tool.move.needScale"));
    assert_eq!(typed(&mut f, Handle::Arrow(0), Typed::Turn), Err("tool.move.needRing"));
    assert_eq!(typed(&mut f, Handle::Ring(0), Typed::Size), Err("tool.move.needCube"));
    assert_eq!(node(&f, "n1").unwrap(), &start);
}

#[test]
fn a_typed_value_leaves_driven_fields_written_as_they_were() {
    let start = json!({"id": "n1", "x": "a", "y": 0, "z": 0, "sx": "r", "sy": 2, "sz": 1, "rx": "t", "ry": 0, "rz": 0});
    let params = HashMap::from([("a".to_owned(), 5.), ("r".to_owned(), 4.), ("t".to_owned(), 0.)]);
    let mut f = body(start.clone());
    apply_typed(&mut f, "n1", &start, Handle::Arrow(0), Typed::Move, 3., &params).unwrap();
    assert_eq!(node(&f, "n1").unwrap()["x"], json!("a"));
    apply_typed(&mut f, "n1", &start, Handle::Cube(1), Typed::Size, 2., &params).unwrap();
    let n = node(&f, "n1").unwrap();
    assert_eq!((n["sx"].clone(), n["sy"].clone()), (json!("r"), json!(4.)));
    let bad = json!({"id": "n1", "rx": "missing"});
    let mut f = body(bad.clone());
    let refused = apply_typed(&mut f, "n1", &bad, Handle::Ring(1), Typed::Turn, 10., &params);
    assert_eq!(refused, Err("organic.error.drivenTurn"));
}

#[test]
fn a_field_shows_three_decimals_at_most() {
    assert_eq!(field_text(2.5), "2.5");
    assert_eq!(field_text(1.0), "1");
    assert_eq!(field_text(-0.0001), "0");
    assert_eq!(field_text(1.23456), "1.235");
}
