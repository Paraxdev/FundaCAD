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

/// An arc of `from` to `to` degrees about the origin, radius 10, drawn in `n` chords.
fn coarse_arc(from: f32, to: f32, n: usize) -> Vec<Vec3> {
    (0..=n)
        .map(|k| (from + (to - from) * k as f32 / n as f32).to_radians())
        .map(|a| v(10. * a.cos(), 10. * a.sin()))
        .collect()
}

#[test]
fn two_edges_of_a_coarsely_drawn_arc_join_where_their_first_chords_turn_past_ten_degrees() {
    let lines = vec![coarse_arc(0., 44., 4), coarse_arc(44., 88., 4)];
    let mut chain = tangent_chain(&lines, 0, 1e-4, &[]);
    chain.sort();
    assert_eq!(chain, [0, 1]);
    let into_line = vec![coarse_arc(0., 44., 4), vec![v(10., 0.), v(10., -20.)]];
    assert_eq!(tangent_chain(&into_line, 0, 1e-4, &[]).len(), 2, "an arc runs on into its tangent line");
}

#[test]
fn a_coarse_arc_meeting_a_line_or_another_arc_at_a_corner_does_not_join() {
    let tilt = 12f32.to_radians();
    let line = vec![v(10., 0.), v(10. + 20. * tilt.sin(), -20. * tilt.cos())];
    assert_eq!(tangent_chain(&[coarse_arc(0., 44., 4), line], 0, 1e-4, &[]), [0]);
    let turned = |deg: f32| -> Vec<Vec3> {
        let (s, c) = deg.to_radians().sin_cos();
        coarse_arc(0., 44., 4).iter().map(|p| v(10. + (p.x - 10.) * c - p.y * s, (p.x - 10.) * s + p.y * c)).collect()
    };
    let mut s_curve = tangent_chain(&[coarse_arc(0., 44., 4), turned(180.)], 0, 1e-4, &[]);
    s_curve.sort();
    assert_eq!(s_curve, [0, 1]);
    assert_eq!(tangent_chain(&[coarse_arc(0., 44., 4), turned(195.)], 0, 1e-4, &[]), [0]);
    let corner = vec![vec![v(0., 0.), v(10., 0.)], vec![v(10., 0.), v(20., 15f32.to_radians().tan() * 10.)]];
    assert_eq!(tangent_chain(&corner, 0, 1e-4, &[]), [0]);
}

#[test]
fn a_straight_or_folded_start_keeps_its_chord_and_a_fit_past_sixty_degrees_falls_back_to_it() {
    let straight = end_tangent([v(0., 0.), v(1., 0.), v(5., 0.)].into_iter()).unwrap();
    assert!((straight - v(1., 0.)).length() < 1e-6, "{straight}");
    let back = end_tangent([v(0., 0.), v(1., 0.), v(0., 0.)].into_iter()).unwrap();
    assert!((back - v(1., 0.)).length() < 1e-6, "{back}");
    let folded = end_tangent([v(0., 0.), v(4., 0.), v(2., 0.)].into_iter()).unwrap();
    assert!((folded - v(1., 0.)).length() < 1e-6, "{folded}");
    let on_unit = |deg: f32| v(deg.to_radians().cos(), deg.to_radians().sin());
    let fit = end_tangent([on_unit(0.), on_unit(40.), on_unit(80.)].into_iter()).unwrap();
    assert!((fit - v(0., 1.)).length() < 1e-5, "{fit}");
    let wide = end_tangent([on_unit(0.), on_unit(130.), on_unit(260.)].into_iter()).unwrap();
    assert!((wide - (on_unit(130.) - on_unit(0.)).normalize()).length() < 1e-6, "{wide}");
}

#[test]
fn coarse_arcs_meeting_eleven_degrees_off_tangent_do_not_join() {
    let turned = |deg: f32| -> Vec<Vec3> {
        let (s, c) = deg.to_radians().sin_cos();
        coarse_arc(0., 44., 4).iter().map(|p| v(10. + (p.x - 10.) * c - p.y * s, (p.x - 10.) * s + p.y * c)).collect()
    };
    assert_eq!(tangent_chain(&[coarse_arc(0., 44., 4), turned(191.)], 0, 1e-4, &[]), [0]);
    assert_eq!(tangent_chain(&[coarse_arc(0., 44., 4), turned(189.)], 0, 1e-4, &[]).len(), 2);
}
