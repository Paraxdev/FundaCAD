use glam::DVec3;
use serde_json::{json, Map, Value};

use super::*;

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
    turn_node(&mut f, "n1", &start, 2, std::f64::consts::FRAC_PI_2);
    let n = node(&f, "n1").unwrap();
    assert!(close(n["rz"].as_f64().unwrap(), 90.));
    assert!(close(n["rx"].as_f64().unwrap(), 0.) && close(n["ry"].as_f64().unwrap(), 0.));
    let ax = axes(n);
    assert!(same(ax[0], DVec3::Y) && same(ax[1], -DVec3::X) && same(ax[2], DVec3::Z));

    let tilted = json!({"id": "n1", "sx": 4, "rx": 0, "ry": 0, "rz": 90});
    let mut f = body(tilted.clone());
    turn_node(&mut f, "n1", &tilted, 0, std::f64::consts::FRAC_PI_2);
    let n = node(&f, "n1").unwrap();
    let ax = axes(n);
    assert!(same(ax[0], DVec3::Y), "the turn is about the node's own X, which already points along world Y");
    assert!(same(ax[1], DVec3::Z));
}

#[test]
fn a_turn_leaves_a_bound_angle_alone() {
    let start = json!({"id": "n1", "sx": 4, "rx": 0, "ry": 0, "rz": "tilt"});
    let mut f = body(start.clone());
    turn_node(&mut f, "n1", &start, 2, 0.5);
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
    assert_eq!(issue_text("add at least one node"), crate::i18n::t("organic.error.noNodes"));
    assert_eq!(issue_text("node n2 sx must be greater than 0"), crate::i18n::t("organic.error.radius"));
    assert!(issue_text("the chain n1 > n2: no limb").contains("the chain n1 > n2: no limb"));
}
