use glam::Vec3;
use serde_json::json;

use super::*;

fn v(x: f32, y: f32) -> Vec3 {
    Vec3::new(x, y, 0.)
}

/// A slot's outline: two straights joined by a half circle at one end, a sharp corner at the other.
fn slot() -> Vec<Vec<Vec3>> {
    let arc: Vec<Vec3> =
        (0..=16).map(|k| std::f32::consts::PI * (k as f32 / 16. - 0.5)).map(|a| v(10. + a.cos(), a.sin())).collect();
    vec![
        vec![v(0., -1.), v(10., -1.)],
        arc,
        vec![v(10., 1.), v(0., 1.)],
        vec![v(0., 1.), v(0., -1.)],
        vec![v(20., 20.), v(30., 20.)],
    ]
}

#[test]
fn a_pick_takes_the_edges_it_runs_on_into_smoothly_and_stops_at_a_corner() {
    let lines = slot();
    let mut chain = tangent_chain(&lines, 0, 1e-4, &[]);
    assert_eq!(chain[0], 0);
    chain.sort();
    assert_eq!(chain, [0, 1, 2]);
    assert_eq!(tangent_chain(&lines, 3, 1e-4, &[]), [3]);
    assert_eq!(tangent_chain(&lines, 4, 1e-4, &[]), [4]);
}

#[test]
fn ends_a_little_apart_or_turning_more_than_ten_degrees_do_not_join() {
    let tilted = vec![vec![v(0., 0.), v(10., 0.)], vec![v(10., 0.), v(20., 20f32.to_radians().tan() * 10.)]];
    assert_eq!(tangent_chain(&tilted, 0, 1e-4, &[]), [0]);
    let gap = vec![vec![v(0., 0.), v(10., 0.)], vec![v(10.01, 0.), v(20., 0.)]];
    assert_eq!(tangent_chain(&gap, 0, 1e-4, &[]), [0]);
    assert!((join_tol(Some((Vec3::ZERO, Vec3::new(3000., 4000., 0.)))) - 0.05).abs() < 1e-6);
    assert_eq!(join_tol(Some((Vec3::ZERO, Vec3::ONE))), 1e-4);
}

#[test]
fn a_chain_drops_as_one_and_a_member_with_no_chain_alone() {
    let e = |x: i32| json!({"kind": "edge", "point": [x, 0, 0]});
    let entries = [e(1), e(2), e(3), e(4)];
    let mut chains = Chains::default();
    chains.join(&[e(1), e(3)]);
    chains.join(&[e(4)]);
    assert_eq!(chains.mates(&entries, 2), [e(1), e(3)]);
    assert_eq!(chains.mates(&entries, 3), [e(4)]);
    assert_eq!(chains.mates(&entries, 1), [e(2)]);
    assert!(chains.mates(&entries, 9).is_empty());
    chains.join(&[e(3)]);
    assert_eq!(chains.mates(&entries, 0), [e(1)]);
}

#[test]
fn a_closed_ring_of_tangent_edges_comes_whole_and_ends() {
    let arc = |from: f32| -> Vec<Vec3> {
        (0..=32).map(|k| (from + k as f32 / 32.) * std::f32::consts::FRAC_PI_2).map(|a| v(a.cos(), a.sin())).collect()
    };
    let ring: Vec<_> = (0..4).map(|q| arc(q as f32)).collect();
    let mut chain = tangent_chain(&ring, 2, 1e-4, &[]);
    chain.sort();
    assert_eq!(chain, [0, 1, 2, 3]);
}

#[test]
fn three_tangent_edges_at_one_vertex_all_join() {
    let lines = vec![vec![v(0., 0.), v(10., 0.)], vec![v(10., 0.), v(20., 0.)], vec![v(10., 0.), v(20., 0.5)]];
    let mut chain = tangent_chain(&lines, 0, 1e-4, &[]);
    chain.sort();
    assert_eq!(chain, [0, 1, 2]);
}

#[test]
fn a_smooth_edge_is_left_out_of_a_sharp_edges_chain_but_walks_its_own() {
    let lines = vec![vec![v(0., 0.), v(10., 0.)], vec![v(10., 0.), v(20., 0.)], vec![v(20., 0.), v(30., 0.)]];
    assert_eq!(tangent_chain(&lines, 0, 1e-4, &[1]), [0]);
    let mut chain = tangent_chain(&lines, 1, 1e-4, &[1]);
    chain.sort();
    assert_eq!(chain, [0, 1, 2]);
}

#[test]
fn a_repeated_end_point_still_gives_its_tangent_and_a_one_point_line_joins_nothing() {
    let lines = vec![
        vec![v(0., 0.), v(10., 0.), v(10., 0.)],
        vec![v(10., 0.), v(10., 0.), v(20., 0.)],
        vec![v(10., 0.)],
        vec![v(0., 0.), v(0., 0.)],
    ];
    let mut chain = tangent_chain(&lines, 0, 1e-4, &[]);
    chain.sort();
    assert_eq!(chain, [0, 1]);
    assert_eq!(tangent_chain(&lines, 2, 1e-4, &[]), [2]);
    assert_eq!(tangent_chain(&lines, 9, 1e-4, &[]), [9]);
}
